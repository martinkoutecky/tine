//! Read-only projection of the transaction's own preflight into a host op.
use super::host_op::{Effect as HostEffect, Expected as HostExpected, HostOp, Input};
use super::*;

const PLANNING_WAIT: std::time::Duration = tine_store::host_seam::OBSERVED_WAIT;

/// The writer or a page lock was still held at the planning deadline. One
/// mapping for every PagePlan caller, including preflights that do not go
/// through retained feature writes.
fn planning_busy() -> Why {
    failed(crate::io_error::planning_busy())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planning_deadline_reports_retryable_busy_in_user_words() {
        let why = planning_busy();
        let Why::Failed(error) = why else {
            panic!("a planning deadline must be retryable: {why:?}");
        };
        assert_eq!(error.kind, io::ErrorKind::WouldBlock);
        assert_eq!(
            error.message,
            "Tine is still finishing another change to these pages. Try again in a moment."
        );
    }
}

impl PagePlan<'_> {
    /// Prepare this transaction as a page-host operation without publishing
    /// or writing anything. Runs commit's preflight and stages its guarded old
    /// bytes and serialized effects. Non-page effects belong in a separate,
    /// guarded transaction before or after the operation. A byte-preserving
    /// move from a non-page source stages only its page destination; the caller
    /// must retire the source after Applied in its own revision-guarded transaction.
    /// Other non-page steps are refused.
    /// Writer/path acquisition that reaches the planning deadline returns
    /// `Why::Failed` with `WouldBlock` and a shared user-facing retry message.
    /// Callers preserve that busy condition rather than report a failed write.
    pub fn plan(mut self) -> Result<HostOp, Why> {
        self.for_host = true;
        self.await_reference_publication();
        let deadline = tine_base::clock::Instant::now() + PLANNING_WAIT;
        let writing = self.door().section_by(deadline).ok_or_else(planning_busy)?;
        let names = self.preflight_names(&writing).map_err(|(_, why)| why)?;
        let pages = writing.pages(&names);
        let _guards = pages.lock_by(deadline).ok_or_else(planning_busy)?;
        let prepared = self.prepare_steps(&writing).map_err(|(_, why)| why)?;
        let mut op = HostOp {
            separate_case_entries: false,
            unsent: Default::default(),
            pages: Vec::new(),
            kinds: self.kinds.clone(),
            policy: Input::Refuse,
            moves: Vec::new(),
            publications: None,
            creation_checks: Vec::new(),
            journal_create: None,
            view: self.view.clone(),
            saved: Vec::new(),
            renames: self.steps.iter().find_map(|step| match step {
                Step::Rewrite { renames, .. } if !renames.is_empty() => Some(renames.clone()),
                _ => None,
            }),
        };
        for (step, prepared) in self.steps.iter().zip(prepared) {
            let page = self.store.as_page(&prepared.src);
            let non_page_move = page.is_none() && matches!(step, Step::Move { renames: None, .. });
            if page.is_none() && !non_page_move {
                return Err(Why::Refused(Refusal::InvalidTarget(
                    "a host operation requires page steps only".into(),
                )));
            }
            let old = prepared
                .old
                .map(|bytes| std::sync::Arc::<[u8]>::from(bytes));
            let expected = old
                .clone()
                .map_or(HostExpected::Absent, HostExpected::Bytes);
            let mut new = prepared.new;
            if let Step::Create { content, .. } | Step::Unique { content, .. } = step {
                new = Some(validation::page_content_bytes(&prepared.src, content)?.into_owned());
            }
            if let Some(dst) = prepared.dst {
                let destination = self
                    .store
                    .as_page(&dst)
                    .ok_or_else(|| Why::Refused(Refusal::InvalidTarget(dst.as_str().into())))?;
                let bytes = new.ok_or_else(|| {
                    Why::Refused(Refusal::InvalidTarget(
                        "a host operation requires staged page bytes".into(),
                    ))
                })?;
                op.creation_checks
                    .push((destination.clone(), None, Some(prepared.src)));
                op.pages.push((
                    destination.clone(),
                    HostEffect::Write(bytes.into()),
                    HostExpected::Absent,
                ));
                if let Some(page) = page {
                    op.moves.push((destination, page.clone()));
                    op.pages.push((page, HostEffect::Delete, expected));
                }
            } else {
                let page = page.expect("non-page steps refused above");
                if matches!(step, Step::Expect { .. }) {
                    return Err(Why::Refused(Refusal::InvalidTarget(
                        "a host operation requires effects, not read-only expectations".into(),
                    )));
                }
                if old.is_none() && new.is_some() {
                    let name = match step {
                        Step::Save { doc, .. } => Some(doc.name.clone()),
                        _ => None,
                    };
                    op.creation_checks.push((page.clone(), name, None));
                }
                if prepared.opaque_rev.is_some() {
                    return Err(Why::Refused(Refusal::InvalidTarget(
                        "a host operation requires staged page bytes".into(),
                    )));
                }
                if let (Some(document), Some(bytes)) = (prepared.parsed, new.as_deref()) {
                    // Named from the bytes as a read of them would be (`Store::page_of`),
                    // at the path serialization already validated.
                    let entry = std::str::from_utf8(bytes)
                        .ok()
                        .and_then(|text| self.door().page_entry(&prepared.src, Some(text)));
                    if let Some(entry) = entry {
                        let (name, kind) = (entry.name, entry.kind);
                        op.saved.push((
                            page.clone(),
                            crate::HostSaved {
                                name,
                                kind,
                                document,
                            },
                        ));
                    }
                }
                let effect =
                    new.map_or(HostEffect::Delete, |bytes| HostEffect::Write(bytes.into()));
                op.pages.push((page, effect, expected));
            }
        }
        Ok(op)
    }
}

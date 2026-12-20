//! A reference rewrite prepared from the caller's planning read and kept by
//! the queued step for its own preflight, so the rewrite is computed once per
//! file and not again under the writer and page locks (GH #623).
use super::*;
use tine_config::FileNameFormat;

impl PagePlan<'_> {
    pub(super) fn record_kinds(&mut self, kinds: &[crate::EditKind]) {
        assert!(
            !kinds.is_empty(),
            "OG-RULES Rule 8: page save needs a kind; exemplar crates/tine-ops/src/pages.rs"
        );
        for kind in kinds {
            if !self.kinds.contains(kind) {
                self.kinds.push(*kind);
            }
        }
    }
    /// Queue certified physical bytes from the planning read. `Some(renames)`
    /// permits a stale reference rewrite to be recomputed; `None` is a merge
    /// survivor and refuses a mismatch rather than recomputing only references.
    /// Preflight checks the revision, exact old bytes, filename format and
    /// complete-text certificate under the Org and conflict-marker firewalls.
    /// O(file bytes), no additional I/O beyond the ordinary staged rewrite.
    pub fn rewrite_refs_prepared(
        &mut self,
        kinds: &[crate::EditKind],
        id: &PageId,
        expected: FileRev,
        text: (String, String),
        renames: Option<&Arc<RenameMap>>,
        format: FileNameFormat,
        certificate: tine_text::text_trace::TextTrace,
    ) {
        self.record_kinds(kinds);
        self.steps.push(Step::Rewrite {
            id: id.clone(),
            expected,
            renames: renames.map_or_else(Default::default, Arc::clone),
            rebind_title: false,
            prepared: Some(Box::new(PreparedRewrite::new(
                id.file(),
                text.0,
                text.1,
                format,
                certificate,
                renames.is_none(),
            ))),
            check: None,
        });
    }

    /// Check the step just queued for `file` (its rewrite, or its move from
    /// `file`) with the conceptual model ([`RenameCheck`]): preflight refuses
    /// the transaction, before any write, when the step's final bytes break
    /// P2 or P3. Every rename and merge step is queued with one.
    ///
    /// # Panics
    /// When the last queued step is not a rewrite or move of `file` (a
    /// caller's bug: the check would otherwise land on another file).
    pub fn check(&mut self, file: &FileId, check: RenameCheck) {
        match self.steps.last_mut() {
            Some(Step::Rewrite {
                id, check: slot, ..
            }) if id.file() == *file => {
                *slot = Some(Box::new(check));
            }
            Some(Step::Move {
                file: from,
                check: slot,
                ..
            }) if from == file => *slot = Some(Box::new(check)),
            _ => panic!("no queued rewrite or move of {} to check", file.as_str()),
        }
    }
}

/// One page file's reference rewrite or certified merge survivor, prepared
/// from the bytes the caller read. It never leaves the transaction:
/// callers only learn whether the rewrite changes the file.
///
/// Freshness: preflight still stages the file under the base-revision guard
/// and reuses the rewritten bytes only when the staged bytes are identical to
/// the prepared old bytes (a full byte comparison; `FileRev` is not
/// collision-resistant) and the configured filename format is unchanged; the
/// rename map is the step's own, since both are built in the same call. The rewrite is a pure function of those
/// inputs and the path, so reuse gives exactly the bytes preflight would
/// compute. Reference rewrites recompute on a mismatch; strict merge survivors
/// refuse because recomputing references alone cannot reproduce the merge.
/// The read-only Org and VCS-marker refusals still run in preflight on the
/// staged bytes.
#[derive(Clone, Debug)]
pub(super) struct PreparedRewrite {
    file: FileId,
    old: String,
    new: String,
    name_format: FileNameFormat,
    certificate: tine_text::text_trace::TextTrace,
    strict: bool,
}

impl PreparedRewrite {
    pub(super) fn is_merge(&self) -> bool {
        self.strict
    }
    /// Prepared output for the caller's `old` bytes and filename format.
    pub(super) fn new(
        file: FileId,
        old: String,
        new: String,
        name_format: FileNameFormat,
        certificate: tine_text::text_trace::TextTrace,
        strict: bool,
    ) -> Self {
        PreparedRewrite {
            file,
            old,
            new,
            name_format,
            certificate,
            strict,
        }
    }

    /// The prepared text and its certificate when `file`'s staged `old`
    /// bytes and the filename format still match what this rewrite was
    /// prepared from, with its certificate checked. On mismatch, reference
    /// rewrites return `None` for recomputation; merges refuse. O(file bytes)
    /// comparison, no parse. Consumes the rewrite: no later stage reads it, so
    /// its copy of the old text (and the certificate, unless the caller keeps
    /// it) is freed at the step's preflight, not held to the end of the
    /// transaction (PC-9).
    pub(super) fn reuse(
        self: Box<Self>,
        file: &FileId,
        old: &[u8],
        name_format: FileNameFormat,
    ) -> Result<Option<(String, tine_text::text_trace::TextTrace)>, Why> {
        let matches =
            self.file == *file && self.old.as_bytes() == old && self.name_format == name_format;
        if !matches {
            if self.strict {
                return Err(Why::Refused(Refusal::TextRealization(
                    tine_text::text_trace::TraceError::Partition,
                )));
            }
            return Ok(None);
        }
        let trace = &self.certificate;
        if trace.inputs.first().map(String::as_str) != Some(self.old.as_str()) {
            return Err(Why::Refused(Refusal::TextRealization(
                tine_text::text_trace::TraceError::Partition,
            )));
        }
        trace
            .check(&self.new, &trace.substitution)
            .map_err(|e| Why::Refused(Refusal::TextRealization(e)))?;
        Ok(Some((self.new, self.certificate)))
    }

    /// [`Self::reuse`] as the proposal a moved page's own-title rebind
    /// continues from (its certificate is the rewrite's). Same checks.
    pub(super) fn reuse_proposal(
        self: Box<Self>,
        file: &FileId,
        old: &[u8],
        name_format: FileNameFormat,
    ) -> Result<Option<tine_names::refs::RenameProposal>, Why> {
        Ok(self.reuse(file, old, name_format)?.map(|(text, trace)| {
            tine_names::refs::RenameProposal {
                text,
                trace,
                unrealized: Vec::new(),
                rewritten: Default::default(),
                observed: None,
            }
        }))
    }
}

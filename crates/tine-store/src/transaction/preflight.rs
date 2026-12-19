//! Preflight validation and byte preparation for graph transactions.

use super::*;
use tine_base::format::Format;

impl<'a> PagePlan<'a> {
    pub(super) fn path(&self, file: &FileId) -> Result<WriteTarget, Why> {
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::save_path_resolution();
        let path = self
            .store
            .path_for_os_handoff(file, false)
            .map_err(|error| match error {
                StoreError::InvalidTarget(message) => Why::Refused(Refusal::InvalidTarget(message)),
                StoreError::Io(error)
                    if crate::model::is_trash_rel(file.as_str())
                        && error.kind() == io::ErrorKind::NotADirectory =>
                {
                    let target = self.store.graph.root.join(file.as_str());
                    failed_trash_dir(error.into(), target.parent().unwrap_or(&target))
                }
                StoreError::Io(error) => Why::Failed(error.into()),
                other => Why::Refused(Refusal::InvalidTarget(format!("{other:?}"))),
            })?;
        self.store
            .write_target(file, &path)
            .map_err(|error| match error.kind() {
                io::ErrorKind::InvalidInput => {
                    Why::Refused(Refusal::InvalidTarget(error.to_string()))
                }
                // Uninspectable now (REG-WIN-WRITE-TARGET-TRANSIENT): a failure, not outside.
                _ => Why::Failed(error.into()),
            })
    }

    pub(super) fn preflight_names(
        &self,
        section: &Writing<'_>,
    ) -> Result<Vec<FileId>, (usize, Why)> {
        debug_assert!(section.is_of(self.store), "another store's write section");
        if self.store.is_closed() {
            return Err((0, Why::Refused(Refusal::Closed)));
        }
        if let Some(TxOutcome::NotCommitted { why, .. }) = self
            .config_write_failure()
            .or_else(|| self.stale_view(section))
        {
            return Err((0, why));
        }
        let mut seen = HashSet::new();
        let mut names = Vec::new();
        for (index, step) in self.steps.iter().enumerate() {
            let ids = match step {
                Step::Save { id, .. } | Step::Rewrite { id, .. } => vec![id.file()],
                Step::Create { file, .. }
                | Step::Replace { file, .. }
                | Step::Expect { file, .. }
                | Step::Trash { file, .. } => vec![file.clone()],
                Step::Move { file, to, .. } => vec![file.clone(), to.clone()],
                Step::Unique { .. } => Vec::new(),
            };
            for id in ids {
                if !seen.insert(id.clone()) {
                    return Err((index, Why::Refused(Refusal::RepeatedFile(id))));
                }
                names.push(id);
            }
        }
        Ok(names)
    }

    /// Prepare every step, in order. A rename's or merge's prepared rewrite
    /// (its certificate and copy of the old text) and its model check (with
    /// the writer's reading of the old text) are read by this step's
    /// preflight and check only, so they are taken out of the step here and
    /// freed as soon as those have used them: the certificate when the
    /// rewrite is reused or discarded, the reading and the check after the
    /// check. Nothing later (planning, the host's commit, a refusal) reads
    /// them, and a plan is prepared once (PC-9).
    pub(super) fn prepare_steps(
        &mut self,
        section: &Writing<'_>,
    ) -> Result<Vec<Prepared>, (usize, Why)> {
        debug_assert!(section.is_of(self.store), "another store's write section");
        let mut allocated = HashSet::new();
        let mut prepared = Vec::new();
        let mut titles = validation::TitleIndexes::default();
        for index in 0..self.steps.len() {
            let (rewrite, mut check) = self.steps[index].take_certified();
            let carried = check.as_mut().and_then(|check| check.observed.take());
            let this = &*self;
            let step = &this.steps[index];
            // Preflight reads and computes, writing nothing, under the writer
            // lock: a page's own-title read and reference rewrite parse it with
            // lsdoc. A parser panic on one malformed page (an external editor,
            // sync delivery or an import wrote bytes lsdoc cannot take) refuses
            // this transaction and leaves the file untouched; unwound, it would
            // poison the writer lock and fail every later save and read of the
            // graph until restart (og-gh644 F3). The model's check of a
            // rename's or merge's step runs here, per step, on its final bytes
            // (the parse it makes is under the same isolation).
            let next = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut observed = None;
                let held = (rewrite, carried);
                #[allow(unused_mut)]
                let mut next =
                    this.preflight(step, section, &allocated, &mut titles, held, &mut observed)?;
                #[cfg(any(test, feature = "test-faults"))]
                model_check::writer_bug(step, &mut next);
                if let Some(check) = &check {
                    let run = || model_check::check(check, &next, observed);
                    #[cfg(feature = "test-faults")]
                    let run = || tine_base::cost_counters::model_check(run);
                    run()?;
                }
                Ok(next)
            }))
            .unwrap_or_else(|_| {
                Err(Why::Refused(Refusal::ReadOnly(
                    "page could not be parsed; Tine will not rewrite it".into(),
                )))
            })
            .map_err(|why| {
                let why = match why {
                    Why::Refused(Refusal::TextRealization(reason)) => {
                        let file = match step {
                            Step::Rewrite { id, .. } => Some(id.file()),
                            Step::Move { file, .. } => Some(file.clone()),
                            _ => None,
                        };
                        Why::Refused(match file {
                            Some(file) => Refusal::FileTextRealization { reason, file },
                            None => Refusal::TextRealization(reason),
                        })
                    }
                    why => why,
                };
                (index, why)
            })?;
            // File IDs and configured directories are dynamic. The public
            // commit builder may inspect pages, but may never mutate one.
            if self.non_page && !matches!(step, Step::Expect { .. }) {
                for file in std::iter::once(&next.src).chain(next.dst.iter()) {
                    if self.store.as_page(file).is_some() {
                        return Err((
                            index,
                            Why::Refused(Refusal::InvalidTarget(format!(
                                "page changes require a page-host plan: {}",
                                file.as_str()
                            ))),
                        ));
                    }
                }
            }
            if matches!(step, Step::Unique { .. }) {
                allocated.insert(next.src.clone());
            }
            prepared.push(next);
        }
        Ok(prepared)
    }

    pub(super) fn raw_create_slot(&self, file: &FileId) -> Result<(), Why> {
        self.absent(file)?;
        self.twin(file, None, true)
    }

    /// `certified` is a rewrite or move step's prepared rewrite and the
    /// writer's reading of its old text, taken out of the step
    /// ([`Self::prepare_steps`]); `observed` receives the reading the step's
    /// check uses.
    pub(super) fn preflight(
        &self,
        step: &Step,
        section: &Writing<'_>,
        allocated: &HashSet<FileId>,
        titles: &mut validation::TitleIndexes,
        certified: (
            Option<Box<PreparedRewrite>>,
            Option<Arc<tine_names::cm_check::Content>>,
        ),
        observed: &mut Option<Arc<tine_names::cm_check::Content>>,
    ) -> Result<Prepared, Why> {
        let (kept, carried) = certified;
        let unsupported_config_step = match step {
            Step::Trash { file, .. } => file.as_str() == "logseq/config.edn",
            Step::Unique {
                area, stem, ext, ..
            } => *area == Area::Meta && stem == "config" && ext == ".edn",
            Step::Move { file, to, .. } => {
                file.as_str() == "logseq/config.edn" || to.as_str() == "logseq/config.edn"
            }
            _ => false,
        };
        if unsupported_config_step {
            return Err(Why::Refused(Refusal::InvalidTarget(
                "config.edn requires live config publication".into(),
            )));
        }
        match step {
            Step::Expect { file, expected } => Ok(Prepared {
                src: file.clone(),
                dst: None,
                old: Some(self.stage(file, expected)?),
                new: None,
                opaque_rev: None,
                parsed: None,
            }),
            Step::Save {
                id,
                base,
                doc,
                markers,
            } => {
                let file = id.file();
                self.page_save_target(&file, doc)?;
                if matches!(base, SaveBase::CreateNew) {
                    self.page_create_checks(&file, doc.name.as_str())?;
                }
                let old = match base {
                    // `save_page` maps ResolvingMarkers to Existing + Markers::Resolve.
                    SaveBase::Existing(rev) | SaveBase::ResolvingMarkers(rev) => {
                        Some(self.stage(&file, rev)?)
                    }
                    SaveBase::CreateNew => None,
                };
                let path = self.path(&file)?;
                let (new, parsed) = self.serialize_page_at(
                    &path,
                    doc,
                    old.as_deref(),
                    *markers == Markers::Resolve,
                )?;
                Ok(Prepared {
                    src: file,
                    dst: None,
                    old,
                    new: Some(new),
                    opaque_rev: None,
                    parsed: Some((path.into_path(), parsed)),
                })
            }
            Step::Create { file, content } => {
                // Logseq's `logseq/.recycle` takes a pull's files as develop did (review 1665982ce F1).
                if file.as_str().starts_with("logseq/.tine-") {
                    return Err(Why::Refused(Refusal::InvalidTarget(file.as_str().into())));
                }
                self.path(file)?;
                self.raw_create_slot(file)?;
                if file.as_str() == "logseq/config.edn" {
                    validate_config_content(self.store, content)?;
                }
                if self.page(file) {
                    validate_page_content(&file, content)?;
                } else if let Content::Stream { source, max_bytes } = content {
                    validate_stream(source, *max_bytes)?;
                }
                Ok(Prepared {
                    src: file.clone(),
                    dst: None,
                    old: None,
                    new: None,
                    opaque_rev: None,
                    parsed: None,
                })
            }
            Step::Unique {
                area,
                stem,
                ext,
                content,
            } => {
                let first = format!("{stem}{ext}");
                if first.is_empty()
                    || first == "."
                    || first == ".."
                    || first.contains('/')
                    || first.contains('\\')
                    || (!ext.is_empty() && !ext.starts_with('.'))
                {
                    return Err(Why::Refused(Refusal::InvalidTarget(format!("{stem}{ext}"))));
                }
                let file = self
                    .store
                    .file_id(*area, &first)
                    .map_err(|_| Why::Refused(Refusal::InvalidTarget(first.clone())))?;
                if *area == Area::Trash
                    || (*area == Area::Meta
                        && (crate::model::is_trash_rel(file.as_str())
                            || file.as_str().contains("/.tine-")))
                {
                    return Err(Why::Refused(Refusal::InvalidTarget(file.as_str().into())));
                }
                self.path(&file)?;
                if self.page(&file) {
                    validate_page_content(&file, content)?;
                } else if let Content::Stream { source, max_bytes } = content {
                    validate_stream(source, *max_bytes)?;
                }
                let candidate = (0usize..).map(|index| {
                    if index == 0 {
                        first.clone()
                    } else {
                        tine_files::atomic_file::marked_name(stem, &format!("_{index}"), ext)
                    }
                });
                let mut chosen = None;
                for rel in candidate {
                    let candidate = self
                        .store
                        .file_id(*area, &rel)
                        .map_err(|_| Why::Refused(Refusal::InvalidTarget(rel)))?;
                    // Only occupancy matters here: never read an occupant.
                    if allocated.contains(&candidate) || self.occupied(&candidate)? {
                        continue;
                    }
                    self.twin(&candidate, None, true)?;
                    if self.fixed_step_names().contains(&candidate) {
                        return Err(Why::Refused(Refusal::RepeatedFile(candidate)));
                    }
                    chosen = Some(candidate);
                    break;
                }
                Ok(Prepared {
                    src: chosen.expect("an unoccupied candidate"),
                    dst: None,
                    old: None,
                    new: None,
                    opaque_rev: None,
                    parsed: None,
                })
            }
            Step::Replace {
                file,
                expected,
                bytes,
            } => {
                // A page replacement is a host-operation plan's
                // (`replace_page_bytes`); a direct commit refuses it.
                let page = self.page(file);
                if (page && !self.for_host) || file.as_str().starts_with("logseq/.tine-") {
                    return Err(Why::Refused(Refusal::InvalidTarget(file.as_str().into())));
                }
                if page {
                    validation::page_bytes(file, bytes)?;
                }
                let old = self.stage(file, expected)?;
                if file.as_str() == "logseq/config.edn" {
                    validate_config_bytes(self.store, bytes)?;
                }
                Ok(Prepared {
                    src: file.clone(),
                    dst: None,
                    old: Some(old),
                    new: Some(bytes.clone()),
                    opaque_rev: None,
                    parsed: None,
                })
            }
            Step::Rewrite {
                id,
                expected,
                renames,
                rebind_title,
                ..
            } => {
                let file = id.file();
                if !self.page(&file) {
                    return Err(Why::Refused(Refusal::InvalidTarget(file.as_str().into())));
                }
                let merge = kept.as_ref().is_some_and(|p| p.is_merge());
                let old = self.stage(&file, expected)?;
                let path = self.path(&file)?;
                let config = self.store.config();
                let name_format = config.file_name_format;
                let days = config.config.journal_format();
                let format = tine_names::refs::RenameFormat::new(
                    name_format,
                    &days,
                    crate::query_rename_macros(),
                );
                let reused = kept
                    .map(|prepared| prepared.reuse(&file, &old, name_format))
                    .transpose()?
                    .flatten()
                    .map(|(text, _certificate)| text);
                // The writer's reading describes the prepared text only.
                let carried = carried.filter(|_| reused.is_some());
                let new = if *rebind_title {
                    let (new, read) = rewrite_move(&old, &path, renames, titles, format, None)?;
                    *observed = read;
                    new
                } else if let Some(new) = reused.map(String::into_bytes) {
                    let is_org = Format::from_path(&path) == Format::Org;
                    refuse_read_only_org(&old, &new, is_org)?;
                    *observed = carried;
                    new
                } else {
                    let (new, read) = rewrite(&old, &path, renames, format)?;
                    *observed = read;
                    new
                };
                // Reject an unreadable replacement before further native
                // validation walks; its byte bound is already known.
                validation::page_bytes(&file, &new)?;
                if !merge && tine_config::layout::contains(&config.pages_dir, file.as_str()) {
                    validation::title_identity(
                        &old,
                        &new,
                        Format::from_path(&path),
                        renames,
                        titles,
                        &days,
                    )?;
                }
                refuse_marker_rewrite(&old, &new, Format::from_path(&path))?;
                if merge {
                    refuse_marker_rewrite(&new, &old, Format::from_path(&path))?;
                }
                Ok(Prepared {
                    src: file,
                    dst: None,
                    old: Some(old),
                    new: Some(new),
                    opaque_rev: None,
                    parsed: None,
                })
            }
            Step::Move {
                file,
                expected,
                to,
                renames,
                ..
            } => {
                if to.as_str().starts_with("logseq/.tine-") {
                    return Err(Why::Refused(Refusal::InvalidTarget(to.as_str().into())));
                }
                let opaque_rev = if renames.is_none() {
                    self.oversized_page_rev(file, expected)?
                } else {
                    None
                };
                let old = if opaque_rev.is_some() {
                    None
                } else {
                    Some(self.stage(file, expected)?)
                };
                let absent = self.available_move_destination(file, to)?;
                self.twin(to, Some(file), absent)?;
                let config = self.store.config();
                let days = config.config.journal_format();
                let new = match (&old, renames) {
                    (Some(old), Some(map)) => {
                        let path = self.spelled_path(to)?;
                        let name_format = config.file_name_format;
                        let format = tine_names::refs::RenameFormat::new(
                            name_format,
                            &days,
                            crate::query_rename_macros(),
                        );
                        // The planning read's rewrite, when it was made from
                        // these staged bytes, this format and this syntax.
                        let same_syntax =
                            Format::from_path(&path) == Format::from_path(Path::new(file.as_str()));
                        let reused = match kept {
                            Some(prepared) if same_syntax => {
                                prepared.reuse_proposal(file, old, name_format)?
                            }
                            _ => None,
                        };
                        let carried = reused.as_ref().and(carried);
                        let (new, read) = rewrite_move(old, &path, map, titles, format, reused)?;
                        *observed = read.or(carried);
                        Some(new)
                    }
                    (Some(old), None) => Some(old.clone()),
                    (None, None) => None,
                    (None, Some(_)) => unreachable!(),
                };
                if let (Some(old), Some(new)) = (&old, &new) {
                    if let Some(map) = renames
                        .as_ref()
                        .filter(|_| tine_config::layout::contains(&config.pages_dir, file.as_str()))
                    {
                        validation::title_identity(
                            old,
                            new,
                            Format::from_path(&self.path(file)?),
                            map,
                            titles,
                            &days,
                        )?;
                    }
                    refuse_marker_rewrite(old, new, Format::from_path(&self.path(file)?))?;
                    if renames.is_some() {
                        validation::page_bytes(to, new)?;
                    }
                }
                Ok(Prepared {
                    src: file.clone(),
                    dst: Some(to.clone()),
                    old,
                    new,
                    opaque_rev,
                    parsed: None,
                })
            }
            Step::Trash {
                file,
                expected,
                orphan_of,
            } => {
                if let Some(plan) = orphan_of {
                    self.check_orphan_asset(section, file, plan)?;
                }
                if file.as_str().starts_with("logseq/.tine-trash/") {
                    return Err(Why::Refused(Refusal::InvalidTarget(file.as_str().into())));
                }
                let opaque_rev = self.oversized_page_rev(file, expected)?;
                let old = if opaque_rev.is_some() {
                    None
                } else {
                    Some(self.stage(file, expected)?)
                };
                Ok(Prepared {
                    src: file.clone(),
                    dst: None,
                    old,
                    new: None,
                    opaque_rev,
                    parsed: None,
                })
            }
        }
    }
}

/// Refusal R-VCS-MARKERS for reference rewrites (og 21a, master a8fd4230d).
/// Threat scenario: an external VCS merge or a sync service left a referrer
/// mid-conflict; rewriting `[[Old]]` inside it would edit one or both sides
/// of a merge the user has not adjudicated. A caller (the rename) skips such
/// files and reports them; this is the store's backstop for any caller that
/// does not. A rewrite that changes nothing, or a byte-exact move, passes.
fn refuse_marker_rewrite(old: &[u8], new: &[u8], format: Format) -> Result<(), Why> {
    if old == new {
        return Ok(());
    }
    let found = std::str::from_utf8(old)
        .map(|text| tine_core::vcs_markers::vcs_conflict_markers(text, format))
        .unwrap_or_default();
    if found.is_empty() {
        return Ok(());
    }
    Err(Why::Refused(Refusal::ReadOnly(format!(
        "unresolved VCS merge conflict markers ({}); resolve them first",
        found.join(" ")
    ))))
}

/// A page save's checks by precondition (STEP3 §3.2). The transaction's
/// preflight composes them; the page host runs each where its precondition
/// holds, so none is added and none runs where it did not before.
impl PagePlan<'_> {
    /// Every page save, whatever its base: Guide-ephemeral, page target and
    /// nesting depth.
    pub(crate) fn page_save_target(&self, file: &FileId, doc: &PageDto) -> Result<(), Why> {
        page_save_target(doc, || self.page(file), file)
    }

    /// Create-only: a `CreateNew` save, and the page host's open of a path
    /// with no file. `name` is the name the new page claims.
    pub(crate) fn page_create_checks(&self, file: &FileId, name: &str) -> Result<(), Why> {
        self.disk_twin(file, None)?;
        self.absent(file)?;
        self.check_page_claim(
            file,
            Some(name),
            None,
            ClaimStage::Transaction { absent: true },
        )
    }
}

impl crate::host_seam::HostStore<'_> {
    /// Check whether creating `page` with `bytes` collides with an existing owner.
    /// Returns `Ok(Some(occupant))` for a journal-proposal claimant, `Ok(None)` when free,
    /// or `Err(Why)` (including `Refusal::Twin` / `Refusal::UnreadableOwner`) for page claims.
    pub fn check_creating_owner(
        &self,
        page: &PageId,
        bytes: Option<&[u8]>,
        proposal: Option<&crate::host_seam::DayProposal>,
        name: Option<Option<&str>>,
        source: Option<&FileId>,
    ) -> Result<Option<String>, Why> {
        if let Some(proposal) = proposal {
            use crate::store::page_read::{DayDepth, DayPath};
            let fail = |e: io::Error| Why::Failed(e.into());
            return match self.0.journal_day_path(proposal.day, DayDepth::Read) {
                Ok(DayPath::Proposed(path)) if path == proposal.path && path == *page => Ok(None),
                Ok(DayPath::File(path)) if path != *page => Ok(Some(path.to_string())),
                Ok(_) => Err(fail(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    page.to_string(),
                ))),
                Err(crate::StoreError::Io(error)) => Err(Why::Failed(error)),
                Err(crate::StoreError::Closed) => Err(fail(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "store closed",
                ))),
                Err(crate::StoreError::InvalidTarget(m) | crate::StoreError::PageSource(m)) => {
                    Err(fail(io::Error::new(io::ErrorKind::InvalidInput, m)))
                }
                Err(error) => Err(fail(io::Error::other(format!("{error:?}")))),
            };
        }
        let target = self.0.graph.root.join(page.as_str());
        let text = std::str::from_utf8(bytes.unwrap_or_default()).unwrap_or("");
        let proposed = self.0.graph.entry_for_path_in(&target, Some(text));
        let effective = name.unwrap_or_else(|| proposed.as_ref().map(|e| e.name.as_str()));
        self.0
            .page_plan(None)
            .check_page_claim(&page.file(), effective, source, ClaimStage::HostSave)
            .map(|()| None)
    }

    /// Check admission or open preconditions for `file`.
    /// When `for_open` is true, runs page-open creation checks and returns `Ok(false)`.
    pub fn check_admission(
        &self,
        file: &FileId,
        name: Option<&str>,
        source: Option<&FileId>,
        for_open: bool,
    ) -> Result<bool, Why> {
        let tx = self.0.page_plan(None);
        if for_open {
            if !tx.page(file) {
                return Err(Why::Refused(Refusal::InvalidTarget(file.as_str().into())));
            }
            if let Err(why) = tx.absent(file) {
                return if matches!(why, Why::Conflict { .. }) {
                    Ok(false)
                } else {
                    Err(why)
                };
            }
            return match tx.page_create_checks(file, name.unwrap_or_default()) {
                Ok(()) | Err(Why::Conflict { .. }) => Ok(false),
                Err(why) => Err(why),
            };
        }
        if let Some(source) = source {
            let absent = tx.available_move_destination(source, file)?;
            tx.twin(file, Some(source), absent)?;
            Ok(absent)
        } else if let Some(name) = name {
            tx.page_create_checks(file, name).map(|()| false)
        } else {
            tx.raw_create_slot(file).map(|()| false)
        }
    }

    /// Serialize an editor `PageDto` against `old` bytes under the store's content firewalls.
    pub fn serialize_host_input(
        &self,
        file: &FileId,
        doc: &PageDto,
        old: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Document), Why> {
        let tx = self.0.page_plan(None);
        tx.page_save_target(file, doc)?;
        let path = tx.path(file).map(WriteTarget::into_path).or_else(|why| {
            let moved = |e: io::Error| {
                e.get_ref()
                    .is_some_and(|i| i.is::<tine_files::root_binding::GraphRootMoved>())
            };
            if self.0.graph.root_binding.check().is_err_and(moved) {
                Ok(self.0.graph.root.join(file.as_str()))
            } else {
                Err(why)
            }
        })?;
        tx.serialize_page_at(&path, doc, old, false)
    }
}

impl PagePlan<'_> {
    /// Serialize `doc` at `path` over `old`, the bytes it replaces (None
    /// creates), with every content firewall: `guarded_save`'s (parse
    /// validation of both sides, VCS markers unless `resolving` them, the
    /// refusal R-VCS-MARKERS), and the page-header and Org round-trip
    /// firewalls in `prepare_page_bytes`. This is the one place og serializes
    /// page bytes for a save.
    fn serialize_page_at(
        &self,
        path: &Path,
        doc: &PageDto,
        old: Option<&[u8]>,
        resolving: bool,
    ) -> Result<(Vec<u8>, Document), Why> {
        serialize_page_at(&self.store.graph, path, doc, old, resolving)
    }
}

/// Whether a page save of `doc` is admitted at `file` (`is_page`: the file
/// is a page path): a Guide page is ephemeral, and content nested beyond 128
/// levels is refused. The one answer for the desktop's page saves and a
/// memory graph's ([`crate::WholeGraph::submit_page`]).
pub(crate) fn page_save_target(
    doc: &PageDto,
    is_page: impl FnOnce() -> bool,
    file: &FileId,
) -> Result<(), Why> {
    if doc.guide {
        return Err(Why::Refused(Refusal::InvalidTarget(
            "Guide pages are ephemeral".into(),
        )));
    }
    if !is_page() {
        return Err(Why::Refused(Refusal::InvalidTarget(file.as_str().into())));
    }
    if !crate::model::dto_depth_within_limit(doc) {
        return Err(Why::Refused(Refusal::InvalidTarget(
            "page content nesting exceeds 128 levels".into(),
        )));
    }
    Ok(())
}

/// The bytes `doc` becomes at `path` of `graph` over `old`
/// ([`PagePlan::serialize_page_at`]): the one page serializer, for the
/// desktop's saves and a memory graph's.
pub(crate) fn serialize_page_at(
    graph: &crate::model::Graph,
    path: &Path,
    doc: &PageDto,
    old: Option<&[u8]>,
    resolving: bool,
) -> Result<(Vec<u8>, Document), Why> {
    use crate::model::unchanged_save::{guarded_save, Guard};
    let prepare = |text: Option<&str>| graph.prepare_page_bytes(doc, path, text);
    guarded_save(old, path, resolving, prepare).map_err(|guard| match guard {
        Guard::Content(error) => content_refusal(error),
        Guard::Markers(why) => Why::Refused(Refusal::ReadOnly(why)),
        Guard::Prepare(error) => {
            if error.kind() == io::ErrorKind::PermissionDenied
                || error
                    .get_ref()
                    .is_some_and(|inner| inner.is::<crate::model::ParserPanicked>())
            {
                Why::Refused(Refusal::ReadOnly(error.to_string()))
            } else {
                Why::Failed(error.into())
            }
        }
    })
}

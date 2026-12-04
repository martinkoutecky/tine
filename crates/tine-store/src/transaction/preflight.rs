//! Preflight validation and byte preparation for graph transactions.

use super::*;
use tine_core::model::Format;

impl<'a> PagePlan<'a> {
    pub(super) fn path(&self, file: &FileId) -> Result<PathBuf, Why> {
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::save_path_resolution();
        let path = self
            .store
            .path_for_os_handoff(file, false)
            .map_err(|error| match error {
                StoreError::InvalidTarget(message) => Why::Refused(Refusal::InvalidTarget(message)),
                StoreError::Io(error)
                    if file.as_str().starts_with("logseq/.tine-trash/")
                        && error.kind() == io::ErrorKind::NotADirectory =>
                {
                    let target = self.store.graph.root.join(file.as_str());
                    failed_trash_dir(error.into(), target.parent().unwrap_or(&target))
                }
                StoreError::Io(error) => Why::Failed(error.into()),
                other => Why::Refused(Refusal::InvalidTarget(format!("{other:?}"))),
            })?;
        self.store
            .ensure_write_target(file, &path)
            .map_err(|error| match error.kind() {
                io::ErrorKind::InvalidInput => {
                    Why::Refused(Refusal::InvalidTarget(error.to_string()))
                }
                // Uninspectable now (REG-WIN-WRITE-TARGET-TRANSIENT): a failure, not outside.
                _ => Why::Failed(error.into()),
            })?;
        Ok(path)
    }

    pub(super) fn preflight_names(&self) -> Result<Vec<FileId>, (usize, Why)> {
        if self.store.is_closed() {
            return Err((0, Why::Refused(Refusal::Closed)));
        }
        if let Some(TxOutcome::NotCommitted { why, .. }) =
            self.config_write_failure().or_else(|| self.stale_view())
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
        names.sort_by(|a, b| a.as_str().cmp(b.as_str()));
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
    pub(super) fn prepare_steps(&mut self) -> Result<Vec<Prepared>, (usize, Why)> {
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
                #[allow(unused_mut)]
                let held = (rewrite, carried);
                let mut next =
                    this.preflight(step, &allocated, &mut titles, held, &mut observed)?;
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
        allocated: &HashSet<FileId>,
        titles: &mut validation::TitleIndexes,
        certified: (
            Option<Box<PreparedRewrite>>,
            Option<Arc<tine_core::cm_check::Content>>,
        ),
        observed: &mut Option<Arc<tine_core::cm_check::Content>>,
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
                    parsed: Some((path, parsed)),
                })
            }
            Step::Create { file, content } => {
                if file.as_str().starts_with("logseq/.tine-trash/")
                    || file.as_str().starts_with("logseq/.tine-")
                {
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
                    || (*area == Area::Meta && file.as_str().contains("/.tine-"))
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
                let format = tine_core::refs::RenameFormat {
                    names: name_format,
                    days: Some(&days),
                };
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
                if file
                    .as_str()
                    .starts_with(&format!("{}/", self.store.config().pages_dir))
                    && !merge
                {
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
                        let format = tine_core::refs::RenameFormat {
                            names: name_format,
                            days: Some(&days),
                        };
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
                    if let Some(map) = renames.as_ref().filter(|_| {
                        file.as_str()
                            .starts_with(&format!("{}/", self.store.config().pages_dir))
                    }) {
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
                    self.check_orphan_asset(file, plan)?;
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
        .map(|text| tine_core::concord_queue::vcs_conflict_markers(text, format))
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
    /// The one name/day claim guard. An absent destination claims its filename; a move
    /// exempts its source; a create also checks unreadable owners. Only a non-move
    /// transaction create uses live discovery when its name memo is cold. At most one
    /// preamble read per unindexed held key.
    pub(super) fn check_page_claim(
        &self,
        file: &FileId,
        name: Option<&str>,
        source: Option<&FileId>,
        stage: ClaimStage,
    ) -> Result<(), Why> {
        if matches!(stage, ClaimStage::Transaction { .. }) && !self.page(file) {
            return Ok(());
        }
        let path = self.path(file)?;
        let graph = &self.store.graph;
        let text = match stage {
            ClaimStage::Transaction { absent: false } => None,
            _ => Some(""),
        };
        let Some(entry) = graph.entry_for_path_in(&path, text) else {
            return Ok(());
        };
        let source = source.map(|source| graph.root.join(source.as_str()));
        let claimant_path = match (stage, entry.date_key) {
            (ClaimStage::HostSave, Some(day)) => self
                .store
                .indexed_journal_file(crate::Day(day))
                .map(|id| graph.root.join(id.as_str())),
            (ClaimStage::Transaction { .. }, _) if source.is_none() => graph
                .find_entry(&entry.name, entry.kind)
                .map(|existing| existing.path),
            _ => self
                .store
                .indexed_claimant(&entry.name, entry.kind, None)
                .map(|existing| existing.path),
        };
        let twin = claimant_path
            .filter(|existing| *existing != path && source.as_ref() != Some(existing))
            .or_else(|| graph.unindexed_held_claimant(&entry, source.as_deref()));
        if let Some(twin) = twin {
            return Err(Why::Refused(Refusal::Twin {
                existing: PageId::from(graph.rel_path(&twin)),
            }));
        }
        if source.is_none() && entry.kind == tine_names::PageKind::Page {
            self.unreadable_owner(file, &entry.name, name)?;
        }
        Ok(())
    }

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

    /// A creating host save has already checked the physical slot. Consult
    /// the name claim before renaming and again for the post-rename notice.
    pub(crate) fn creating_save_owner(
        &self,
        file: &FileId,
        name: Option<&str>,
        source: Option<&FileId>,
    ) -> Result<(), Why> {
        self.check_page_claim(file, name, source, ClaimStage::HostSave)
    }

    /// The page host's open of `file` (STEP3 §2): an eligible page target;
    /// with no file there, the page is being created, so the create-only
    /// checks run, as they run for a `CreateNew` save. A file that appears
    /// meanwhile makes it an ordinary open.
    pub(crate) fn page_open_checks(&self, file: &FileId, name: &str) -> Result<(), Why> {
        if !self.page(file) {
            return Err(Why::Refused(Refusal::InvalidTarget(file.as_str().into())));
        }
        match self.absent(file) {
            Ok(()) => {}
            Err(Why::Conflict { .. }) => return Ok(()),
            Err(why) => return Err(why),
        }
        match self.page_create_checks(file, name) {
            Err(Why::Conflict { .. }) => Ok(()),
            result => result,
        }
    }

    /// Admission must retain input typed after a root detaches. Serialization
    /// uses only the validated page id and the host's comparison bytes; the
    /// later graph save still crosses every physical target/root guard. Keep
    /// normal admission refusals (including child symlinks) while bound. Probe
    /// the root only after a failed target lookup, adding no successful-edit I/O.
    pub(crate) fn serialize_host_input(
        &self,
        file: &FileId,
        doc: &PageDto,
        old: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Document), Why> {
        self.page_save_target(file, doc)?;
        let path = self.path(file).or_else(|why| {
            if self.store.graph.root_binding.check().is_err_and(|error| {
                error
                    .get_ref()
                    .is_some_and(|inner| inner.is::<tine_files::root_binding::GraphRootMoved>())
            }) {
                Ok(self.store.graph.root.join(file.as_str()))
            } else {
                Err(why)
            }
        })?;
        self.serialize_page_at(&path, doc, old, false)
    }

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

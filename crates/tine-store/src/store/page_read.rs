//! Reading one page file for `Store::page`: the target's validation, the
//! read's revision and read-only state, and the publication of a change the
//! read observed (GH #623 BR3 split these out of `Store::page`).
use super::*;
use crate::model::ModelMark;

/// The journal files `Store::reconcile_unindexed_day` found for a day the
/// index resolved absent: the first held one's read, and the unheld ones it
/// asked the watcher to take in.
pub(super) struct UnindexedDay {
    day: tine_config::date::JournalDate,
    read: Option<PageRead>,
    unheld: Vec<PageId>,
}

/// Provenance of a page answer, carried from the content-selection seam.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum PageReadSource {
    /// An unheld file read.
    Disk,
    /// The held owner's indexed bytes.
    HeldBytes,
    /// The held owner's indexed absence, without reading disk.
    HeldAbsent,
    /// An unindexed or uncertain held identity, read from disk unpublished.
    HeldUnindexed,
}

/// Parsed page and the raw-byte revision used for a guarded save.
pub struct PageRead {
    /// Exact disk path identity. A case-alias request on a case-insensitive
    /// volume returns the file's disk spelling.
    pub id: PageId,
    /// The physical day this file claims.
    pub day: Option<i64>,
    /// Parsed document, retaining its intrinsic Org round-trip flag separately
    /// from the graph's config restriction in `read_only`.
    pub doc: PageDto,
    /// Revision of the bytes that produced `doc`.
    pub rev: FileRev,
    /// Reason the read is read-only: unreadable graph config or an intrinsic
    /// `doc.read_only` flag; a twin claim alone does not set it. Save checks
    /// disk safety again rather than trusting either caller-supplied flag.
    pub read_only: Option<String>,
    /// Where this answer obtained its bytes.
    pub source: PageReadSource,
}

/// A selection produced by the physical day owner.
pub struct DayDestination {
    day: Day,
    selection: DaySelection,
}

/// A vacant path selected for the ordinal retained by a creating host.
pub(crate) struct DayProposal {
    day: Day,
    path: PageId,
}

impl DayDestination {
    /// The ordinal asked of the owner and the answer it found.
    pub fn into_selection(self) -> (Day, DaySelection) {
        (self.day, self.selection)
    }
}

/// The result of examining the selected physical claim or proposed path.
pub enum DaySelection {
    /// The published file, without reading its body.
    Claim(PageId),
    /// The claimant and its revision-bearing read or path-local error.
    File(PageId, Result<PageRead, StoreError>),
    /// A vacant creation path subject to admission checks.
    Proposed(PageId),
    /// The selected claim is stale or the intended creation path is occupied.
    Unavailable,
}

enum DayPath {
    File(PageId),
    Proposed(PageId),
    Unavailable,
}

/// How much of a selected day's file the caller needs.
#[derive(Clone, Copy)]
pub enum DayDepth {
    /// Return the claim or proposal without reading the document body.
    Claim,
    /// Read and validate the claimed document at its current revision.
    Read,
}

impl Store {
    /// Read one physical page. `NotFound` alone means absence and permits an
    /// empty editable page; unsafe, parse, size, I/O and closed-store errors
    /// must surface as failures. From Ready on, every call holds the writer
    /// lock, even a miss. A new external file publishes `Origin::External`/`Created`; a changed
    /// known file publishes `Modified`. Equal bytes do not publish again.
    /// A readable duplicate-day stray is returned but never published or
    /// added to graph-wide answers. Missing files do not wait for initial
    /// parsing; present files remain directly readable after a failed initial
    /// parse, with publication deferred until successful `refresh()`.
    /// An accessible path below an unreadable directory is read directly.
    /// Observed edits may wait for parsing, another writer, restore or site
    /// publication. Case aliases return the file's actual disk spelling.
    /// Canonicality is answered from the published name index while it
    /// describes the current cache generation, so a read opens no other file
    /// (GH #623 BR3: rebuilding the live name index read every page preamble
    /// under the writer, ~2.8 s on Windows, and queued every other open
    /// behind it); a journal, or a stale publication, still asks the live
    /// index. Before Ready (initial parse, or a launch checkpoint served
    /// while the launch diff runs) a read takes no writer and publishes
    /// nothing: it parses the file directly, the revision comes from the
    /// same bytes, and the load or launch diff takes the file in, so a page
    /// opens in parse time whatever the graph is doing. Target parse costs
    /// O(bytes + blocks); publication adds O(P) metadata. Reads write no
    /// page bytes. A page a page host holds (A-H1, A-V4) is read through its
    /// owner, the page's only index writer: the read reads no bytes of the
    /// file and installs nothing from it. It compares the file's stamp, from
    /// the metadata the target check already reads, with the stamp of the
    /// owner's last indexed observation, by the watcher's Stamps-depth rule
    /// (time, size, identity, change time; a racy, missing or retry stamp
    /// never matches). On a match it answers the bytes the owner last
    /// published, and no file on both sides answers `NotFound`, a fresh
    /// absence. On a mismatch it hands the key to the owner as a watcher
    /// notification does, releases the writer and waits at most
    /// `OPERATION_WAIT` for that observation to be indexed, found unchanged
    /// or fail, then answers the owner's published bytes; a failed
    /// observation answers its read error, never `NotFound`. At the bound,
    /// or once the host has ended, it reads again without asking. Before the
    /// owner's first publication it parses the file without publishing it.
    /// An unchanged held page costs one map lookup over today's read; a
    /// changed one, or one whose stamp no owner read confirmed since an own
    /// save or a same-bytes replacement, the owner's one read, after which
    /// it is unchanged. Never on the page host driver's thread. A write
    /// parses the bytes its revision guards with [`Store::page_of`] instead.
    pub fn page(&self, id: &PageId) -> Result<PageRead, StoreError> {
        if matches!(*self.load.status.lock().unwrap(), LoadStatus::Loading) {
            if self.is_closed() {
                return Err(StoreError::Closed);
            }
            let (id, path) = self.page_spot(id)?;
            if let Some(((doc, day), source)) = self.held_page(&path)? {
                return self.page_read(id, doc, source, day);
            }
            let entry = self.page_entry(&id, &path)?;
            let (doc, day) = self.parse_page(&path, &entry, false)?;
            return self.page_read(id, doc, PageReadSource::Disk, day);
        }
        let (_writer, before, id, path) = self.ready_page_writer(id)?;
        if let Some(((doc, day), source)) = self.held_page(&path)? {
            return self.page_read(id, doc, source, day);
        }
        let text = self.graph.read_eligible_page(&path).ok().flatten();
        let entry = match text.as_deref() {
            Some(text) => self
                .graph
                .observe_entry_from_text(&path, text)
                .ok_or_else(|| StoreError::InvalidTarget(id.as_str().to_owned()))?,
            None => self.page_entry(&id, &path)?,
        };
        let canonical = self.is_canonical_page_claim(&entry);
        let (doc, day) = self.parse_page_in(&path, &entry, canonical, text.as_deref())?;
        let read = self.page_read(id, doc, PageReadSource::Disk, day)?;
        if self.graph.moved_since(before)
            && !matches!(*self.load.status.lock().unwrap(), LoadStatus::Failed(_))
        {
            self.publish_observed(&read, &path);
        }
        Ok(read)
    }

    pub(crate) fn indexed_journal_file(&self, day: Day) -> Option<PageId> {
        self.journal_ids.lock().unwrap().winner(day).cloned()
    }

    /// Select a physical journal by ordinal. Claim checks the published file
    /// or the proposed path. Read also observes accepted paths on a miss and
    /// validates the selected file's day from its body.
    pub fn journal_destination(
        &self,
        day: Day,
        depth: DayDepth,
    ) -> Result<DayDestination, StoreError> {
        let selection = match self.journal_day_path(day, depth)? {
            DayPath::File(id) if matches!(depth, DayDepth::Claim) => {
                #[cfg(feature = "test-faults")]
                tine_base::cost_counters::stamp_by_path();
                match fs::symlink_metadata(self.graph.root.join(id.as_str())) {
                    Ok(metadata) if metadata.is_file() => DaySelection::Claim(id),
                    Ok(_) => DaySelection::Unavailable,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        DaySelection::Unavailable
                    }
                    Err(error) => DaySelection::File(id, Err(StoreError::Io(error.into()))),
                }
            }
            DayPath::File(id) => match self.page(&id) {
                Ok(read) if read.day == Some(day.ordinal()) => {
                    DaySelection::File(read.id.clone(), Ok(read))
                }
                Ok(_) | Err(StoreError::NotFound(_)) => DaySelection::Unavailable,
                Err(StoreError::Closed) => return Err(StoreError::Closed),
                Err(error) => DaySelection::File(id, Err(error)),
            },
            DayPath::Proposed(id) => DaySelection::Proposed(id),
            DayPath::Unavailable => DaySelection::Unavailable,
        };
        Ok(DayDestination { day, selection })
    }

    /// Validate the requested proposal before custody. A read only: the
    /// creating save revalidates it ([`Self::check_journal_create`]).
    pub(crate) fn admit_journal_proposal(
        &self,
        day: Day,
        id: &PageId,
    ) -> Result<Option<DayProposal>, StoreError> {
        Ok(match self.journal_day_path(day, DayDepth::Read)? {
            DayPath::Proposed(path) if path == *id => Some(DayProposal { day, path }),
            _ => None,
        })
    }

    /// Revalidate a held proposal before its first save, without a body read.
    /// A concrete claimant prevents creation whether readable or unavailable.
    pub(crate) fn check_journal_create(
        &self,
        proposal: &DayProposal,
        id: &PageId,
    ) -> Result<Option<PageId>, StoreError> {
        match self.journal_day_path(proposal.day, DayDepth::Read)? {
            DayPath::Proposed(path) if path == proposal.path && path == *id => Ok(None),
            DayPath::File(path) if path != *id => Ok(Some(path)),
            _ => Err(StoreError::InvalidTarget(id.to_string())),
        }
    }

    fn journal_day_path(&self, day: Day, depth: DayDepth) -> Result<DayPath, StoreError> {
        if self.is_closed() {
            return Err(StoreError::Closed);
        }
        if let Some(id) = self.indexed_journal_file(day) {
            return Ok(DayPath::File(id));
        }
        let date = day.date();
        let config = self.config();
        let format = config.journal_format();
        let proposal =
            tine_names::propose(&config.config, &format, tine_names::ProposalOp::Day(day))
                .into_path();
        if matches!(depth, DayDepth::Read) {
            let files = self.observe_day_paths(
                date,
                &format,
                &[&config.config.journals_dir, &config.config.pages_dir],
            )?;
            let published = self.indexed_journal_file(day);
            let entries = files.into_iter().filter_map(|(id, _)| {
                let (_, path) = self.page_spot(&id).ok()?;
                self.graph
                    .entry_for_path(&path)
                    .filter(|entry| entry.date_key == Some(day.ordinal()))
            });
            let discovered = entries
                .min_by(|a, b| {
                    tine_names::compare_page_claimants(&config.config.journals_dir, a, b)
                })
                .and_then(|entry| entry.rel_path);
            if let Some(id) = published.or(discovered) {
                return Ok(DayPath::File(id));
            }
        }
        if self.move_occupant(&proposal.file())?.is_some() {
            return Ok(DayPath::Unavailable);
        }
        Ok(DayPath::Proposed(proposal))
    }

    fn observe_day_paths(
        &self,
        day: JournalDate,
        format: &tine_config::date::JournalFormat,
        directories: &[&str],
    ) -> Result<Vec<(PageId, Option<crate::watch::Stamp>)>, StoreError> {
        let mut paths = Vec::new();
        for stem in format.accepted_stems(day) {
            if stem.contains(['/', '\\']) {
                continue;
            }
            for directory in directories {
                for extension in tine_names::file_kind::GRAPH_TEXT_EXTENSIONS {
                    let id = PageId::from(format!("{directory}/{stem}.{extension}").as_str());
                    let path = self.graph.root.join(id.as_str());
                    #[cfg(feature = "test-faults")]
                    tine_base::cost_counters::stamp_by_path();
                    match fs::symlink_metadata(&path) {
                        Ok(metadata) => {
                            paths.push((id, crate::watch::stamp_from_metadata(&metadata)))
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                        Err(error) => return Err(StoreError::Io(error.into())),
                    }
                }
            }
        }
        Ok(paths)
    }

    /// The validated page file `id` names: its disk spelling, path and
    /// listing entry. Refuses a symlinked page or one outside the areas.
    pub(super) fn page_target(
        &self,
        id: &PageId,
    ) -> Result<(PageId, PathBuf, PageEntry), StoreError> {
        let (id, path) = self.page_spot(id)?;
        let entry = self.page_entry(&id, &path)?;
        Ok((id, path, entry))
    }

    /// [`Self::page_target`]'s checks that read no page file: its disk
    /// spelling and path, refusing a symlinked page or one outside the areas.
    pub(crate) fn page_spot(&self, id: &PageId) -> Result<(PageId, PathBuf), StoreError> {
        self.page_spot_observed(id).map(|(id, path, _)| (id, path))
    }

    /// [`Self::page_spot`] with the file's metadata its symlink check read:
    /// what a held page's read stamps (A-H1), at no added system call.
    pub(super) fn page_spot_observed(
        &self,
        id: &PageId,
    ) -> Result<(PageId, PathBuf, std::io::Result<fs::Metadata>), StoreError> {
        if self.as_page(&id.file()).is_none() {
            return Err(StoreError::InvalidTarget(id.as_str().to_owned()));
        }
        let id = self.disk_spelling(id).unwrap_or_else(|| id.clone());
        // v0.6.5's page walker never indexes a symlinked page file (it could
        // expose a file outside the graph), so no listing hands out such an
        // id; refuse one here too. Ancestors must stay inside the area. The
        // read itself uses the lexical path, which is the page's identity.
        let path = self.graph.root.join(id.as_str());
        self.path_for_os_handoff(&id.file(), false)?;
        let metadata = fs::symlink_metadata(&path);
        if metadata
            .as_ref()
            .is_ok_and(|meta| meta.file_type().is_symlink())
        {
            return Err(StoreError::InvalidTarget(id.as_str().to_owned()));
        }
        Ok((id, path, metadata))
    }

    /// `Store::page`'s writer from Ready, the cache generation it was taken
    /// at and the page's target. A held page whose file moved since its
    /// owner's last indexed observation first waits, without the writer, at
    /// most `OPERATION_WAIT` for the owner to observe it (A-H1); the target
    /// is then read again without asking twice. A failed observation is its
    /// read error.
    pub(super) fn ready_page_writer(
        &self,
        id: &PageId,
    ) -> Result<(std::sync::MutexGuard<'_, ()>, ModelMark, PageId, PathBuf), StoreError> {
        debug_assert!(
            !crate::watch::on_observer_thread(),
            "Store::page on the page host driver thread would wait for itself"
        );
        let mut asked: Option<(PageId, PathBuf)> = None;
        loop {
            let waiting = Instant::now();
            let writer = self.writer.lock().unwrap();
            self.graph.diag.page_writer_wait(waiting.elapsed());
            let before = self.graph.model_mark();
            if self.is_closed() {
                return Err(StoreError::Closed);
            }
            let (id, path) = match asked.take() {
                Some(spot) => spot,
                None => {
                    let (id, path, metadata) = self.page_spot_observed(id)?;
                    if let Some(told) = self.held_observation_owed(&path, &metadata) {
                        // The driver takes the writer first: never wait holding it.
                        drop(writer);
                        // Its read error, never `NotFound`: whatever its kind,
                        // the file was not observed absent.
                        if let Ok(Err(error)) = told.recv_timeout(self.held_read_wait()) {
                            return Err(StoreError::Io(error.into()));
                        }
                        asked = Some((id, path));
                        continue;
                    }
                    (id, path)
                }
            };
            return Ok((writer, before, id, path));
        }
    }

    /// How long a held page's read waits for its owner's observation.
    fn held_read_wait(&self) -> std::time::Duration {
        #[cfg(test)]
        if let Some(wait) = *self.held_read_wait.lock().unwrap() {
            return wait;
        }
        crate::watch::OBSERVED_WAIT
    }

    /// The page at `path`, if a host holds it and its file moved since its
    /// owner's last indexed observation (A-H1): the owner is asked to observe
    /// it, as a watcher notification asks, and the returned receiver is told
    /// once that observation settled. `metadata` is the read's own
    /// `symlink_metadata` of the file; a failed one (other than a missing
    /// file) never matches. None, at the cost of one map lookup, when no host
    /// holds the page, its owner has not indexed it (the read parses the
    /// file), the stamp matches, or no owner is attached. The caller holds
    /// the writer and must release it before waiting.
    pub(super) fn held_observation_owed(
        &self,
        path: &Path,
        metadata: &std::io::Result<fs::Metadata>,
    ) -> Option<std::sync::mpsc::Receiver<std::io::Result<()>>> {
        if !matches!(
            self.graph.source(path),
            crate::model::Source::Held(_) | crate::model::Source::HeldAbsent
        ) {
            return None;
        }
        let now = match metadata {
            Ok(metadata) => crate::watch::stamp_from_metadata(metadata).map(Some),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(None),
            Err(_) => None,
        };
        if now.is_some_and(|now| self.watch.unchanged_since_observed(path, now.as_ref())) {
            return None;
        }
        let key = self.graph.held_key(path)?;
        let (done, told) = std::sync::mpsc::channel();
        let asked = self.watch.forward_observed(key, done);
        #[cfg(feature = "test-faults")]
        if asked {
            tine_base::cost_counters::held_read_forward();
        }
        asked.then_some(told)
    }

    /// A journal day `day` the owner answers absent may have arrived
    /// unobserved under another accepted file name (GH #863, D3): stat each,
    /// the day's accepted stems (`JournalFormat::accepted_stems`) times the
    /// graph-text extensions. A hit the watcher has not observed is read and
    /// published before this returns: an unheld one by the watcher's
    /// exact-path reconcile under the writer, a held one through its owner
    /// as a held page's read is (`Store::page`, writer released), whose read
    /// error this returns. `None` when none exists; a stat error other than
    /// NotFound is returned. A bounded number of stats under the writer;
    /// nothing is read unless found. CM's real-name owner must leave the
    /// canonical day title unclaimed; a masked journal is no day's file.
    pub(super) fn reconcile_unindexed_day(
        &self,
        day: JournalDate,
        view: &WholeGraph,
    ) -> Result<Option<UnindexedDay>, StoreError> {
        let format = &view.journal_format;
        let key = tine_names::page_key(&format.title(day));
        if view.graph.real_page_owners().get(key.as_str()).is_some() {
            return Ok(None);
        }
        // From Ready only: a served launch checkpoint's diff holds the writer
        // and reconciles every file itself, and a read never waits for it.
        if !matches!(*self.load.status.lock().unwrap(), LoadStatus::Ready) {
            return Ok(None);
        }
        let directory = self.graph.current_config().journals_dir.clone();
        let writer = self.writer.lock().unwrap();
        if self.is_closed() {
            return Ok(None);
        }
        // Every existing candidate is kept for the fallback read (review r4):
        // a file the watcher already refused stays unchanged since observed,
        // yet it is still no absence. Only unobserved ones are reconciled. A
        // stat error other than NotFound is no absence either.
        let mut held = Vec::new();
        let mut unheld = Vec::new();
        let mut fresh = HashSet::new();
        for (id, now) in self.observe_day_paths(day, format, &[&directory])? {
            let path = self.graph.root.join(id.as_str());
            if matches!(self.graph.source(&path), crate::model::Source::Disk) {
                if !self.watch.unchanged_since_observed(&path, now.as_ref()) {
                    fresh.insert(path);
                }
                unheld.push(id);
            } else {
                held.push(id);
            }
        }
        if held.is_empty() && unheld.is_empty() {
            return Ok(None);
        }
        self.watch.reconcile_raced(&fresh);
        drop(writer);
        let mut read = None;
        for id in held {
            match self.page(&id) {
                Ok(page) => read = read.or(Some(page)),
                Err(StoreError::NotFound(_)) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(Some(UnindexedDay { day, read, unheld }))
    }

    /// The day `reconcile_unindexed_day` found when the name still resolves
    /// absent after it (GH #863 review r3): a held file's read (an owner's
    /// first publication may not have happened yet; the read stays
    /// unpublished, owner-only indexing), else the first unheld file the
    /// watcher could not take in, read through `page` so its read error
    /// (invalid UTF-8, a sharing violation) reaches the caller instead of an
    /// empty day. CM's latest real-name owner must still leave the title
    /// unclaimed after reconciliation. One page read at most per candidate.
    pub(super) fn unindexed_day_read(
        &self,
        day: UnindexedDay,
        view: &WholeGraph,
    ) -> Result<Option<PageRead>, StoreError> {
        let key = tine_names::page_key(&view.journal_format.title(day.day));
        if view.graph.real_page_owners().get(key.as_str()).is_some() {
            return Ok(None);
        }
        if day.read.is_some() {
            return Ok(day.read);
        }
        for id in day.unheld {
            match self.page(&id) {
                Ok(read) => return Ok(Some(read)),
                Err(StoreError::NotFound(_)) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(None)
    }

    /// The listing entry of the page file at `path` (its preamble names it).
    pub(super) fn page_entry(&self, id: &PageId, path: &Path) -> Result<PageEntry, StoreError> {
        self.graph
            .entry_for_path(path)
            .ok_or_else(|| StoreError::InvalidTarget(id.as_str().to_owned()))
    }

    /// A read of a page a host holds (A-V4, A-H1): its owner's indexed
    /// bytes, named and parsed from them, with no read of the file; one
    /// its owner has not indexed yet is parsed from the file, unpublished.
    /// None for a page no host holds.
    pub(super) fn held_page(
        &self,
        path: &Path,
    ) -> Result<Option<((PageDto, Option<i64>), PageReadSource)>, StoreError> {
        let (read, source) = match self.graph.source(path) {
            crate::model::Source::Disk => return Ok(None),
            crate::model::Source::Held(bytes) => (
                page_dto(|| self.graph.page_dto_and_day(path, &bytes)),
                PageReadSource::HeldBytes,
            ),
            crate::model::Source::HeldAbsent => {
                return Err(StoreError::NotFound(PageReadSource::HeldAbsent))
            }
            crate::model::Source::HeldUnindexed => (
                page_dto(|| self.graph.load_by_validated_path(path)),
                PageReadSource::HeldUnindexed,
            ),
        };
        read.map(|doc| Some((doc, source)))
            .map_err(|error| match error {
                StoreError::NotFound(_) => StoreError::NotFound(source),
                other => other,
            })
    }

    /// A parsed page as a read: its revision and read-only state.
    pub(super) fn page_read(
        &self,
        id: PageId,
        doc: PageDto,
        source: PageReadSource,
        day: Option<i64>,
    ) -> Result<PageRead, StoreError> {
        let rev = FileRev(doc.rev.clone().ok_or(StoreError::NotFound(source))?);
        let read_only = if self.config().problem.is_some() {
            Some("config.edn could not be read; graph is read-only".to_owned())
        } else {
            doc.read_only
                .then(|| "Org file does not round-trip".to_owned())
        };
        Ok(PageRead {
            id,
            day,
            doc,
            rev,
            read_only,
            source,
        })
    }

    /// Parse one page file no host holds: the canonical claimant through
    /// the cache (which it reconciles), any other file directly.
    pub(super) fn parse_page(
        &self,
        path: &Path,
        entry: &PageEntry,
        canonical: bool,
    ) -> Result<(PageDto, Option<i64>), StoreError> {
        self.parse_page_in(path, entry, canonical, None)
    }

    fn parse_page_in(
        &self,
        path: &Path,
        entry: &PageEntry,
        canonical: bool,
        text: Option<&str>,
    ) -> Result<(PageDto, Option<i64>), StoreError> {
        page_dto(|| {
            #[cfg(test)]
            if text.map_or_else(
                || {
                    fs::read_to_string(path)
                        .is_ok_and(|s| s.contains("__TINE_TEST_PAGE_PARSE_PANIC__"))
                },
                |s| s.contains("__TINE_TEST_PAGE_PARSE_PANIC__"),
            ) {
                panic!("deterministic test page parser panic");
            }
            match (canonical, text) {
                (true, Some(text)) => self
                    .graph
                    .load_observed_content(entry, text, true)
                    .map(Some),
                (false, Some(text)) => Ok(Some((Graph::dto_of(entry, text), entry.date_key))),
                (true, None) => self.graph.load_observed_page(entry).map(Some),
                (false, None) => self.graph.load_by_validated_path(path),
            }
        })
    }

    /// The page `id` parsed from `bytes`, as a read of its file holding
    /// them would answer: for a caller that already read the file (with
    /// [`Store::read`]) and writes under that read's revision, so what it
    /// writes is computed from the bytes the revision guards (A-V4b).
    /// [`Store::page`] reads the file itself. Writes nothing. Cost O(bytes
    /// + blocks).
    pub fn page_of(&self, id: &PageId, bytes: &[u8]) -> Result<PageRead, StoreError> {
        // `page_target`'s checks without its read of the file's preamble:
        // `bytes` name the page, so the file's own bytes are never consulted.
        let (id, path) = self.page_spot(id)?;
        (self.graph.page_entry_in(&path, Some("")))
            .ok_or_else(|| StoreError::InvalidTarget(id.as_str().to_owned()))?;
        let (doc, day) = page_dto(|| self.graph.page_dto_and_day(&path, bytes))?;
        self.page_read(id, doc, PageReadSource::Disk, day)
    }

    /// Hold page `id` as a page host does, with no host running: its index
    /// and reads answer the bytes on disk now until the store closes
    /// (A-V4). The caller's later disk edits stay unindexed.
    #[cfg(any(test, feature = "test-faults"))]
    pub fn hold_page(&self, id: &PageId) -> Result<(), StoreError> {
        let _writing = self.writing();
        let (id, path, _) = self.page_target(id)?;
        let bytes = fs::read(&path).map_err(StoreError::from_io)?;
        self.graph.hold_unhosted(id.as_str());
        let _ = (self.graph).publish_owned(id.as_str(), Some(Arc::from(bytes)), None);
        Ok(())
    }

    /// Publish a change `read` observed on disk (its cache entry moved): a
    /// file the published view names ([`Self::snapshot_knows`]) is
    /// `Modified`, any other `Created`.
    pub(super) fn publish_observed(&self, read: &PageRead, path: &Path) {
        let (id, rev) = (&read.id, &read.rev);
        let known = self.snapshot_knows(path);
        let raced = self.watch.note_own(&[(id.file(), Some(rev.clone()))]);
        self.changes.publish(
            Origin::External,
            vec![(
                id.file(),
                if known {
                    ChangeKind::Modified
                } else {
                    ChangeKind::Created
                },
                Some(rev.clone()),
            )],
            false,
        );
        self.watch.reconcile_raced(&raced);
    }
}

/// One page's DTO from `parse`, with lsdoc's deliberate panics and the
/// read's errors mapped to the store's.
fn page_dto<T>(parse: impl FnOnce() -> std::io::Result<Option<T>>) -> Result<T, StoreError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(parse))
        .map_err(|panic| {
            let reason = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_else(|| "page parser panicked".to_owned());
            StoreError::Unparseable(reason)
        })?
        .map_err(|error| {
            if let Some(panicked) = (error.get_ref())
                .and_then(|inner| inner.downcast_ref::<crate::model::ParserPanicked>())
            {
                return StoreError::Unparseable(panicked.to_string());
            }
            if error.kind() == std::io::ErrorKind::InvalidData
                && error
                    .get_ref()
                    .and_then(|inner| inner.downcast_ref::<crate::model::ParseInputTooLarge>())
                    .is_none()
            {
                StoreError::Undecodable
            } else {
                StoreError::from_io(error)
            }
        })?
        .ok_or(StoreError::NotFound(PageReadSource::Disk))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_config_restriction_does_not_erase_the_pages_intrinsic_read_only_reason() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("pages")).unwrap();
        fs::create_dir_all(temp.path().join("logseq")).unwrap();
        fs::write(temp.path().join("pages/a.md"), "- disk\n").unwrap();
        fs::write(temp.path().join("logseq/config.edn"), b"{:a \"\xff\"}\n").unwrap();
        let (store, _, _) = Store::open(temp.path(), Default::default()).unwrap();
        let read = store.page(&PageId::from("pages/a.md")).unwrap();
        assert!(
            read.read_only.is_some(),
            "the graph restriction still applies"
        );
        assert!(!read.doc.read_only, "the Markdown file itself round-trips");
        store.close();
    }

    #[test]
    fn page_read_carries_the_selected_source_including_absence() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("pages")).unwrap();
        fs::write(temp.path().join("pages/a.md"), "- disk\n").unwrap();
        let (store, _, _) = Store::open(temp.path(), Default::default()).unwrap();
        store.whole_graph().unwrap();
        store
            .watch
            .core_for_load()
            .deaf
            .store(true, Ordering::Release);
        let id = PageId::from("pages/a.md");
        assert_eq!(store.page(&id).unwrap().source, PageReadSource::Disk);
        store.graph.hold_unhosted(id.as_str());
        assert_eq!(
            store.page(&id).unwrap().source,
            PageReadSource::HeldUnindexed
        );
        fs::remove_file(temp.path().join("pages/a.md")).unwrap();
        assert!(matches!(
            store.page(&id),
            Err(StoreError::NotFound(PageReadSource::HeldUnindexed))
        ));
        store
            .graph
            .publish_owned(id.as_str(), Some(Arc::from(&b"- owner\n"[..])), None)
            .unwrap();
        let read = store.page(&id).unwrap();
        assert_eq!(read.source, PageReadSource::HeldBytes);
        assert_eq!(read.doc.blocks[0].raw, "owner");
        store.graph.publish_owned(id.as_str(), None, None).unwrap();
        assert!(matches!(
            store.page(&id),
            Err(StoreError::NotFound(PageReadSource::HeldAbsent))
        ));
        store.close();
    }
}

impl Store {
    /// Whether a streaming descriptor still names the live validated file.
    /// Cost O(1) open/identity checks, no content read. IO/path failures are
    /// errors; false means external editor/sync replacement. A later external
    /// replacement can still occur after this observation.
    pub fn read_is_current(&self, file: &FileId, input: &File) -> Result<bool, StoreError> {
        let (live, _) = self.open_read(file)?;
        let held = same_file::Handle::from_file(input.try_clone().map_err(StoreError::from_io)?)
            .map_err(StoreError::from_io)?;
        let current = same_file::Handle::from_file(live).map_err(StoreError::from_io)?;
        Ok(held == current)
    }
}

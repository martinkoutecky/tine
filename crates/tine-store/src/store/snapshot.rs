//! Immutable publication capture: changed paths and names patch persistent roots.
use super::*;
use crate::model::derived::Named;
use std::collections::HashSet;

impl Store {
    /// The listed journal day is a feed candidate when its title's winning
    /// claimant holds that day. Two published name-bucket lookups and one
    /// day-index lookup. The provisional feed before the first publication
    /// uses the journal names discovered at open, as the first listing does.
    pub fn journal_feed_file(&self, day: Day) -> Option<PageId> {
        let title = self
            .graph
            .current_journal_format()
            .title(JournalDate::from_ordinal(day.0));
        let holds_day =
            |winner: &PageEntry| winner.kind == PageKind::Journal && winner.date_key == Some(day.0);

        let snapshot = self.changes.snapshot.read().unwrap().clone();
        let active = if let Some(snapshot) = snapshot {
            snapshot
                .names
                .bucket(&title, PageKind::Page)
                .first()
                .into_iter()
                .chain(snapshot.names.bucket(&title, PageKind::Journal).first())
                .min_by(|a, b| {
                    tine_names::compare_page_claimants(&snapshot.config.config.journals_dir, a, b)
                })
                .is_none_or(holds_day)
        } else {
            self.graph
                .find_claimants(&title, PageKind::Journal)
                .first()
                .is_none_or(holds_day)
        };
        active.then(|| self.journal_id(day, false))
    }

    /// Use the latest published identity index for a move or a creating host save.
    /// Before the first publication, live discovery still supplies the index;
    /// never wait for the load worker while holding the transaction writer lock.
    /// An exact day restricts a shared journal label to its day's files.
    pub(crate) fn indexed_claimant(
        &self,
        name: &str,
        kind: PageKind,
        day: Option<Day>,
    ) -> Option<PageEntry> {
        let holds = |entry: &PageEntry| day.is_none_or(|day| entry.date_key == Some(day.0));
        if let Some(snapshot) = self.changes.snapshot.read().unwrap().as_ref() {
            return snapshot
                .names
                .bucket(name, kind)
                .iter()
                .find(|entry| holds(entry))
                .cloned();
        }
        self.graph
            .find_claimants(name, kind)
            .into_iter()
            .find(holds)
    }

    /// Whether `entry`, read by path, is the winning claimant of its name
    /// (GH #623 BR3). An ordinary page is answered from the published name
    /// index while that index describes the current cache generation, so no
    /// other file is opened; a file the index does not list under this name
    /// yet (new, or retitled before the watcher saw it) is ranked against
    /// the listed claimants by the one claimant order. A journal, or a stale
    /// or absent publication, asks the live index (a journal walk lists
    /// journal file names only). Erring towards "not canonical" is safe: the
    /// page is then parsed directly and its revision still comes from the
    /// bytes served.
    pub(crate) fn canonical_claim(&self, entry: &PageEntry) -> bool {
        if entry.kind == PageKind::Page {
            if let Some(snapshot) = self
                .changes
                .snapshot
                .read()
                .unwrap()
                .as_ref()
                .filter(|snapshot| snapshot.cache_generation == self.graph.cache_generation())
            {
                let listed = snapshot.names.bucket(&entry.name, entry.kind);
                if listed.iter().any(|claimant| claimant.path == entry.path) {
                    return listed[0].path == entry.path;
                }
                let journals_dir = &snapshot.config.config.journals_dir;
                return listed.iter().all(|claimant| {
                    tine_names::compare_page_claimants(journals_dir, entry, claimant).is_lt()
                });
            }
        }
        self.graph
            .find_entry(&entry.name, entry.kind)
            .is_some_and(|found| found.path == entry.path)
    }
}

impl WholeGraph {
    /// The captured diagnostic for one exact graph-relative path. O(log U)
    /// comparisons for U unreadable entries, with no allocation or disk read.
    pub fn unreadable_file_reason(&self, path: &str) -> Option<&str> {
        let unreadable = self._snapshot.names.unreadable();
        let index = unreadable
            .binary_search_by(|(file, _)| {
                #[cfg(feature = "test-faults")]
                tine_base::cost_counters::unreadable_path_probe();
                file.as_str().cmp(path)
            })
            .ok()?;
        Some(&unreadable[index].1)
    }

    pub(super) fn name_claimants(&self, name: &str, kind: PageKind) -> Vec<PageEntry> {
        self._snapshot.names.bucket(name, kind).to_vec()
    }
    pub(super) fn all_name_claimants(&self, name: &str) -> Vec<PageEntry> {
        self._snapshot.names.both_buckets(name)
    }
}

/// Test-only hook on snapshot publication: a pause before a snapshot is
/// published.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct PublishHooks {
    pub(crate) pause: Mutex<Option<super::TestPause>>,
}

#[cfg(test)]
impl PublishHooks {
    pub(super) fn before_publish(&self) {
        super::pause_at_hook(&self.pause);
    }
}

/// What one capture patches: the publication's files and the rows the cache
/// changed that no publication named. Held outside the capture because taking
/// those rows is not repeatable, and a capture that panics is retried.
#[derive(Default)]
pub(super) struct PendingFiles {
    files: Vec<(FileId, ChangeKind, Option<FileRev>)>,
    /// Paths whose rows a hold or respelling retired since the last capture
    /// (E105): each is renamed from what it names now.
    retired: HashSet<FileId>,
    /// Rows the cache changed that no publication named (a host save while
    /// the graph is Failed publishes nothing, and the recovery's diff names
    /// only what it found): every index patches them now.
    unnamed: bool,
}

impl PendingFiles {
    pub(super) fn of(files: &[(FileId, ChangeKind, Option<FileRev>)], graph: &Graph) -> Self {
        let mut pending = Self {
            files: files.to_vec(),
            ..Self::default()
        };
        pending.take_rows(graph);
        pending
    }

    pub(super) fn take_rows(&mut self, graph: &Graph) {
        for path in graph.take_retired() {
            let id = FileId::from(graph.rel_path(&path));
            if !self.files.iter().any(|(file, _, _)| *file == id) {
                self.files.push((id.clone(), ChangeKind::Modified, None));
                self.retired.insert(id);
            }
        }
        for path in graph.take_touched() {
            let id = FileId::from(graph.rel_path(&path));
            if !self.files.iter().any(|(file, _, _)| *file == id) {
                self.files.push((id.clone(), ChangeKind::Modified, None));
                self.retired.insert(id);
                self.unnamed = true;
            }
        }
    }

    /// One of these files alone, to learn which one a capture panics on.
    pub(super) fn only(&self, file: &(FileId, ChangeKind, Option<FileRev>)) -> Self {
        Self {
            files: vec![file.clone()],
            retired: self.retired.clone(),
            unnamed: self.unnamed,
        }
    }

    pub(super) fn files(&self) -> &[(FileId, ChangeKind, Option<FileRev>)] {
        &self.files
    }
}

/// Multi-row patch failure that no individual row explains. Root-scoped like
/// the full-index fault; solo probes pass, so containment cannot blame a page.
#[cfg(any(test, feature = "test-faults"))]
pub(super) static TEST_PATCH_PANIC_ROOTS: std::sync::Mutex<Vec<PathBuf>> =
    std::sync::Mutex::new(Vec::new());

impl Snapshot {
    /// The entry this generation holds for `path`: its name, its kind and
    /// the day it actually claims (CM SPEC §2.1: a `title::` may name a day
    /// other than its file name's), as the
    /// claimant index recorded it from the file's bytes. An incremental
    /// update takes the day a file held from here, never from its path or
    /// its displayed name. O(claimants of that name).
    fn held_entry(&self, path: &Path) -> Option<&PageEntry> {
        self.names.claimant_at(path)
    }

    /// The active pages changed by this publication, including opening
    /// siblings that no physical write touched. Physical evidence stays in
    /// Change::files for conflict refresh and mutation bookkeeping.
    pub(super) fn page_changes(
        &self,
        old: Option<&Self>,
        origin: Origin,
        files: &[(FileId, ChangeKind, Option<FileRev>)],
    ) -> Vec<(FileId, ChangeKind, PageKind, String)> {
        if origin == Origin::Own {
            return Vec::new();
        }
        let kinds: HashMap<_, _> = files
            .iter()
            .map(|(id, kind, _)| (id.as_str(), *kind))
            .collect();
        let mut paths: Vec<_> = files
            .iter()
            .map(|(id, _, _)| id.as_str().to_owned())
            .collect();
        paths.extend(self.graph.semantic_changed_paths.iter().cloned());
        let mut seen = HashSet::new();
        paths.retain(|path| seen.insert(path.clone()));
        let mut pages = Vec::new();
        fn get<'a>(
            snapshot: &'a Snapshot,
            path: &str,
        ) -> Option<&'a (PageEntry, Arc<tine_core::doc::Document>)> {
            snapshot
                .graph
                .pages
                .positions
                .get(path)
                .and_then(|&slot| snapshot.graph.pages.get(slot))
        }
        for path in paths {
            let before = old.and_then(|snapshot| get(snapshot, &path));
            let after = get(self, &path);
            if let Some((entry, doc)) = after {
                if before.is_some_and(|(previous, previous_doc)| {
                    previous.name == entry.name
                        && previous.kind == entry.kind
                        && (Arc::ptr_eq(previous_doc, doc) || previous_doc == doc)
                }) {
                    continue;
                }
                let change = kinds
                    .get(path.as_str())
                    .copied()
                    .unwrap_or(ChangeKind::Modified);
                pages.push((FileId::from(path), change, entry.kind, entry.name.clone()));
            } else if let Some((entry, _)) = before {
                // A demoted file or removed opening with a replacement is
                // represented by the new opening file's event, not deletion
                // of a logical page that still exists.
                if self
                    .graph
                    .real_page_owners()
                    .opening_entry(&tine_names::page_key(&entry.name))
                    .is_none()
                {
                    pages.push((
                        FileId::from(path),
                        ChangeKind::Removed,
                        entry.kind,
                        entry.name.clone(),
                    ));
                }
            }
        }
        pages
    }

    pub(super) fn capture(
        graph: &Graph,
        config: &RwLock<ConfigState>,
        old: Option<&Snapshot>,
        pending: &PendingFiles,
        config_changed: bool,
        rebuild: bool,
        rev: GraphRev,
        published: &HashMap<FileId, PageEntry>,
        targets: &super::change_summary::RegisteredTargets,
    ) -> Self {
        // The publication caller holds the store writer lock. A load worker
        // publishes only after its initial parse has finished.
        graph.with_pages(|_| ());
        let config = config.read().unwrap().clone();
        let journal_format = graph.current_journal_format();
        let PendingFiles {
            files,
            retired,
            unnamed,
        } = pending;
        let unnamed = *unnamed;
        let changed_names: Vec<_> = files
            .iter()
            .filter_map(|(id, kind, _)| {
                let path = graph.root.join(id.as_str());
                if !crate::model::graph_text_eligible(&graph.root, &path, &graph.current_config())
                    || !matches!(
                        kind,
                        ChangeKind::Created | ChangeKind::Modified | ChangeKind::Removed
                    )
                {
                    return None;
                }
                let old_name = old.and_then(|snapshot| snapshot.names.name_by_path().get(&path));
                // A removal is the entry the previous generation held (R2):
                // no file is read for it, and it keeps the day it held.
                let removed = || {
                    let held = old?.held_entry(&path)?;
                    Some((ChangeKind::Removed, held.clone()))
                };
                if *kind == ChangeKind::Removed {
                    return removed();
                }
                // A transaction's own publication named the page from the
                // bytes it cached, under the same writer lock and config; an
                // external write since then is the watcher's next change.
                let entry = match published.get(id) {
                    Some(entry) if !config_changed => entry.clone(),
                    _ => match graph.named_entry(&path) {
                        Named::Entry(entry) => entry,
                        Named::Absent => return removed(),
                        Named::NotAPage => return None,
                    },
                };
                let kind = match retired.contains(id) {
                    true if old_name.is_none() => ChangeKind::Created,
                    _ => *kind,
                };
                // A journals-directory file is named by its file name alone; a
                // day elsewhere is named by its bytes (CM SPEC §2.1).
                if kind == ChangeKind::Modified && path.starts_with(graph.journals_path()) {
                    return None;
                }
                // A short-year title can be shared across centuries.
                if kind == ChangeKind::Modified
                    && old_name
                        .is_some_and(|(kind, name)| *kind == entry.kind && *name == entry.name)
                    && old
                        .and_then(|snapshot| snapshot.held_entry(&path))
                        .is_some_and(|held| held.date_key == entry.date_key)
                {
                    return None;
                }
                Some((kind, entry))
            })
            .collect();
        // `rebuild` (the Settings "Rescan graph") recomputes every derived answer
        // from the cache instead of carrying the previous generation's.
        let name_set_changed =
            config_changed || rebuild || old.is_none() || !changed_names.is_empty();
        // The files whose name came, left or moved, for the precise summary.
        let named_paths: Vec<PathBuf> = changed_names
            .iter()
            .map(|(_, entry)| entry.path.clone())
            .collect();
        let mut name_by_path = old
            .map(|old| Arc::clone(old.names.name_by_path()))
            .unwrap_or_default();
        let (list, claimants) = if config_changed || rebuild || old.is_none() {
            let (list, claimants) = graph.snapshot_name_roots();
            #[cfg(test)]
            if rebuild {
                super::pause_at_hook(&graph.rebuild_names_captured_pause);
            }
            name_by_path = Arc::new(
                claimants
                    .values()
                    .flatten()
                    .map(|entry| (entry.path.clone(), (entry.kind, entry.name.clone())))
                    .collect(),
            );
            (list, claimants)
        } else if !changed_names.is_empty() {
            let previous = old.expect("name index from old generation");
            let mut list = Arc::clone(&previous.list);
            let mut claimants = Arc::clone(previous.names.claimants());
            let journals_dir = graph.current_config().journals_dir.clone();
            for (kind, entry) in changed_names {
                let path = entry.path.clone();
                let buckets = Arc::make_mut(&mut claimants);
                // The day this file named before, when a retitle moved it off
                // that day: its next claimant takes the day.
                let old_day = (previous.held_entry(&path))
                    .filter(|old| old.kind == PageKind::Journal)
                    .filter(|old| old.date_key.is_some() && old.date_key != entry.date_key)
                    .map(|old| (old.clone(), old.name.clone()));
                if let Some((old_kind, old_name)) = previous.names.name_by_path().get(&path) {
                    let old_key = (
                        *old_kind == PageKind::Journal,
                        tine_names::page_key(old_name),
                    );
                    if let Some(bucket) = buckets.get_mut(&old_key) {
                        bucket.retain(|candidate| candidate.path != path);
                        if bucket.is_empty() {
                            buckets.remove(&old_key);
                        }
                    }
                }
                Arc::make_mut(&mut name_by_path).remove(&path);
                if kind != ChangeKind::Removed {
                    Arc::make_mut(&mut name_by_path)
                        .insert(path.clone(), (entry.kind, entry.name.clone()));
                    let key = (
                        entry.kind == PageKind::Journal,
                        tine_names::page_key(&entry.name),
                    );
                    if !buckets.contains_key(&key) {
                        buckets.insert(key.clone(), Vec::new());
                    }
                    let bucket = buckets.get_mut(&key).unwrap();
                    bucket.push(entry.clone());
                    bucket.sort_by(|a, b| tine_names::compare_page_claimants(&journals_dir, a, b));
                }
                let list = Arc::make_mut(&mut list);
                list.remove_path(&path);
                // A short-year title can be shared across centuries.
                let day_winner = |name: &str, day: i64| {
                    (buckets.get(&(true, tine_names::page_key(name))))
                        .and_then(|bucket| bucket.iter().find(|e| e.date_key == Some(day)))
                };
                if let Some((old, old_name)) = old_day {
                    let day = old.date_key.unwrap();
                    list.remove_day(day);
                    if let Some(winner) = day_winner(&old_name, day) {
                        list.push(winner.clone());
                    }
                }
                if entry.kind == PageKind::Journal && entry.date_key.is_some() {
                    let day = entry.date_key.unwrap();
                    list.remove_day(day);
                    if let Some(winner) = day_winner(&entry.name, day) {
                        list.push(winner.clone());
                    }
                } else if kind != ChangeKind::Removed {
                    list.push(entry);
                }
            }
            (list, claimants)
        } else {
            let old = old.expect("name index from old generation");
            (Arc::clone(&old.list), Arc::clone(old.names.claimants()))
        };
        // A file arrival can displace an indexed journal; a removal can promote
        // a previously set-aside file. Patch only the affected day buckets,
        // reusing the same complete claimant index that resolve() exposes.
        let journal_keys: HashSet<_> = if config_changed || rebuild || old.is_none() {
            claimants
                .iter()
                .filter(|((journal, _), entries)| *journal && entries.len() > 1)
                .map(|(key, _)| key.clone())
                .collect()
        } else {
            // The day a file holds now and the one it held: a retitle off a
            // day promotes that day's next claimant.
            files
                .iter()
                .flat_map(|(id, _, _)| {
                    let path = graph.root.join(id.as_str());
                    [
                        name_by_path.get(&path),
                        old.and_then(|old| old.names.name_by_path().get(&path)),
                    ]
                    .into_iter()
                    .flatten()
                    .filter(|(kind, _)| *kind == PageKind::Journal)
                    .map(|(_, name)| (true, tine_names::page_key(name)))
                    .collect::<Vec<_>>()
                })
                .collect()
        };
        let journal_paths: Vec<_> = journal_keys
            .iter()
            .filter_map(|key| claimants.get(key))
            .flat_map(|entries| graph.reconcile_journal_claimants(entries))
            .collect();
        let cache_generation = graph.cache_generation();
        let mut changed_paths: Vec<String> = files
            .iter()
            .filter(|(id, _, _)| {
                let root = &graph.root;
                crate::model::graph_text_eligible(
                    root,
                    &root.join(id.as_str()),
                    &graph.current_config(),
                )
            })
            .map(|(id, _, _)| id.as_str().to_owned())
            .collect();
        changed_paths.extend(journal_paths.iter().map(|path| graph.rel_path(path)));
        changed_paths.sort();
        changed_paths.dedup();
        let mut folds_only = false;
        // Share one old/new document lookup between memo carry and the wire
        // summary. Do not retain these previous documents in the new snapshot.
        // Anything but "nothing text-eligible changed" or a computed edit list
        // stays None, which the summary publishes as `full` (ADR 0014: over-
        // invalidate, never stale).
        let mut edited_pages =
            (changed_paths.is_empty() && !config_changed && !rebuild).then(Vec::new);
        // A publication that moved a page name (create, delete, rename) and
        // nothing graph-wide: each changed path's page on both sides, for a
        // precise summary instead of `full` (D-20261102-PERF row 3).
        let mut page_changes = None;
        let evaluator = if let Some(old) = old.filter(|old| {
            old.cache_generation == cache_generation && !config_changed && !rebuild && !unnamed
        }) {
            Arc::clone(&old.graph)
        } else {
            let evaluator = ReadSnapshot::capture(
                graph,
                (*config.config).clone(),
                Arc::clone(&list),
                old.filter(|_| !config_changed && !rebuild)
                    .map(|old| old.graph.as_ref()),
                &changed_paths,
            );
            if !name_set_changed {
                if let Some(old) = old {
                    let edits = evaluator.edited_pages(&old.graph, &changed_paths);
                    let folds = edits
                        .as_deref()
                        .is_some_and(|edits| evaluator.carry_from(&old.graph, edits));
                    if !config_changed && !rebuild {
                        edited_pages = edits;
                    }
                    folds_only = folds
                        && files
                            .iter()
                            .all(|(_, kind, _)| *kind == ChangeKind::Modified);
                }
            } else if let Some(old) = old.filter(|_| !config_changed && !rebuild && !unnamed) {
                // The semantic paths add a twin the change promoted or demoted.
                let mut paths = changed_paths.clone();
                paths.extend(evaluator.semantic_changed_paths.iter().cloned());
                paths.sort();
                paths.dedup();
                // A batch over the bound publishes `full` (the summary's same
                // rule): decided first, so it reads no page (review F2).
                if paths.len() <= super::change_summary::PRECISE_PATHS {
                    let changes = evaluator.page_changes(&old.graph, &paths);
                    // A named file that is the active page on neither side (a
                    // losing twin) has no document to name its readers by:
                    // `full`. One set, so the check is linear in the batch.
                    let active: HashSet<&std::path::Path> = changes
                        .iter()
                        .flat_map(|(before, after)| [before, after].into_iter().flatten())
                        .map(|(entry, _)| entry.path.as_path())
                        .collect();
                    page_changes = named_paths
                        .iter()
                        .all(|path| {
                            #[cfg(feature = "test-faults")]
                            tine_base::cost_counters::lifecycle_probe();
                            active.contains(path.as_path())
                        })
                        .then_some(changes);
                }
            }
            Arc::new(evaluator)
        };
        changed_paths.extend(evaluator.semantic_changed_paths.iter().cloned());
        changed_paths.sort();
        changed_paths.dedup();
        let names = tine_names::NameClaims::new(
            graph.root.clone(),
            Arc::clone(&config.config),
            Arc::clone(&journal_format),
            claimants,
            name_by_path,
            evaluator.real_page_owners(),
            evaluator.alias_relation().claims().clone(),
            graph.reported_unreadable_pages(),
        );
        let mut snapshot = Self {
            graph: evaluator,
            rev,
            cache_generation,
            config,
            journal_format,
            list,
            names,
            names_sequence: old.map_or(0, |old| old.names_sequence),
            from_checkpoint: false,
            answers: Default::default(),
            folds_only,
            unparsed: std::sync::OnceLock::new(),
        };
        // A config change or rescan renames the whole table: rebuilt on demand.
        snapshot.carry_unparsed(
            graph,
            old.filter(|_| !config_changed && !rebuild),
            &changed_paths,
        );
        #[cfg(any(test, feature = "test-faults"))]
        if old.is_some()
            && !rebuild
            && files.len() > 1
            && TEST_PATCH_PANIC_ROOTS.lock().unwrap().contains(&graph.root)
        {
            panic!("test: patch capture failed with no individual suspect");
        }
        let (inventory, delta, counts, moved) =
            snapshot.answer_changes(old, &changed_paths, name_set_changed);
        let summary = snapshot.change_summary(
            old,
            &changed_paths,
            name_set_changed,
            inventory,
            edited_pages.as_deref(),
            page_changes.as_deref(),
            &targets.unlinked,
            &targets.queries,
        );
        let metrics = snapshot.metric_changes(old, &changed_paths, &moved);
        let claims = snapshot.name_changes(
            graph,
            old,
            &named_paths,
            &changed_paths,
            config_changed || rebuild,
        );
        snapshot.answers = (inventory, counts, summary, delta, metrics, claims);
        snapshot
    }
}

impl Store {
    /// Another chance for pages a panic retired (`derived_contained.rs`): a
    /// focus or a rescan comes here, the watcher's own ticks do not. Nothing
    /// to do when no retired page has a retry left.
    pub(super) fn retry_contained_rows(&self) {
        if !self.graph.contained_retry_due() {
            return;
        }
        let _writer = self.writer.lock().unwrap();
        let (mut files, mut pages) = (Vec::new(), Vec::new());
        for (path, entry, rev) in self.graph.retry_contained_rows() {
            let id = FileId::from(self.graph.rel_path(&path));
            if let Some(entry) = entry {
                pages.push((id.clone(), entry.kind, entry.name));
            }
            files.push((id, ChangeKind::Modified, Some(rev)));
        }
        if !files.is_empty() {
            self.changes.publish(Origin::External, files, false, pages);
        }
    }
}

impl ChangeFeed {
    /// Publish transaction or host changes with the entries already read from
    /// their bytes and the submitting session, when there is one.
    pub(super) fn publish_observed(
        &self,
        origin: Origin,
        files: Vec<(FileId, ChangeKind, Option<FileRev>)>,
        config_changed: bool,
        pages: Vec<(FileId, PageKind, String)>,
        published: &HashMap<FileId, PageEntry>,
        writer_session: Option<u64>,
    ) -> GraphRev {
        self.publish_inner(
            origin,
            files,
            config_changed,
            pages,
            || {},
            None,
            false,
            published,
            writer_session,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn publish_inner(
        &self,
        origin: Origin,
        files: Vec<(FileId, ChangeKind, Option<FileRev>)>,
        config_changed: bool,
        _pages: Vec<(FileId, PageKind, String)>,
        before_notify: impl FnOnce(),
        watch: Option<WatchBatch>,
        rebuild: bool,
        published: &HashMap<FileId, PageEntry>,
        writer_session: Option<u64>,
    ) -> GraphRev {
        let old = self.snapshot.read().unwrap().clone();
        // Only the settings the page build and indexes read
        // (`Config::build_key`) rebuild names and indexes; the others
        // install with the config state and publish no index change (the
        // config contract). Compared with the previous publication's config,
        // so a reload since then that moved the key is never missed.
        let config_changed = config_changed
            && old.as_ref().is_none_or(|old| {
                old.config.config.build_key() != self.config.read().unwrap().config.build_key()
            });
        // Every file the capture may name, whatever its raw kind: the capture
        // adds a file no publication named yet (a retired or touched row, a
        // Modified file with no previous name), and a file in any directory
        // may be a day (CM SPEC §2.1), so the day index patches what the page
        // list and claimants patch (`patch_journal_ids` keeps the days).
        let journals_dir = self.graph.current_config().journals_dir.clone();
        let journal_files = |pending: &PendingFiles| -> Vec<PathBuf> {
            (pending.files().iter())
                .map(|(id, _, _)| self.graph.root.join(id.as_str()))
                .collect()
        };
        let rev = GraphRev(self.rev().0 + 1);
        let targets = self.registered_targets();
        let capture = |pending: &PendingFiles, config_changed: bool| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                Snapshot::capture(
                    &self.graph,
                    &self.config,
                    old.as_deref(),
                    pending,
                    config_changed,
                    rebuild,
                    rev,
                    published,
                    &targets,
                )
            }))
            .ok()
        };
        let mut pending = PendingFiles::of(&files, &self.graph);
        let captured = capture(&pending, config_changed).or_else(|| {
            // Parses are isolated per page before this, so this is a Rust
            // index stage. Patch each page alone to learn which one it is. A
            // file that is no page would build every index, so it is no suspect.
            let mut suspects = Vec::new();
            if old.is_some() && !rebuild {
                suspects = (pending.files().iter())
                    .map(|file| (file, self.graph.root.join(file.0.as_str())))
                    .filter(|(_, path)| {
                        crate::model::graph_text_eligible(
                            &self.graph.root,
                            path,
                            &self.graph.current_config(),
                        )
                    })
                    .filter(|(file, _)| capture(&pending.only(file), false).is_none())
                    .map(|(_, path)| path)
                    .collect();
            }
            // A capture that builds every index names no page: find its rows.
            let probed = suspects.is_empty() && (old.is_none() || rebuild || config_changed);
            if probed {
                suspects = self.graph.rows_that_panic_an_index_build();
            }
            if suspects.is_empty() {
                return None;
            }
            for path in &suspects {
                self.graph.retire_index_stage_failure(path);
            }
            pending.take_rows(&self.graph);
            let without = capture(&pending, config_changed);
            // Rows that panic built alone but do not explain this build's panic
            // are not shown to be bad: the graph fails with no page blamed.
            if without.is_none() && probed {
                suspects.iter().for_each(|path| self.graph.unblame(path));
            }
            without
        });
        let Some(mut snapshot) = captured else {
            // Any created or removed file may be a day (CM SPEC §2.1).
            let journal_set_changed = (files.iter())
                .any(|(_, kind, _)| matches!(kind, ChangeKind::Created | ChangeKind::Removed));
            if old.is_none() || config_changed || rebuild || journal_set_changed {
                *self.journal_ids.lock().unwrap() = journal_ids_from_entries(
                    &journals_dir,
                    self.graph.list_pages_shared().as_ref(),
                );
            }
            // Under the writer, so a panic that reached it would poison every
            // later save: the graph fails instead, `refresh()` retries, and
            // the retry patches these files.
            self.graph.touch_rows(
                (pending.files().iter()).map(|(id, _, _)| self.graph.root.join(id.as_str())),
            );
            self.load.fail_publication(&self.graph);
            return self.rev();
        };
        // The day index and the name memos follow the names this capture
        // patched: no listing walk (GH #623 R2).
        match old.as_deref() {
            Some(old) if !config_changed && !rebuild => {
                self.patch_journal_ids(old, &snapshot, &journal_files(&pending))
            }
            _ => {
                *self.journal_ids.lock().unwrap() =
                    journal_ids_from_entries(&journals_dir, snapshot.list.iter())
            }
        }
        self.graph.adopt_name_index(
            old.as_ref().map(|old| old.cache_generation),
            snapshot.cache_generation,
            (&snapshot.list, snapshot.names.claimants()),
        );
        // A fold leaves the launch checkpoint's derived state true; its file
        // stamp is stale, so the next launch diff rereads that one file
        // (ADR 0070) instead of the whole checkpoint being rewritten for it.
        if (old.is_none() || config_changed || rebuild || !files.is_empty()) && !snapshot.folds_only
        {
            self.checkpoint.get().inspect(|signal| signal.published());
        }
        #[cfg(test)]
        self.publish_hooks.before_publish();
        let pages = snapshot.page_changes(old.as_deref(), origin, &files);
        let mut state = self.state.lock().unwrap();
        state.rev += 1;
        let rev = GraphRev(state.rev);
        debug_assert_eq!(snapshot.rev, rev);
        // Holding the snapshot write lock orders a later registration's first
        // read after this install; one made during the capture fires here.
        let mut current = self.snapshot.write().unwrap();
        self.fire_registered_since(&targets, &mut snapshot);
        let snapshot = Arc::new(snapshot);
        let answers = snapshot.answers.clone();
        *current = Some(snapshot);
        drop(current);
        before_notify();
        if !state.closed {
            state.queue.push_back(Change {
                graph_rev: rev,
                origin,
                writer_session,
                files,
                pages,
                answers,
                watch,
            });
            self.ready.notify_all();
        }
        rev
    }

    /// Patch the day index for the files a capture took: the day each one
    /// held before and holds now, as each generation's entry records it (a
    /// `title::` can move a file between days, CM SPEC §2.1; never re-derived
    /// from the path or name) takes the journal `snapshot` lists for it (one per day,
    /// the claimant order's first), or none. A file whose name did not
    /// change rewrites its day to the same id.
    fn patch_journal_ids(&self, old: &Snapshot, snapshot: &Snapshot, paths: &[PathBuf]) {
        if paths.is_empty() {
            return;
        }
        let mut ids = self.journal_ids.lock().unwrap();
        for path in paths {
            let days = [snapshot.held_entry(path), old.held_entry(path)]
                .into_iter()
                .flatten()
                .filter(|entry| entry.kind == PageKind::Journal)
                .filter_map(|entry| entry.date_key);
            for day in days {
                match snapshot
                    .list
                    .get_day(day)
                    .and_then(|entry| entry.rel_path.clone())
                {
                    Some(id) => ids.insert(Day(day), id),
                    None => ids.remove(&Day(day)),
                };
            }
        }
    }
}

/// What final publication already observed of the files it published, so
/// the own-write stamp and the name index need not reopen them (GH #623).
#[derive(Default)]
pub(crate) struct PublishedObservations {
    pub(crate) writer_session: Option<u64>,
    /// Per file: metadata stamped before the publication read, with the
    /// revision of the bytes that read returned.
    pub(crate) stamps: HashMap<FileId, crate::watch::Stamp>,
    /// Per page file: the cacheable entry named from those same bytes.
    pub(crate) entries: HashMap<FileId, PageEntry>,
}

impl Store {
    /// Publish what ownership transitions settled that no publication has
    /// captured yet (REVIEW-3a4 #2): the current snapshot stops showing a
    /// pre-transition row, also when the owner's first publication fails.
    /// The caller holds the writer, under which the transitions ran.
    pub(crate) fn publish_retired(&self) {
        // After a failed load nothing publishes until a successful refresh;
        // that refresh's first view takes the rows.
        if matches!(*self.load.status.lock().unwrap(), LoadStatus::Failed(_)) {
            return;
        }
        if self.graph.has_retired() && self.defers_publication(false) {
            self.defer_retired();
        } else if self.graph.has_retired() {
            self.changes
                .publish(Origin::External, Vec::new(), false, Vec::new());
        }
    }

    /// Whether the published snapshot names a page at `path`.
    pub(crate) fn snapshot_knows(&self, path: &Path) -> bool {
        let snapshot = self.changes.snapshot.read().unwrap();
        (snapshot.as_ref()).is_some_and(|snapshot| snapshot.names.name_by_path().contains_key(path))
    }

    pub(crate) fn publish_own(
        &self,
        files: Vec<(FileId, ChangeKind, Option<FileRev>)>,
        observations: PublishedObservations,
    ) -> (GraphRev, Option<Change>) {
        self.publish_transaction_change(Origin::Own, files, Vec::new(), observations)
    }

    pub(crate) fn publish_transaction_change(
        &self,
        origin: Origin,
        files: Vec<(FileId, ChangeKind, Option<FileRev>)>,
        pages: Vec<(FileId, PageKind, String)>,
        observations: PublishedObservations,
    ) -> (GraphRev, Option<Change>) {
        let observed: Vec<_> = files
            .iter()
            .map(|(id, _, rev)| (id.clone(), rev.clone()))
            .collect();
        let raced = self
            .watch
            .note_own_observed(&observed, &observations.stamps);
        let config_changed = observed
            .iter()
            .any(|(id, _)| id.as_str() == "logseq/config.edn");
        // Any created or removed file may be a day (CM SPEC §2.1), as in
        // `capture`'s failed-publication path.
        let journal_set_changed = config_changed
            || files
                .iter()
                .any(|(_, kind, _)| matches!(kind, ChangeKind::Created | ChangeKind::Removed));
        if matches!(*self.load.status.lock().unwrap(), LoadStatus::Failed(_)) {
            if journal_set_changed {
                self.refresh_journal_ids();
            }
            self.watch.reconcile_raced(&raced);
            return (self.changes.rev(), None);
        }
        // Before the first complete view, the publication waits for it
        // (`first_view.rs`): the current revision, no change yet.
        if self.defers_publication(config_changed) {
            self.changes.defer_publication(
                origin,
                files,
                pages,
                (raced, journal_set_changed),
                observations.writer_session,
            );
            return (self.changes.rev(), None);
        }
        // A publication that does not wait while changes still do (a config
        // write during loading publishes the first view early): the waiting
        // changes go first, so own changes keep save order (review R1).
        if self.changes.has_deferred_changes() {
            self.changes
                .publish_deferred_early(&self.watch.core_for_load());
        }
        let previous = (origin == Origin::External)
            .then(|| self.changes.snapshot.read().unwrap().clone())
            .flatten();
        let rev = self.changes.publish_observed(
            origin,
            files.clone(),
            config_changed,
            pages.clone(),
            &observations.entries,
            observations.writer_session,
        );
        // No snapshot: a publication during the load whose capture panicked.
        // The write landed; only its answers are unknown.
        let (answers, pages) = (self.changes.snapshot.read().unwrap().as_ref())
            .map(|snapshot| {
                (
                    snapshot.answers.clone(),
                    snapshot.page_changes(previous.as_deref(), origin, &files),
                )
            })
            .unwrap_or_default();
        let change = Change {
            graph_rev: rev,
            origin,
            writer_session: observations.writer_session,
            files,
            pages,
            answers,
            watch: None,
        };
        self.watch.reconcile_raced(&raced);
        (rev, Some(change))
    }
}

//! Publications before the first complete view (BqbeQ, D-20261019-B6), and
//! the journal-day index they keep current.
use super::*;
use std::collections::HashSet;
use tine_names::DayIndex;

/// A publication held back until the first complete view.
struct DeferredChange {
    origin: Origin,
    writer_session: Option<u64>,
    files: Vec<(FileId, ChangeKind, Option<FileRev>)>,
    /// Paths an external writer raced the own write on: reconciled after
    /// this change publishes, as an undeferred publication does at once.
    raced: HashSet<PathBuf>,
}

#[derive(Default)]
pub(super) struct Deferred {
    changes: Vec<DeferredChange>,
    /// A publication was deferred since open, also one with no change of
    /// its own (rows an ownership transition retired).
    any: bool,
    /// Files of deferred changes already published early (a view appeared
    /// before Ready): the launch pass still must not announce them.
    published_early: HashSet<String>,
}

impl Deferred {
    fn last_rev(&self, file: &FileId) -> Option<Option<FileRev>> {
        (self.changes.iter().rev())
            .flat_map(|change| change.files.iter().rev())
            .find(|(id, _, _)| id == file)
            .map(|(_, _, rev)| rev.clone())
    }
}

impl Store {
    /// Whether a publication now waits for the first complete view: the
    /// initial load is still running and no view exists yet. A config
    /// change never waits (the load re-reads with the new config). The
    /// caller holds the writer, which orders this with the Ready
    /// publication.
    pub(super) fn defers_publication(&self, config_changed: bool) -> bool {
        !config_changed && self.first_view_pending()
    }

    /// The initial load is running and no view exists yet: no launch
    /// checkpoint is served, so `whole_graph` would wait for the parse.
    /// `page_named` answers an unclaimed journal day from the files only
    /// then; with a served checkpoint the view answers.
    pub(crate) fn first_view_pending(&self) -> bool {
        self.changes.first_view_pending(&self.load)
    }

    /// Note that rows an ownership transition retired wait for the first
    /// view's capture, which takes them (`Graph::take_retired`).
    pub(super) fn defer_retired(&self) {
        self.changes.deferred.lock().unwrap().any = true;
    }

    /// The revision the last deferred change names for `file` (`Some(None)`
    /// for a removal); `None` when no deferred change names it.
    pub(crate) fn deferred_rev(&self, file: &FileId) -> Option<Option<FileRev>> {
        self.changes.deferred.lock().unwrap().last_rev(file)
    }

    pub(crate) fn refresh_journal_ids(&self) {
        let found = DayIndex::from_entries(
            &self.graph.current_config().journals_dir,
            self.graph.list_pages_shared().as_ref(),
        );
        *self.journal_ids.lock().unwrap() = found;
    }
}

impl ChangeFeed {
    /// [`Store::first_view_pending`], for the watcher, which holds the
    /// feed and the load state but not the store.
    pub(crate) fn first_view_pending(&self, load: &LoadState) -> bool {
        matches!(*load.status.lock().unwrap(), LoadStatus::Loading)
            && self.snapshot.read().unwrap().is_none()
    }

    /// A deferred presence change can affect the listing by path or by
    /// ownership. A first owner observation (no deferred kind) can also
    /// withdraw a previous winner, even without a cached revision.
    /// While the opening listing is in place, an ordinary path outside
    /// its journals directory takes one membership check.
    pub(super) fn listing_may_change(
        &self,
        id: &FileId,
        kind: Option<ChangeKind>,
        held_day: bool,
    ) -> bool {
        if held_day || kind.is_some_and(|k| !k.presence_changed()) {
            return held_day;
        }
        let graph = &self.graph;
        crate::model::journal_listing_covers(
            (&graph.current_journal_format(), &graph.current_config()),
            &graph.root,
            &graph.root.join(id.as_str()),
        ) || (kind != Some(ChangeKind::Created) && {
            let guard = self.journal_ids.lock().unwrap();
            #[cfg(test)]
            {
                guard.includes_path_counting(id, &mut || {
                    DAY_PROBES.set(DAY_PROBES.get() + 1);
                })
            }
            #[cfg(not(test))]
            {
                guard.includes_path(id)
            }
        })
    }

    /// The day index from the journal listing: a walk of the graph's
    /// folders that opens no page outside the journals folder unless its
    /// file name is a date.
    pub(super) fn refresh_journal_names(&self) {
        *self.journal_ids.lock().unwrap() = DayIndex::from_listing(
            &self.graph.current_config().journals_dir,
            &self.graph.scan_journal_names(),
        );
    }

    /// Defer a publication (see the module doc): a transaction's, or a
    /// watcher observation's. A file the journal listing may name
    /// differently ([`Self::listing_may_change`]) rescans the day index, so
    /// the day index names it before the first view. The caller holds the
    /// writer.
    pub(crate) fn defer_publication(
        &self,
        origin: Origin,
        mut files: Vec<(FileId, ChangeKind, Option<FileRev>)>,
        raced: HashSet<PathBuf>,
        observations: Option<&PublishedObservations>,
    ) {
        let writer_session = observations.and_then(|obs| obs.writer_session);
        let held = observations.is_some_and(|obs| obs.held_presence);
        if files
            .iter()
            .any(|(id, kind, _)| self.listing_may_change(id, Some(*kind), held))
        {
            self.refresh_journal_names();
        }
        let mut deferred = self.deferred.lock().unwrap();
        deferred.any = true;
        // An echo of the deferred change before it (a released hold rereads
        // its file, the owner observes its own save) is no outside write.
        if origin == Origin::External && !files.is_empty() {
            files.retain(|(id, _, rev)| deferred.last_rev(id).as_ref() != Some(rev));
            if files.is_empty() {
                let echoed = deferred.changes.last_mut();
                debug_assert!(echoed.is_some(), "an echo with no deferred change");
                if let Some(echoed) = echoed {
                    echoed.raced.extend(raced);
                }
                return;
            }
        }
        deferred.changes.push(DeferredChange {
            origin,
            writer_session,
            files,
            raced,
        });
    }

    /// Whether a publication was deferred since open: a launch checkpoint,
    /// which lacks its write, must not be served (the watcher's baseline
    /// already holds the write's own stamp, so no diff would correct it).
    pub(super) fn deferred_any(&self) -> bool {
        self.deferred.lock().unwrap().any
    }

    /// Whether deferred changes wait to be published.
    pub(super) fn has_deferred_changes(&self) -> bool {
        !self.deferred.lock().unwrap().changes.is_empty()
    }

    /// The launch pass's files written since open, less those a deferred
    /// publication names: its own change, after the first view, announces
    /// them (an own save is not announced as an outside write).
    pub(super) fn not_deferred(&self, mut written: Vec<(PathBuf, bool)>) -> Vec<(PathBuf, bool)> {
        let deferred = self.deferred.lock().unwrap();
        let named: HashSet<&str> = (deferred.changes.iter())
            .flat_map(|change| change.files.iter().map(|(id, _, _)| id.as_str()))
            .chain(deferred.published_early.iter().map(String::as_str))
            .collect();
        written.retain(|(path, _)| !named.contains(self.graph.rel_path(path).as_str()));
        written
    }

    /// End deferral; the caller still holds the writer. When the first view
    /// was just published, publish each deferred change in order; when the
    /// load stopped, drop them: the recovery's first view covers their writes,
    /// as for any publication after a failed load, and what raced them stays
    /// noted for its diff.
    pub(super) fn end_deferral(&self, watch: &crate::watch::Core, published: bool) {
        let deferred = std::mem::take(&mut *self.deferred.lock().unwrap());
        if published {
            self.publish_deferred(deferred.changes, watch);
        } else {
            for change in deferred.changes {
                watch.reconcile_raced(&change.raced);
            }
        }
    }

    /// Publish the waiting changes now, before Ready, because a view already
    /// exists (review R1). Deferral stays on record until the load ends: the
    /// launch checkpoint stays declined and the launch pass still does not
    /// announce these files as outside writes. The caller holds the writer.
    pub(super) fn publish_deferred_early(&self, watch: &crate::watch::Core) {
        let changes = {
            let mut deferred = self.deferred.lock().unwrap();
            let changes = std::mem::take(&mut deferred.changes);
            let ids: Vec<String> = (changes.iter())
                .flat_map(|change| change.files.iter().map(|(id, _, _)| id.as_str().to_owned()))
                .collect();
            deferred.published_early.extend(ids);
            changes
        };
        self.publish_deferred(changes, watch);
    }

    fn publish_deferred(&self, changes: Vec<DeferredChange>, watch: &crate::watch::Core) {
        for change in changes {
            self.publish_observed(
                change.origin,
                change.files,
                false,
                &HashMap::new(),
                change.writer_session,
            );
            watch.reconcile_raced(&change.raced);
        }
    }
}

#[cfg(test)]
thread_local! {
    // One probe per set lookup or per day inspected in a scan.
    static DAY_PROBES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Run a publication that builds the graph-wide indexes from the whole page
/// cache (`publish`: the initial load's first publication, which sets
/// Ready; a failed load's recovery in `refresh()`; a Settings rescan) as a
/// containment backstop.
pub(crate) fn contain_index_publication(
    graph: &Graph,
    load: &LoadState,
    publish: impl FnOnce(),
) -> bool {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(publish)).is_err() {
        load.fail_publication(graph);
        return false;
    }
    !matches!(*load.status.lock().unwrap(), LoadStatus::Failed(_))
}

impl LoadStatus {
    /// Complete the first ready snapshot under the caller's status lock.
    /// O(1), memory only; timings precede visibility of Ready to readers.
    pub(crate) fn record_ready(&mut self, graph: &Graph, publish_began: Instant) {
        graph.diag.ready(publish_began);
        *self = Self::Ready;
    }
}

impl LoadState {
    /// A publication could not capture: `Failed`, unless already closed.
    pub(crate) fn fail_publication(&self, graph: &Graph) {
        graph.diag.load_stopped();
        let mut status = self.status.lock().unwrap();
        if !matches!(*status, LoadStatus::Closed) {
            *status =
                LoadStatus::Failed("graph publication stopped: an index build panicked".into());
        }
        drop(status);
        self.ready.notify_all();
    }
}

#[cfg(test)]
mod day_tests {
    use super::*;
    use tine_names::Day;

    fn entry(day: i64, path: &str) -> PageEntry {
        PageEntry {
            kind: PageKind::Journal,
            name: day.to_string(),
            date_key: Some(day),
            rel_path: Some(PageId::from(path)),
            path: PathBuf::from(path),
        }
    }

    #[test]
    fn day_listing_before_ready_checks_one_path_in_a_populated_listing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".tine-test-pause-load"), b"").unwrap();
        let store = Store::open(dir.path(), Default::default()).unwrap().0;
        store.watch.stop_background_for_test();
        assert!(store.first_view_pending());
        let base = JournalDate::from_file_stem("1990-01-01").unwrap();
        let mut entries: Vec<_> = (0..10_000)
            .map(|offset| {
                let ord = base.add_days(offset).ordinal_key();
                entry(ord, &format!("journals/{ord}.md"))
            })
            .collect();
        entries.push(entry(20261214, "pages/Held.md"));
        let ids = DayIndex::from_listing("journals", &entries);
        assert_eq!(ids.len(), 10_001);
        assert!(ids.includes_path(&FileId::from("pages/Held.md".to_owned())));
        *store.journal_ids.lock().unwrap() = ids;
        for (path, expected) in [("pages/Unrelated.md", false), ("pages/Held.md", true)] {
            let id = FileId::from(path.to_owned());
            for kind in [None, Some(ChangeKind::Removed)] {
                DAY_PROBES.set(0);
                assert_eq!(store.changes.listing_may_change(&id, kind, false), expected);
                assert_eq!(DAY_PROBES.get(), 1);
            }
        }
        store.close();
    }

    #[test]
    fn day_winner_and_withdrawal_follow_the_same_listing() {
        let day_ord = 20260101;
        let day = Day::from_ordinal(day_ord).unwrap();
        let other = entry(day_ord, "pages/A.md");
        let first = entry(day_ord, "custom/日.md");
        let last = entry(day_ord, "custom/月.md");
        let mut entries = [other.clone(), last, first];
        for _ in 0..2 {
            let mut ids = DayIndex::from_listing("custom", &entries);
            assert_eq!(ids.winner(day).unwrap().as_str(), "custom/日.md");
            let ordinary = FileId::from("pages/A.md".to_owned());
            assert!(!ids.includes_path(&ordinary));
            let prior = FileId::from("custom/日.md".to_owned());
            assert!(ids.includes_path(&prior));
            ids.set_day(day, Some(other.clone()));
            assert!(!ids.includes_path(&prior));
            assert!(ids.includes_path(&ordinary));
            entries.reverse();
        }
    }
}

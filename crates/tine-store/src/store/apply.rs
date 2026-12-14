//! Install final file observations, advance the index generation and publish
//! the own change before the outside change. A landing starts from a write
//! section ([`Writing::landing`]).
use super::*;
use crate::model::{content_rev, ModelMark};
use crate::watch::Stamp;
use tine_text::doc::Document;

type Landed = (FileId, ChangeKind, Option<FileRev>);

/// One write section's files on their way into the index.
#[must_use = "a landing that is not published leaves rows ahead of the snapshot"]
pub(crate) struct Landing<'s> {
    store: &'s Store,
    mark: ModelMark,
    own: Vec<Landed>,
    outside: Vec<Landed>,
    observations: PublishedObservations,
    outside_observed: bool,
    move_paths: Option<&'s [&'s FileId]>,
}

impl<'s> Landing<'s> {
    /// [`Writing::landing`]: only a write section starts one. O(1).
    pub(super) fn start(store: &'s Store) -> Self {
        Landing {
            store,
            mark: store.graph.model_mark(),
            own: Vec::new(),
            outside: Vec::new(),
            observations: PublishedObservations::default(),
            outside_observed: false,
            move_paths: None,
        }
    }
}

impl Writing<'_> {
    /// A holder's publication of its page: its bytes (none: no file), the
    /// Document they were serialized from when it has one, and whether they
    /// are its own save. The index says whether that is a change. Returns
    /// the revision indexed; `Err` when the store has closed. At most one page
    /// parse and one publication.
    pub(crate) fn land_held(
        &self,
        key: &str,
        id: FileId,
        bytes: Option<Arc<[u8]>>,
        own: Option<Option<&Document>>,
        stamp: Option<Stamp>,
        writer_session: Option<u64>,
    ) -> Result<Option<FileRev>, ()> {
        let store = self.store;
        if store.is_closed() {
            return Err(());
        }
        let graph = &store.graph;
        let path = graph.root.join(id.as_str());
        let now = bytes.as_deref();
        let rev = now.map(FileRev::from_bytes);
        let cached = graph.cached_rev(&path);
        let text = now.and_then(|bytes| std::str::from_utf8(bytes).ok());
        let pending = store.first_view_pending();
        let deferred = pending.then(|| store.deferred_rev(&id)).flatten();
        // A new hold retired the page's rows (R1): the published snapshot still
        // knows it. So does a deferred save, and an own removal found it on disk.
        let known = cached.is_some()
            || store.snapshot_knows(&path)
            || deferred.as_ref().is_some_and(Option::is_some)
            || (pending && now.is_none() && own.is_some());
        let kind = match (known, now) {
            _ if cached.is_some() && text.map(content_rev) == cached => None,
            (false, None) => None,
            (false, Some(_)) => Some(ChangeKind::Created),
            (true, None) => Some(ChangeKind::Removed),
            (true, Some(_)) => Some(ChangeKind::Modified),
        };
        let document = own.flatten();
        // The owner's bytes and the derived row move in one critical section (G).
        let owned = graph.publish_owned(key, bytes.clone(), document);
        let stamps = stamp.map(|stamp| (id.clone(), stamp)).into_iter().collect();
        let Some(kind) = kind else {
            graph.transaction_clear_page_marker(&path);
            let raced = store.watch.note_own_observed(&[(id, rev.clone())], &stamps);
            store.watch.reconcile_raced(&raced);
            return Ok(rev);
        };
        // The holder takes its mark after installing the owner's row.
        let mut landing = self.landing();
        let owner_day = matches!(&owned, Ok(Some(entry)) if entry.kind == PageKind::Journal);
        let entry = match owned {
            Ok(entry) => entry,
            Err(()) => graph.transaction_publish_page_inner(
                &path,
                now,
                document,
                kind != ChangeKind::Modified,
            ),
        };
        // Before the first view the launch pass announces what changed since
        // open. An owner's first reading defers and declines a checkpoint.
        if pending && own.is_none() && now.is_some() && deferred.is_none() {
            graph.publication_moved(landing.mark, || vec![path]);
            store.defer_retired();
            if store.changes.listing_may_change(&id, kind, Some(owner_day)) {
                store.refresh_journal_names();
            }
            let raced = store.watch.note_own_observed(&[(id, rev.clone())], &stamps);
            store.watch.reconcile_raced(&raced);
            return Ok(rev);
        }
        landing.observations.stamps = stamps;
        landing.observations.writer_session = writer_session;
        let landed = (id.clone(), kind, rev.clone());
        if own.is_some() {
            if let Some(entry) = entry {
                landing.observations.entries.insert(id, entry);
            }
            landing.own.push(landed);
        } else {
            landing.outside.push(landed);
            landing.outside_observed = true;
        }
        landing.publish(false);
        Ok(rev)
    }
}

impl<'s> Landing<'s> {
    /// The rename endpoints for the generation's cold-build ledger. O(1).
    pub(crate) fn moved_paths(&mut self, paths: &'s [&'s FileId]) {
        self.move_paths = Some(paths);
    }

    /// The stamp taken before the read of `id`'s final bytes. O(1).
    pub(crate) fn stamped(&mut self, id: &FileId, stamp: Stamp) {
        self.observations.stamps.insert(id.clone(), stamp);
    }

    /// A writer's final reading of one file it planned: the bytes before its
    /// writes and the bytes there now (equal: unchanged), and whose the final
    /// bytes are. At most one page parse.
    pub(crate) fn observed(
        &mut self,
        id: &FileId,
        path: &Path,
        page: bool,
        before: Option<&[u8]>,
        now: Option<&[u8]>,
        origin: Origin,
    ) {
        let graph = &self.store.graph;
        self.store.watch.settle_asset(path);
        if before == now {
            if page {
                graph.transaction_clear_page_marker(path);
            }
            return;
        }
        let kind = match (before, now) {
            (None, Some(_)) => ChangeKind::Created,
            (Some(_), None) => ChangeKind::Removed,
            _ => ChangeKind::Modified,
        };
        let landed = (id.clone(), kind, now.map(FileRev::from_bytes));
        match origin {
            Origin::Own => self.own.push(landed),
            Origin::External => self.outside.push(landed),
        }
        if !page {
            return;
        }
        // A held page's row comes from its owner's bytes (G).
        let owned = graph
            .held_key(path)
            .and_then(|key| graph.publish_owned(&key, now.map(Arc::from), None).ok());
        let entry = match owned {
            Some(entry) => entry,
            None => {
                graph.transaction_publish_page_inner(path, now, None, kind != ChangeKind::Modified)
            }
        };
        if let Some(entry) = entry {
            self.observations.entries.insert(id.clone(), entry);
        }
    }

    /// Publish: the generation moves once if no row moved it, then the own
    /// files' change, then the outside files'. One snapshot each.
    /// `always_own`: publish the own change also when it names no file.
    pub(crate) fn publish(self, always_own: bool) -> (GraphRev, Option<Change>) {
        let Self {
            store,
            mark,
            own,
            outside,
            observations,
            outside_observed,
            move_paths,
        } = self;
        if !own.is_empty() || !outside.is_empty() {
            let root = &store.graph.root;
            store.graph.publication_moved(mark, || match move_paths {
                Some(paths) => paths.iter().map(|id| root.join(id.as_str())).collect(),
                None => own
                    .iter()
                    .chain(&outside)
                    .map(|(id, _, _)| root.join(id.as_str()))
                    .collect(),
            });
        }
        let mut rev = store.changes.rev();
        let mut change = None;
        // A holder's outside observation carries its stamp and session.
        // A writer's surviving outside files have their own publication.
        let (own_observations, outside_observations) = if outside_observed {
            (PublishedObservations::default(), observations)
        } else {
            (observations, PublishedObservations::default())
        };
        if always_own || !own.is_empty() {
            (rev, change) = store.publish_own(own, own_observations);
        }
        if !outside.is_empty() {
            rev = store
                .publish_transaction_change(Origin::External, outside, outside_observations)
                .0;
        }
        (rev, change)
    }
}

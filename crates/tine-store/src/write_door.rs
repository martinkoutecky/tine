//! The write engine's door into the store (D-20261211-CU2, D-20261219-HMU).
//!
//! The engine (`transaction/`) says what it means; the store
//! sees files, the index and the watcher. Everything the engine asks of the
//! store is one of three things, and nothing else of the store is named by it
//! (`tests/write_door_guard.rs`):
//! - a question about this store's state: a method of [`Door`], or of the
//!   write section ([`Writing`]) where the answer changes the index
//!   (D-20261210-CN4 option A);
//! - a stateless rule the store owns until its lower crate takes it (the typed
//!   file writers, the trash layout, the page-input checks), re-exported here
//!   as it is, and public at no other path;
//! - a type one of those verbs gives or takes.
//!
//! The store's public methods (`config`, `as_page`, `file_id`, `read`) the
//! engine calls on the `&Store` it was given, as any crate does. No door item
//! hands out the root, a lock guard, a counter or a field of the store.
//!
//! No verb costs more than the call it replaces: each forwards to the
//! function the engine called before, with no added I/O, lock or allocation.

use std::io::{self, Read};
use std::path::{Path, PathBuf};

use tine_base::clock::Instant;
use tine_index::model::PageDto;
use tine_names::{FileId, PageEntry, PageId, PageKind};
use tine_text::doc::Document;

use crate::host_seam::HostView;
use crate::{GraphRev, Store};

// The write section and what it starts.
pub use crate::store::apply::Landing;
pub use crate::store::page_read::DayPath;
pub use crate::store::writing::{PageLocks, Writing};
// What a guarded write answers when it does not write, and the one page serializer.
pub use crate::page_save::{
    config_write_failure, content_refusal, page_save_target, Guarantee, Refusal, Why,
};
// Stateless rules, as they are (homes: tine-files E1, tine-text and tine-names E2).
pub use crate::launch_diag::SaveTiming;
pub use crate::model::unchanged_save::unchanged_save;
pub use crate::model::write_rules::{
    atomic_copy_file_new, atomic_copy_new, atomic_write, atomic_write_new, is_trash_rel,
    move_file_noreplace, read_parse_bytes_observed, remove_graph_dir, remove_graph_file,
    replace_if, trash_file, trash_stamp, validate_parse_bytes_for_path, Withdrawal, TRASH_REL,
};
pub use crate::model::write_target::WriteTarget;
#[cfg(any(test, feature = "test-faults"))]
pub use crate::store::faults::{inject_external_delete, FaultPoint};

#[cfg(any(test, feature = "test-faults"))]
impl FaultPoint {
    /// Trigger a deterministic writer bug.
    pub const RENAME_WRITER_BUG: &str = crate::model::TEST_RENAME_WRITER_BUG_SENTINEL;
    /// Trigger a deterministic title read panic.
    pub const TITLE_READ_PANIC: &str = crate::model::TEST_TITLE_READ_PANIC_SENTINEL;
}

/// The write engine's handle on one store. It holds no lock: what changes the
/// index is asked of the write section it hands out.
#[derive(Clone, Copy)]
pub struct Door<'a>(&'a Store);

impl Store {
    /// The write engine's door into this store.
    pub fn write_door(&self) -> Door<'_> {
        Door(self)
    }
}

impl<'a> Writing<'a> {
    /// The store this is the write section of: the one its holder borrowed.
    pub fn store(&self) -> &'a Store {
        self.store
    }

    /// A held page's entry moved from `from` to the spelling `to`, the one
    /// `key` now has: an ownership transition. Answers whether the rows at
    /// `to` come from its file, so that the mover publishes them.
    pub fn respelled(&self, key: &str, from: &PageId, to: &PageId) -> bool {
        let root = &self.store.graph.root;
        self.graph().respelled(key, &root.join(from.as_str()));
        self.graph().disk_sourced(&root.join(to.as_str()))
    }
}

/// Whether `rel` names a path strictly below the graph root (never `""`, `"."`,
/// `"./"`, `"a/.."`, or an absolute path).
fn rel_below_root(rel: &str) -> bool {
    let mut depth = 0usize;
    for component in std::path::Path::new(rel).components() {
        match component {
            std::path::Component::Normal(_) => depth += 1,
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => match depth.checked_sub(1) {
                Some(d) => depth = d,
                None => return false,
            },
            _ => return false,
        }
    }
    depth > 0
}

impl<'a> Door<'a> {
    /// The file that is the journal page of `day`, or where it would be made.
    pub fn day_owner(self, day: tine_names::Day) -> Result<DayPath, crate::StoreError> {
        self.0
            .journal_day_path(day, crate::store::page_read::DayDepth::Read)
    }

    /// Wait for the write section. Panics when a writer panicked holding it.
    #[track_caller]
    pub fn section(self) -> Writing<'a> {
        self.0.writing()
    }

    /// Wait for the write section until `deadline`; `None` when it is busy then.
    #[track_caller]
    pub fn section_by(self, deadline: Instant) -> Option<Writing<'a>> {
        self.0.writing_by(deadline)
    }

    /// Whether the store has closed.
    pub fn is_closed(self) -> bool {
        self.0.is_closed()
    }

    /// The last published graph revision. O(1).
    pub fn rev(self) -> GraphRev {
        self.0.changes.rev()
    }

    /// Whether no publication or config delivery has moved the store past `view`.
    pub fn view_current(self, view: &HostView) -> bool {
        self.0.view_current(&view.0)
    }

    /// Build the published view's asset-reference index before the write
    /// section is taken, so the orphan check under it is a lookup.
    pub fn warm_asset_refs(self) {
        self.0.warm_asset_refs()
    }

    /// Where the graph-relative name `rel` is, spelled from the root the
    /// store opened. A name to read, not a target; `rel` must lie strictly below the root.
    pub fn path(self, rel: &str) -> PathBuf {
        assert!(
            rel_below_root(rel),
            "Door::path requires a relative path below the graph root"
        );
        self.0.graph.root.join(rel)
    }

    /// Whether the root is still the directory this store opened.
    pub fn check_root(self) -> io::Result<()> {
        self.0.graph.root_binding.check()
    }

    /// Whether `config`'s managed directories stay inside the graph.
    pub fn require_layout(self, config: &tine_config::Config) -> io::Result<()> {
        self.0.graph.require_configured_layout(config)
    }

    /// May `file` be written at its validated OS path? The file id selects the
    /// bound (the approved assets folder for an asset, else the graph root).
    pub fn target(self, file: &FileId) -> Result<WriteTarget, crate::StoreError> {
        let path = self.0.path_for_os_handoff(file, false)?;
        (self.0.graph.write_target(file, &path)).map_err(|error| match error.kind() {
            io::ErrorKind::InvalidInput => crate::StoreError::InvalidTarget(error.to_string()),
            _ => crate::StoreError::from_io(error),
        })
    }

    /// [`Self::target`] at `file`'s requested spelling, never resolving a final symlink.
    pub fn spelled_target(self, file: &FileId) -> io::Result<WriteTarget> {
        let dst = self.0.spelled_destination(file)?;
        self.0.graph.write_target(file, &dst)
    }

    /// Re-verify an already checked target for `file` after an intermediate step.
    pub fn recheck_target(self, file: &FileId, target: &WriteTarget) -> io::Result<WriteTarget> {
        self.0.graph.write_target(file, target)
    }

    /// Check a staging sibling `name` beside `beside` under `file`'s bound.
    pub fn temp_target(
        self,
        file: &FileId,
        beside: &WriteTarget,
        name: &str,
    ) -> io::Result<WriteTarget> {
        self.0
            .graph
            .write_target(file, &beside.with_file_name(name))
    }

    /// May `rel`, one of Tine's own folders or recovery entries, be written?
    /// Refuses empty/current-dir paths that would hand out the graph root itself.
    pub fn own_target(self, rel: &str) -> io::Result<WriteTarget> {
        if !rel_below_root(rel) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "own_target requires a path below the graph root",
            ));
        }
        (self.0.graph).ensure_write_target(&self.0.graph.root.join(rel))
    }

    /// [`Self::spelled_target`] for the destination of a case-only move, whose
    /// name may already resolve to the source's entry where the folder folds case.
    pub fn respelled_target(self, file: &FileId) -> io::Result<WriteTarget> {
        let g = &self.0.graph;
        let dst = self.0.spelled_destination(file)?;
        let (root, label) = if file.as_str().starts_with("assets/") && g.assets_external() {
            (g.assets_path(), "approved assets root")
        } else {
            (g.root.clone(), "graph root")
        };
        crate::model::write_target::checked_respelled_target(&root, &dst, label, &g.root_binding)
    }

    /// Durably create the folder holding `target`.
    pub fn create_folder_of(self, target: &WriteTarget) -> io::Result<()> {
        self.0.graph.create_folder_of(target)
    }

    /// Where `file` is written with the spelling asked, not the one a folding
    /// volume would resolve it to.
    pub fn spelled_destination(self, file: &FileId) -> io::Result<PathBuf> {
        self.0.spelled_destination(file)
    }

    /// Which file occupies `to`, if any; `spelled` is its [`Self::spelled_destination`].
    pub fn occupant_at(self, to: &FileId, spelled: &Path) -> io::Result<Option<FileId>> {
        self.0.occupant_at(to, spelled)
    }

    /// The page `file` is, named from `text` when given.
    pub fn page_entry(self, file: &FileId, text: Option<&str>) -> Option<PageEntry> {
        (self.0.graph).page_entry_in(&self.0.graph.root.join(file.as_str()), text)
    }

    /// [`Self::page_entry`], noted for the name claims a later lookup reads
    /// (not when `text` is `Some("")`: a path named from its file name alone).
    /// The note is the memo every page read leaves; it is no publication.
    pub fn claimed_entry(self, file: &FileId, text: Option<&str>) -> Option<PageEntry> {
        (self.0.graph).entry_for_path_in(&self.0.graph.root.join(file.as_str()), text)
    }

    /// The file that holds `name` as a `kind`: from the published names when
    /// `indexed`, else by live discovery. The caller decides which.
    pub fn claimant(self, name: &str, kind: PageKind, indexed: bool) -> Option<FileId> {
        match indexed {
            true => self.0.indexed_claimant(name, kind, None),
            false => self.0.graph.find_entry(name, kind),
        }
        .map(|entry| FileId::from(self.0.graph.rel_path(&entry.path)))
    }

    /// Every published page: its name and its graph path. `None` before the
    /// first publication. Memory only, O(pages).
    pub fn published_pages(self) -> Option<Vec<(String, String)>> {
        self.0.published_pages()
    }

    /// The file of a held page not yet in any name index that claims
    /// `entry`'s name or day, other than `except`.
    pub fn held_claimant(self, entry: &PageEntry, except: Option<&FileId>) -> Option<FileId> {
        let g = &self.0.graph;
        let claim = |e: &PageEntry| (e.kind == PageKind::Journal, tine_names::page_key(&e.name));
        g.unindexed_held_keys().into_iter().find_map(|key| {
            let rel = g.held.spellings().spelling(&key);
            let path = g.root.join(&rel);
            if path == entry.path || except.is_some_and(|e| e.as_str() == rel) {
                return None;
            }
            let other = g.page_entry_in(&path, None)?;
            let same = match (entry.date_key, other.date_key) {
                (Some(day), Some(other_day)) => day == other_day,
                _ => claim(entry) == claim(&other),
            };
            same.then(|| FileId::from(rel))
        })
    }

    /// The first unreadable page file other than `file` that could be one of
    /// the pages `keys` name (R-CREATE-UNREADABLE-OWNER).
    /// `keys` is asked only when some page file is unreadable.
    pub fn unreadable_owner(
        self,
        file: &FileId,
        keys: impl FnOnce() -> Vec<String>,
    ) -> Option<FileId> {
        let g = &self.0.graph;
        let unreadable = g.unreadable_pages();
        if unreadable.is_empty() {
            return None;
        }
        let keys = keys();
        unreadable.iter().find_map(|(f, _)| {
            (f != file && keys.iter().any(|k| g.unreadable_page_could_own(f, k))).then(|| f.clone())
        })
    }

    /// Withdraw `file` at `target` into conflict trash if it still holds `expected`.
    pub fn withdraw_exact(
        self,
        file: &FileId,
        target: &WriteTarget,
        expected: &[u8],
        reason: &str,
    ) -> io::Result<Withdrawal> {
        (self.0.graph).transaction_withdraw_exact(file, target, expected, reason)
    }

    /// [`Self::withdraw_exact`] against the bytes of the staged file `expected`.
    pub fn withdraw_matching_file(
        self,
        file: &FileId,
        target: &WriteTarget,
        expected: &WriteTarget,
        reason: &str,
    ) -> io::Result<Withdrawal> {
        self.0
            .graph
            .withdraw_file_to_conflict_if(file, target, reason, |staged| {
                let (mut left, mut right) =
                    (std::fs::File::open(staged)?, std::fs::File::open(expected)?);
                let (mut l, mut r) = ([0u8; 64 * 1024], [0u8; 64 * 1024]);
                loop {
                    let (ln, rn) = (left.read(&mut l)?, right.read(&mut r)?);
                    if ln != rn || l[..ln] != r[..rn] {
                        return Ok(false);
                    }
                    if ln == 0 {
                        return Ok(true);
                    }
                }
            })
    }

    /// The bytes `doc` saves as for `file` over `old`, behind every content
    /// firewall ([`crate::page_save::serialize_page_at`]).
    pub fn serialize_page(
        self,
        file: &FileId,
        doc: &PageDto,
        old: Option<&[u8]>,
        base: Option<&Document>,
        resolving: bool,
    ) -> Result<(Vec<u8>, (Document, bool)), Why> {
        let path = self.0.graph.root.join(file.as_str());
        crate::page_save::serialize_page_at(&self.0.graph, &path, doc, old, base, resolving)
    }

    /// Record one commit's timing in the launch diagnostics.
    pub fn record_save(self, timing: SaveTiming, committed: bool) {
        self.0.graph.diag.save(timing, committed)
    }

    /// Count one case move finished after a stopped process: `completed`,
    /// or its source kept in trash.
    pub fn count_case_move(self, completed: bool) {
        let c = &self.0.graph.storage_diag;
        let counter = if completed {
            &c.case_moves_completed
        } else {
            &c.case_moves_kept_in_trash
        };
        counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether the test fault `point` is armed (and disarm it).
    #[cfg(any(test, feature = "test-faults"))]
    pub fn fault(self, point: FaultPoint) -> bool {
        crate::store::faults::fault(self.0, point)
    }

    /// Wait at the marker-copy test hook.
    #[cfg(any(test, feature = "test-faults"))]
    pub fn pause_marker_copy(self) {
        crate::store::pause_at_hook(&self.0.marker_copy_pause)
    }
}

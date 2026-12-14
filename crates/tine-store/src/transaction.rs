//! Guarded multi-file graph writes. A transaction queues steps without disk
//! I/O; commit checks them, applies them in order, and attempts undo on a
//! failed apply. Changed final bytes publish before return, with external
//! bytes from undo in a separate `Origin::External` change. A config-file
//! write validates managed directories before disk mutation and reloads
//! effective settings before publication of the final state;
//! undo or a failed apply reconciles them
//! against the final disk file.
//! Transactions are not crash atomic and cannot exclude external processes.
//! Commit takes non-page files; the page host writes pages, from a plan built
//! here. Changed final files share one publication after a successful initial
//! load. A failed final
//! read or revision check returns the affected file locations and makes the
//! publication incomplete; callers inspect disk and refresh before retrying.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use tine_base::format::Format;
use tine_base::io_error::IoError;

use crate::store::faults::{fault, FaultPoint};

pub(crate) mod host_op;
mod io_helpers;
mod model_check;
pub use model_check::{CheckPlan, Guarantee, RenameCheck};
mod move_file;
mod plan;
mod preflight;
pub(crate) use preflight::{page_save_target, serialize_page_at};
pub(crate) use read_checks::config_write_failure;
mod prepared;
#[cfg(test)]
mod prepared_move_tests;
use prepared::PreparedRewrite;
#[cfg(test)]
#[path = "transaction_environment_tests.rs"]
mod environment_tests;
mod publication;
mod read_checks;
pub(crate) mod validation;
use io_helpers::{
    collision, content_refusal, directory_read_error, disk_rev, failed, failed_trash_dir,
    publication_path_error, sync_move_dirs,
};
use std::fs::{self, File};
use std::io::{self, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use validation::{
    refuse_read_only_org, rewrite, rewrite_move, validate_config_bytes, validate_config_content,
    validate_page_content, validate_stream,
};

use tine_core::model::PageDto;
use tine_text::doc::Document;

use crate::model::{
    atomic_copy_file_new, atomic_copy_new, atomic_write, atomic_write_new, move_file_noreplace,
    remove_graph_file, replace_if, trash_stamp, Withdrawal, WriteTarget,
};
use crate::store::{Area, FileRev, GraphRev, SaveBase, Store, StoreError, Writing};
use tine_names::{FileId, PageId};

/// Content staged for a new file. Streams are bounded while being copied.
pub enum Content {
    /// Bytes held by the caller.
    Bytes(Vec<u8>),
    /// Read from an open file during commit. Exceeding `max_bytes` returns
    /// `Why::Failed` for non-page files or a content refusal for page files;
    /// bytes are not truncated.
    Stream {
        /// Open source file.
        source: File,
        /// Maximum accepted byte count.
        max_bytes: u64,
    },
}

/// Whether a [`PagePlan::rewrite_refs`] step also rebinds the file's own
/// explicit title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleRebind {
    /// Rewrite references only; the file's own `title::` is a reference-free
    /// property and stays.
    Keep,
    /// Also rebind an own Markdown `title::` that names a mapped old identity,
    /// as a move with a rename map does. This completes an interrupted rename
    /// whose physical move already happened: the file sits at its new name but
    /// still carries the old title.
    Own,
}

/// What a [`PagePlan::rewrite_refs`] call learned from the caller's read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewriteEffect {
    /// The rename map changes nothing in the text the caller read.
    Unchanged,
    /// The rename map changes the text the caller read, or the caller passed
    /// no read, so the step was queued to find out at commit.
    Changes,
}

/// The condition a [`Transaction::trash`] step requires at commit.
#[derive(Clone, Copy)]
pub enum TrashIf<'a> {
    /// Trash the file whatever references it.
    Any,
    /// Trash only an `assets/` file no page references in the newest
    /// publication at or after this view's walk; a referenced asset refuses
    /// with [`Refusal::AssetReferenced`].
    UnreferencedAsset(&'a crate::PlanView),
}

/// Old page or tag name to new name, compared using normalized references.
/// Matching trims surrounding space, removes one boundary slash, then uses
/// Unicode lowercase plus NFC: a `Foo` entry
/// does not rewrite `Foo/Child`. Destination spelling is written as supplied;
/// bare tags use brackets for multiword names.
/// Rewrites `[[page]]`, bare and bracketed tags, supported Org page links,
/// embeds containing those references, and bare `tags::` values. Other
/// reference-bearing property values can be found by `explicit_referrers`
/// without being rewritten. Code spans are not rewritten. Bracketed references
/// inside `alias::`, `title::`, and query arguments are rewritten because the
/// raw-text rewriter scans those regions too.
///
/// The page planner supplies the selected-member substitution, so every site
/// follows the same destination.
#[derive(Debug, Default)]
pub struct RenameMap(pub Vec<(String, String)>);

// Copying a map is O(entries), so a plan's steps share one through an `Arc`
// (PC-3); the count lets a test pin that no step copies it.
impl Clone for RenameMap {
    fn clone(&self) -> Self {
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::rename_map_clone();
        Self(self.0.clone())
    }
}

/// What a page move does to the moved file's bytes: keep them, rewrite its
/// references and own title for a [`RenameMap`], or the same rewrite with the
/// reference proposal the caller already made from its planning read of
/// `old` (so preflight does not walk the page again). An `Option<&RenameMap>`
/// converts: `None` keeps the bytes, `Some` rewrites. The map is shared, not
/// copied, per step: a namespace rename queues one move per child.
#[derive(Debug)]
pub enum MoveRewrite {
    /// Move the bytes unchanged.
    Verbatim,
    /// Rewrite the moved file for this rename.
    Rewrite(Arc<RenameMap>),
    /// Rewrite for `renames`, reusing `proposal`, made from `old` under
    /// `format`. Preflight reuses it only when the staged bytes equal `old`,
    /// the configured format is `format`, the source and destination have
    /// the same syntax and the certificate checks; otherwise it recomputes.
    Prepared {
        /// The rename the proposal was made for.
        renames: Arc<RenameMap>,
        /// The planning read's text.
        old: String,
        /// Its reference rewrite and certificate.
        proposal: tine_core::refs::RenameProposal,
        /// The filename format it was made under.
        format: tine_config::FileNameFormat,
    },
}

impl From<Option<&RenameMap>> for MoveRewrite {
    fn from(renames: Option<&RenameMap>) -> Self {
        renames.map_or(MoveRewrite::Verbatim, |map| {
            MoveRewrite::Rewrite(Arc::new(map.clone()))
        })
    }
}

/// Result of an individual committed transaction step.
#[derive(Debug)]
pub enum StepResult {
    /// File was created or replaced.
    Written {
        /// Written file.
        file: FileId,
        /// Revision of its new bytes.
        rev: FileRev,
    },
    /// Save, replace, or reference rewrite found the same bytes on disk, or a
    /// read-only expectation matched. A stale base still returns `Why::Conflict`.
    Unchanged {
        /// Unchanged file.
        file: FileId,
        /// Current disk revision.
        rev: FileRev,
    },
    /// Source was moved into graph trash.
    Trashed {
        /// Original file identity.
        file: FileId,
        /// New identity in the trash area.
        trashed: FileId,
    },
    /// File was moved to a new identity. If rewritten bytes required retiring
    /// the source into trash, that trash id is not returned here.
    Moved {
        /// Destination identity.
        to: FileId,
        /// Revision at the destination.
        rev: FileRev,
    },
}

mod refusal;
pub use refusal::Refusal;

/// Reason a transaction did not commit.
#[derive(Debug)]
pub enum Why {
    /// An expected revision did not match the disk state. `disk: None` means
    /// the file disappeared; do not recreate it without a new user decision.
    Conflict {
        /// File whose guard failed.
        file: FileId,
        /// Current revision, or `None` if absent.
        disk: Option<FileRev>,
    },
    /// A step was refused by policy or validation.
    Refused(Refusal),
    /// An I/O operation failed.
    Failed(IoError),
}

/// Disk differences left after an unsuccessful transaction's undo.
#[derive(Debug, Default)]
pub struct Rollback {
    /// External changes preserved during undo. `Some(id)` names where changed
    /// bytes were moved into the trash recovery area; `None` means they remain
    /// live. On a changed live file, undo stages it in conflict trash, compares
    /// it with the transaction's bytes, and tries a no-replace move back. It
    /// remains in recovery only if a new live winner took the name. Check
    /// `undo_failed` separately to learn whether old bytes were restored.
    /// Pre-transaction bytes are held in memory during commit; undo writes
    /// them back when possible, or preserves a copy in conflict recovery
    /// when a different live file wins the name. If an external file remains
    /// live, those prior bytes are preserved separately in conflict recovery;
    /// `kept_external` names the external file, not that prior-byte copy.
    pub kept_external: Vec<(FileId, Option<FileId>)>,
    /// Files undo could not restore, with their errors.
    pub undo_failed: Vec<(FileId, IoError)>,
}

/// A committed set of steps or a refusal with its undo result.
#[derive(Debug)]
pub enum TxOutcome {
    /// All steps completed. A changed transaction normally publishes a view
    /// of its final state. After a failed initial load, its writes stand but
    /// publication waits for successful `refresh()` recovery.
    Committed {
        /// Results in input order.
        steps: Vec<StepResult>,
        /// Bounded derived-answer delta of this publication; absent when
        /// unchanged, or when the publication waits for the first view.
        change: Option<crate::Change>,
        /// Generation publishing the disk state, or current one if unchanged.
        /// During a failed initial load this is the unchanged current revision:
        /// no view covers the write until recovery's first view does. While
        /// the initial load runs with no view yet, it is also the current
        /// revision: the first complete view contains the write, and the
        /// write's own change follows it (`store/first_view.rs`).
        graph_rev: GraphRev,
    },
    /// Disk steps applied, but at least one final file could not be read for
    /// publication. The caller must inspect disk and refresh before retrying.
    PublicationIncomplete {
        /// Applied step results in input order.
        steps: Vec<StepResult>,
        /// Graph-relative files whose final state could not be observed.
        files: Vec<(FileId, IoError)>,
        /// Last successfully published graph generation.
        graph_rev: GraphRev,
    },
    /// The transaction did not commit. Preflight checks every step before any
    /// write; an apply failure attempts undo of prior steps and the failed
    /// step, which may already have written, in reverse application order.
    /// Inspect the final disk state and
    /// `rollback`, including for `step`. Changed final disk bytes publish after
    /// a successful initial load. Store-written bytes use `Origin::Own`;
    /// concurrent external bytes surviving undo use `Origin::External`.
    /// A watcher echo is not guaranteed. After a failed initial load, publication waits
    /// for successful `refresh()` recovery.
    NotCommitted {
        /// Zero-based index of the failed step.
        step: usize,
        /// Conflict, refusal, or I/O failure.
        why: Why,
        /// Differences undo could not remove; empty on preflight failure.
        rollback: Rollback,
        /// Final files that could not be read for publication after rollback.
        publication_errors: Vec<(FileId, IoError)>,
        /// Last generation published for the final disk state. If both own and
        /// external changes survive undo, the external publication comes last.
        /// During a failed initial load this is the unchanged current revision:
        /// no view covers a changed result until recovery's first view does.
        graph_rev: GraphRev,
    },
}

/// Whether a queued page save may replace a file that carries VCS merge
/// conflict markers. Scoped to the one step that carries it: there is no
/// store-wide mode, so the exemption cannot outlive the resolving transaction.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Markers {
    /// Ordinary save: a marker-bearing file on disk is refused in preflight.
    Refuse,
    /// `SaveBase::ResolvingMarkers`: the resolution itself. The old bytes
    /// are staged byte-exact in conflict trash before the replacement.
    Resolve,
}

enum Step {
    Save {
        id: PageId,
        base: SaveBase,
        doc: PageDto,
        markers: Markers,
    },
    Create {
        file: FileId,
        content: Content,
    },
    Unique {
        area: Area,
        stem: String,
        ext: String,
        content: Content,
    },
    Replace {
        file: FileId,
        expected: FileRev,
        bytes: Vec<u8>,
    },
    Expect {
        file: FileId,
        expected: FileRev,
    },
    Rewrite {
        id: PageId,
        expected: FileRev,
        renames: Arc<RenameMap>,
        rebind_title: bool,
        prepared: Option<Box<PreparedRewrite>>,
        /// The model's check of the final bytes ([`PagePlan::check`]).
        check: Option<Box<RenameCheck>>,
    },
    Move {
        file: FileId,
        expected: FileRev,
        to: FileId,
        renames: Option<Arc<RenameMap>>,
        prepared: Option<Box<PreparedRewrite>>,
        /// The model's check of the final bytes ([`PagePlan::check`]).
        check: Option<Box<RenameCheck>>,
    },
    Trash {
        file: FileId,
        expected: FileRev,
        /// An orphan-only trash: the view whose latest publication it checks.
        orphan_of: Option<crate::PlanView>,
    },
}

impl Step {
    /// A rewrite or move step's prepared rewrite and model check, taken out
    /// for its preflight ([`PagePlan::prepare_steps`]), which frees them.
    fn take_certified(&mut self) -> (Option<Box<PreparedRewrite>>, Option<Box<RenameCheck>>) {
        match self {
            Step::Rewrite {
                prepared, check, ..
            }
            | Step::Move {
                prepared, check, ..
            } => (prepared.take(), check.take()),
            _ => (None, None),
        }
    }
}

/// `Transaction` has no door to these steps: only `PagePlan::plan` takes them.
const PLAN_ONLY: &str = "a page step reached the non-page commit";

struct Prepared {
    src: FileId,
    dst: Option<FileId>,
    old: Option<Vec<u8>>,
    new: Option<Vec<u8>>,
    opaque_rev: Option<FileRev>,
    /// A page save's new bytes as the serializer parsed them (its round-trip
    /// parse), with the path serialization validated, which `PagePlan::plan`
    /// hands its caller (`HostOp::saved`) without resolving the path again.
    parsed: Option<(PathBuf, tine_text::doc::Document)>,
}

enum Expected {
    Bytes(Vec<u8>),
    File(PathBuf),
}

enum UndoKind {
    Expect,
    Replace,
    Create,
    Move,
    Rename,
    Trash,
}

struct Undo {
    kind: UndoKind,
    src: FileId,
    dst: Option<FileId>,
    trash: Option<FileId>,
    old: Option<Vec<u8>>,
    new: Option<Expected>,
    new_rev: Option<FileRev>,
    created: bool,
    moved: bool,
}

/// Read-only builder for page changes admitted by [`crate::PageHost`].
/// Its only public consuming operation is [`Self::plan`]. "Commit" in its
/// step docs means where the step runs: [`OneChange::commit`] for a non-page
/// file, the page host for a page, which does not undo across pages.
///
/// A feature crate can plan a page change, but cannot commit it:
/// ```compile_fail,E0599
/// use tine_store::{Area, Content, Store, WriteEngine};
/// fn feature_write(store: &Store) {
///     let page = store.file_id(Area::Pages, "example.md").unwrap();
///     let mut plan = store.page_plan(Some(tine_store::EditKind::ReplacePage));
///     plan.create(&page, Content::Bytes(b"- example\n".to_vec()));
///     plan.commit();
/// }
/// ```
/// The commit builder cannot acquire page-save capability either:
/// ```compile_fail,E0599
/// use tine_names::PageId;
/// use tine_store::{EditKind, SaveBase, Store, WriteEngine};
/// use tine_core::model::PageDto;
/// fn feature_write(store: &Store, page: &PageId, doc: &PageDto) {
///     let mut tx = store.transaction(Some(EditKind::ReplacePage));
///     tx.save_page(&[EditKind::ReplacePage], page, SaveBase::CreateNew, doc);
/// }
/// ```
pub struct PagePlan<'a> {
    store: &'a Store,
    non_page: bool,
    /// Set by [`Self::plan`]: the steps become a host operation, the only
    /// place a raw page replacement ([`Self::replace_page_bytes`]) is legal.
    for_host: bool,
    steps: Vec<Step>,
    /// Declared intent for page-file steps other than `save_page` (which
    /// carries its own). [`Self::plan`] hands it to the host operation.
    /// Nothing checks that a raw page-file step has one: the kind is request
    /// metadata, and refusing would strand the user's write.
    kinds: Vec<crate::EditKind>,
    // Exact names sampled once per directory per commit phase.
    spelling_entries:
        std::cell::RefCell<BTreeMap<PathBuf, BTreeMap<std::ffi::OsString, std::ffi::OsString>>>,
    /// The planning context [`Self::expect_view`] requires at commit.
    view: Option<(crate::GraphRev, std::sync::Arc<tine_config::Config>)>,
}

/// Expectations for one guarded non-page change. Adding the change consumes
/// this builder. File steps refuse page targets before any mutation.
pub struct Transaction<'a>(PagePlan<'a>);

/// Entry points for guarded graph writes.
pub trait WriteEngine {
    /// Begin a guarded non-page transaction. Page changes use [`Self::page_plan`].
    fn transaction(&self, kind: Option<crate::EditKind>) -> Transaction<'_>;

    /// Begin a read-only page plan using the transaction preflight. This Store
    /// does not lock other Store instances or external processes. Two stores
    /// on one graph have separate `GraphRev` sequences and can observe one
    /// another's writes as external changes; both still use revision guards.
    fn page_plan(&self, kind: Option<crate::EditKind>) -> PagePlan<'_>;

    /// Stage a byte-exact copy of `old`, the bytes of a conflicted page file
    /// `file`, under `logseq/.tine-trash/conflicts/<stamp>__markers__<name>`
    /// (no-replace, fsync'd), before a host operation resolves them (DESIGN
    /// §3.4 pre): a crash leaves the old file plus its copy, or the resolved
    /// file plus the copy, never a lost side. A refused operation leaves the
    /// copy in trash. One write + fsync of `old`.
    fn stage_marker_copy(&self, file: &FileId, old: &[u8]) -> Result<FileId, crate::Why>;
}

impl WriteEngine for Store {
    fn transaction(&self, kind: Option<crate::EditKind>) -> Transaction<'_> {
        let mut inner = self.page_plan(kind);
        inner.non_page = true;
        Transaction(inner)
    }

    fn page_plan(&self, kind: Option<crate::EditKind>) -> PagePlan<'_> {
        PagePlan {
            store: self,
            non_page: false,
            for_host: false,
            steps: Vec::new(),
            kinds: kind.into_iter().collect(),
            spelling_entries: Default::default(),
            view: None,
        }
    }

    fn stage_marker_copy(&self, file: &FileId, old: &[u8]) -> Result<FileId, crate::Why> {
        #[cfg(test)]
        crate::store::pause_at_hook(&self.marker_copy_pause);
        self.page_plan(None).stage_marker_file(file, old)
    }
}

impl<'a> Transaction<'a> {
    /// Queue a no-replace non-page creation.
    pub fn create(mut self, file: &FileId, content: Content) -> OneChange<'a> {
        self.0.create(file, content);
        OneChange(self.0)
    }

    /// Queue a uniquely named non-page creation.
    pub fn create_unique(
        mut self,
        area: Area,
        stem: &str,
        ext: &str,
        content: Content,
    ) -> OneChange<'a> {
        self.0.create_unique(area, stem, ext, content);
        OneChange(self.0)
    }

    /// Queue a guarded non-page replacement, including graph config.
    pub fn replace(mut self, file: &FileId, expected: FileRev, bytes: Vec<u8>) -> OneChange<'a> {
        self.0.replace(file, expected, bytes);
        OneChange(self.0)
    }

    /// Queue a read-only revision guard; this may inspect a page.
    pub fn expect(&mut self, file: &FileId, expected: FileRev) -> &mut Self {
        self.0.expect(file, expected);
        self
    }

    /// Require the planning graph and config to remain current.
    pub fn expect_view(&mut self, view: &crate::PlanView) -> &mut Self {
        self.0.expect_view(view);
        self
    }

    /// Queue a move between non-page files.
    pub fn move_file(
        mut self,
        file: &FileId,
        expected: FileRev,
        to: &FileId,
        renames: Option<&RenameMap>,
    ) -> OneChange<'a> {
        self.0.move_file(file, expected, to, renames);
        OneChange(self.0)
    }

    /// Queue guarded non-page trash.
    pub fn trash(mut self, file: &FileId, expected: FileRev, when: TrashIf<'_>) -> OneChange<'a> {
        self.0.trash(file, expected, when);
        OneChange(self.0)
    }
}

/// A guarded non-page write with exactly one changing step.
/// ```compile_fail,E0599
/// use tine_names::FileId;
/// use tine_store::{Content, FileRev, Transaction, TrashIf};
/// fn two_changes(mut tx: Transaction<'_>, file: &FileId) {
///     tx.create(file, Content::Bytes(vec![]))
///         .trash(file, FileRev::from_bytes(b""), TrashIf::Any);
/// }
/// ```
pub struct OneChange<'a>(PagePlan<'a>);

impl OneChange<'_> {
    /// Apply the guarded change and attempt undo if it fails.
    pub fn commit(self) -> TxOutcome {
        self.0.commit_non_page()
    }

    /// Run read-only preflight before a mixed batch publishes. Commit repeats
    /// the checks under its locks; concurrent changes can still cause refusal.
    pub fn validate(&mut self) -> Result<(), Why> {
        let plan = &mut self.0;
        plan.await_reference_publication();
        let writing = plan.store.writing();
        let names = plan.preflight_names(&writing).map_err(|(_, why)| why)?;
        let pages = writing.pages(&names);
        let _guards = pages.lock();
        let result = plan
            .prepare_steps(&writing)
            .map(|_| ())
            .map_err(|(_, why)| why);
        plan.spelling_entries.borrow_mut().clear();
        result
    }
}

/// A page file's alternate-extension twin (`.md` ↔ `.org`) on disk, from one
/// metadata call: another file claiming the same page name. Shared by the
/// transaction's create checks and the page host's save (STEP3 §3.2).
pub(crate) fn alternate_extension_twin(path: &Path) -> io::Result<Option<PathBuf>> {
    let alt = match path.extension().and_then(|value| value.to_str()) {
        Some("md") => path.with_extension("org"),
        Some("org") => path.with_extension("md"),
        _ => return Ok(None),
    };
    match fs::symlink_metadata(&alt) {
        Ok(_) => Ok(Some(alt)),
        Err(error) if tine_files::atomic_file::names_nothing(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

enum ClaimStage {
    Transaction { absent: bool },
    HostSave,
}

impl<'a> PagePlan<'a> {
    /// Queue a guarded page save. `CreateNew` requires absence; `Existing`
    /// compares the current raw-byte revision. A Guide DTO is refused as
    /// ephemeral before disk access. `CreateNew` checks both the exact target
    /// and an alternate extension, and refuses an indexed name or day twin.
    /// No disk I/O until the page host runs the plan. `ResolvingMarkers` is the
    /// one save allowed to replace a file carrying VCS conflict markers
    /// (R-VCS-MARKERS): the host first stages a byte-exact copy of the old file
    /// under `logseq/.tine-trash/conflicts/<stamp>__markers__<name>` (one extra
    /// write + fsync of the old bytes). A refused operation leaves that copy.
    /// The host's cost includes page bytes and O(P) graph metadata on
    /// publication.
    pub fn save_page(
        &mut self,
        kinds: &[crate::EditKind],
        id: &PageId,
        base: SaveBase,
        doc: &PageDto,
    ) -> &mut Self {
        self.record_kinds(kinds);
        let (base, markers) = match base {
            SaveBase::ResolvingMarkers(rev) => (SaveBase::Existing(rev), Markers::Resolve),
            other => (other, Markers::Refuse),
        };
        self.steps.push(Step::Save {
            id: id.clone(),
            base,
            doc: doc.clone(),
            markers,
        });
        self
    }

    /// Queue a no-replace file creation. Page text must be UTF-8 and cannot
    /// claim a name or journal day already held by another file in the store's
    /// current file-list index (built before open returns and updated by later
    /// observations). This takes
    /// raw content, unlike `save_page`'s structured `PageDto` serialization.
    /// Queueing bytes copies O(input bytes); commit writes and syncs them and
    /// can spend O(P) on publication metadata.
    /// It checks target safety, UTF-8, the 64 MiB input cap, and the 128-level
    /// source depth cap for page files, but does not run the Org round-trip
    /// editability check because no prior page is rewritten.
    pub fn create(&mut self, file: &FileId, content: Content) -> &mut Self {
        self.steps.push(Step::Create {
            file: file.clone(),
            content,
        });
        self
    }

    /// Queue a no-replace creation of `stem` + `ext`, trying `stem_1`,
    /// `stem_2`, and so on on collision. `stem` is one path component; `ext`
    /// includes its leading dot, or is empty. An invalid name is refused.
    /// `Area::Trash` and `Area::Meta` with `config` + `.edn` are refused.
    /// The chosen id appears in the step result.
    /// Cost O(new bytes + collisions): an occupied candidate costs one
    /// `metadata` call; its content is never read.
    /// A page target uses the same raw UTF-8 and
    /// target-safety and indexed twin checks as `create`, not `PageDto`
    /// serialization. An exact occupied candidate tries the next suffix;
    /// an alternate name or journal-day claimant refuses creation.
    pub(crate) fn create_unique(
        &mut self,
        area: Area,
        stem: &str,
        ext: &str,
        content: Content,
    ) -> &mut Self {
        self.steps.push(Step::Unique {
            area,
            stem: stem.into(),
            ext: ext.into(),
            content,
        });
        self
    }

    /// Queue replacement of a non-page file guarded by `expected`. Use
    /// `Store::file_id(Area::Meta, "config.edn")` to replace graph config;
    /// unsafe configured pages or journals directories are refused before
    /// any transaction file changes.
    /// If its final bytes change, commit reloads effective config before the
    /// publication; a clean rollback leaves effective config at the baseline.
    /// A config replacement can reparse O(P + B) page and block data in
    /// addition to reading the new config.
    // Reload invalidates parsed graph caches before publication.
    /// Page text must instead use [`Self::save_page`]; passing a page target
    /// is refused as `Refusal::InvalidTarget`.
    pub(crate) fn replace(
        &mut self,
        file: &FileId,
        expected: FileRev,
        bytes: Vec<u8>,
    ) -> &mut Self {
        self.steps.push(Step::Replace {
            file: file.clone(),
            expected,
            bytes,
        });
        self
    }

    /// Queue a raw-bytes replacement of an existing page guarded by
    /// `expected`, for a host operation only ([`Self::plan`]; a
    /// [`Transaction`] refuses page targets). The bytes come from outside
    /// Tine (a git pull's blob, ADR 0078 §4) and are written exactly as they
    /// are: they pass the page input checks [`Self::create`] runs (UTF-8, the
    /// 64 MiB input cap, the source depth cap), and there is no round-trip
    /// check, because Tine serializes nothing. Cost O(bytes) at plan.
    pub fn replace_page_bytes(
        &mut self,
        id: &PageId,
        expected: FileRev,
        bytes: Vec<u8>,
    ) -> &mut Self {
        self.steps.push(Step::Replace {
            file: id.file(),
            expected,
            bytes,
        });
        self
    }

    /// Queue a read-only revision guard for an existing file. Commit checks
    /// `expected` during preflight and again at this step under the same
    /// per-file lock as writes; absence or changed bytes return `Why::Conflict`.
    /// It writes and publishes nothing, and needs no page edit kind. I/O
    /// errors return `Why::Failed`; unsafe page input can be refused. An
    /// external process can still change the file between this final check
    /// and a later step's write. Cost is two full reads and hashes of this
    /// file, including parse validation when it is a page.
    pub(crate) fn expect(&mut self, file: &FileId, expected: FileRev) -> &mut Self {
        self.steps.push(Step::Expect {
            file: file.clone(),
            expected,
        });
        self
    }

    /// Commit only in the context `view` was planned in (STEP3 A-W1, B2): under
    /// the writer, before any step is prepared, the published graph revision
    /// and the config must still be `view`'s, or commit returns `Why::Conflict`
    /// naming `logseq/config.edn` and writes nothing. It covers every step,
    /// including moves and trashes whose output depends on the filename format,
    /// so a plan that read the graph or encoded names under an older context
    /// is replanned rather than applied. Any later publication counts, so a
    /// caller retries a bounded number of times. Cost O(1) when it holds.
    pub fn expect_view(&mut self, view: &crate::PlanView) -> &mut Self {
        self.view = Some((view.rev(), std::sync::Arc::clone(&view.config.config)));
        self
    }

    /// Queue a guarded page-reference rewrite of `id` against revision
    /// `expected`. Obtain each referrer's `FileRev` with `Store::page` or
    /// `Store::read` after locating it in a graph view. Recheck revisions if
    /// the view may be stale; each referrer needs its own file read.
    ///
    /// `read` is the text the caller read at `expected`, if any. With it the
    /// rewrite is computed once here (`tine_core::refs::rename_rewrite`) and
    /// reported: [`RewriteEffect::Unchanged`] queues nothing unless `title` is
    /// [`TitleRebind::Own`]; a changing rewrite is kept for preflight, which
    /// still stages the file against `expected` and reuses the kept bytes only
    /// when the staged bytes are byte-identical to `read` and the filename
    /// format is unchanged, otherwise it recomputes (GH #623). Without `read`
    /// the step is always queued and [`RewriteEffect::Changes`] is reported;
    /// commit reports [`StepResult::Unchanged`] for a no-op.
    ///
    /// `title` [`TitleRebind::Own`] also rebinds the file's own explicit title
    /// (completing an interrupted rename in place, under the same revision
    /// guard); it is always queued and never reuses a kept rewrite.
    ///
    /// Unsafe Org edits are refused as read-only, and a rewrite that would
    /// change a file carrying VCS conflict markers is refused
    /// (R-VCS-MARKERS). There is no partial rename mode: omit that referrer if
    /// leaving its old link is acceptable. This rewrites file content, not an
    /// unsaved editor buffer. Cost: O(read) here when `read` is given; commit
    /// reads, parses, rewrites (unless reused) and writes each queued
    /// referrer, O(its text bytes), plus publication metadata.
    pub fn rewrite_refs(
        &mut self,
        id: &PageId,
        expected: FileRev,
        read: Option<&str>,
        renames: &Arc<RenameMap>,
        title: TitleRebind,
    ) -> RewriteEffect {
        let file = id.file();
        let mut prepared = None;
        let effect = match read {
            None => RewriteEffect::Changes,
            Some(text) => {
                let config = self.store.config();
                let name_format = config.file_name_format;
                let days = config.config.journal_format();
                let is_org = Format::from_path(Path::new(file.as_str())).is_org();
                let keyed = |pairs: &[(String, String)]| {
                    pairs
                        .iter()
                        .map(|(a, b)| (tine_names::page_key(a), b.clone()))
                        .collect()
                };
                let proposal = tine_core::refs::rename_proposal(
                    text,
                    is_org,
                    &keyed(&renames.0),
                    tine_core::refs::RenameFormat {
                        names: name_format,
                        days: Some(&days),
                    },
                );
                let Ok(proposal) = proposal else {
                    self.steps.push(Step::Rewrite {
                        id: id.clone(),
                        expected,
                        renames: Arc::clone(renames),
                        rebind_title: title == TitleRebind::Own,
                        prepared: None,
                        check: None,
                    });
                    return RewriteEffect::Changes;
                };
                let new = proposal.text;
                if new == text {
                    RewriteEffect::Unchanged
                } else {
                    if title == TitleRebind::Keep {
                        prepared = Some(Box::new(PreparedRewrite::new(
                            file.clone(),
                            text.to_owned(),
                            new,
                            name_format,
                            proposal.trace,
                            false,
                        )));
                    }
                    RewriteEffect::Changes
                }
            }
        };
        if effect == RewriteEffect::Changes || title == TitleRebind::Own {
            self.steps.push(Step::Rewrite {
                id: id.clone(),
                expected,
                renames: Arc::clone(renames),
                rebind_title: title == TitleRebind::Own,
                prepared,
                check: None,
            });
        }
        effect
    }

    /// Queue a guarded no-replace move to a different file ID. A destination
    /// equal to the source names one file twice and the commit refuses it
    /// before any write (`Refusal::RepeatedFile`); an interrupted rename is
    /// completed in place with [`Self::rewrite_refs`] and [`TitleRebind::Own`].
    /// Optional ref rewrites rebind an own Markdown `title::`
    /// matching the mapped old identity and destination; other titles, aliases
    /// and namespace children stay untouched. Changed bytes leave an old-byte
    /// copy in trash; unchanged bytes rename directly.
    /// `resolve` follows the destination; later referrers need a later query.
    /// Twin claims are refused. A read-only Org source may move without a
    /// rewrite; asking to rewrite its bytes invokes the round-trip check.
    /// A case-only rename changes spelling on case-sensitive and case-folding
    /// filesystems when the destination is absent or is the unique source's
    /// alternate spelling. Distinct directory entries (including hard links)
    /// refuse. It moves through existing graph trash with both moves synced:
    /// a crash between them leaves bytes recoverable via a guarded move from trash; a
    /// crash after publication leaves the page at its new spelling. An I/O
    /// failure attempts ordinary transaction undo. See docs/storage-contract.md.
    /// Moves between pages and journals change the file's area identity and
    /// require a guarded source and free destination. Moving into graph
    /// trash is refused; use [`Self::trash`] for that operation. Commit hashes
    /// source bytes and may rewrite/sync the destination, plus O(P) metadata
    /// for publication.
    pub fn move_file(
        &mut self,
        file: &FileId,
        expected: FileRev,
        to: &FileId,
        rewrite: impl Into<MoveRewrite>,
    ) -> &mut Self {
        let (renames, prepared) = match rewrite.into() {
            MoveRewrite::Verbatim => (None, None),
            MoveRewrite::Rewrite(renames) => (Some(renames), None),
            MoveRewrite::Prepared {
                renames,
                old,
                proposal,
                format,
            } => (
                Some(renames),
                Some(Box::new(PreparedRewrite::new(
                    file.clone(),
                    old,
                    proposal.text,
                    format,
                    proposal.trace,
                    false,
                ))),
            ),
        };
        self.steps.push(Step::Move {
            file: file.clone(),
            expected,
            to: to.clone(),
            renames,
            prepared,
            check: None,
        });
        self
    }

    /// Guarded one-file trash; caller chooses twin claimants. Refusals preserve bytes.
    /// Returns a Journal/Conflict trash id; Org read-only can move. Cost O(bytes + P metadata).
    /// [`TrashIf::UnreferencedAsset`] queues recoverable trash of an
    /// unreferenced asset: commit checks the view's latest publication under
    /// the writer, refusing partial inventories and referenced assets. That
    /// costs O(B + source bytes); an external arrival after the view's walk
    /// that is not yet published can still race. [`TrashIf::Any`] has no such
    /// orphan requirement (for example intentional PDF annotation removal).
    pub fn trash(&mut self, file: &FileId, expected: FileRev, when: TrashIf<'_>) -> &mut Self {
        self.steps.push(Step::Trash {
            file: file.clone(),
            expected,
            orphan_of: match when {
                TrashIf::Any => None,
                TrashIf::UnreferencedAsset(plan) => Some(plan.clone()),
            },
        });
        self
    }

    fn page(&self, file: &FileId) -> bool {
        self.store.as_page(file).is_some()
    }

    fn twin(&self, file: &FileId, source: Option<&FileId>, absent: bool) -> Result<(), Why> {
        self.disk_twin(file, source)?;
        self.check_page_claim(file, None, source, ClaimStage::Transaction { absent })
    }

    /// The one name/day claim guard. An absent destination claims its filename; a move
    /// exempts its source; a create also checks unreadable owners. Only a non-move
    /// transaction create uses live discovery when its name memo is cold. At most one
    /// preamble read per unindexed held key.
    fn check_page_claim(
        &self,
        file: &FileId,
        name: Option<&str>,
        source: Option<&FileId>,
        stage: ClaimStage,
    ) -> Result<(), Why> {
        if matches!(stage, ClaimStage::Transaction { .. }) && !self.page(file) {
            return Ok(());
        }
        let path = self.path(file)?.into_path();
        let graph = &self.store.graph;
        let text = match stage {
            ClaimStage::Transaction { absent: false } => None,
            _ => Some(""),
        };
        let Some(entry) = graph.entry_for_path_in(&path, text) else {
            return Ok(());
        };
        let source = source.map(|source| graph.root.join(source.as_str()));
        let claimant = match stage {
            ClaimStage::Transaction { .. } if source.is_none() => {
                graph.find_entry(&entry.name, entry.kind)
            }
            _ => self.store.indexed_claimant(&entry.name, entry.kind, None),
        };
        let twin = claimant
            .map(|existing| existing.path)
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

    /// Refusal R-CREATE-UNREADABLE-OWNER (docs/storage-contract.md; master
    /// 69e0a885ddf9 + 69525c055f0b, GH #543). Threat scenario: sync delivery,
    /// an interrupted external write or malformed imported Markdown/Org leaves
    /// a page file Tine cannot read, so its name is unknown; creating a page of
    /// a name it could carry gives that name two files once the bad file is
    /// repaired. Only the names that file could be are refused
    /// (`Graph::unreadable_page_could_own`), and the refusal names the file;
    /// every other creation proceeds. Check the filename and, for a page
    /// save, the proposed name.
    /// Cost: O(unreadable rows) metadata checks, each at most one bounded read.
    fn unreadable_owner(
        &self,
        file: &FileId,
        filename: &str,
        name: Option<&str>,
    ) -> Result<(), Why> {
        let unreadable = self.store.graph.unreadable_pages();
        if unreadable.is_empty() {
            return Ok(());
        }
        let mut keys: Vec<String> = std::iter::once(filename)
            .chain(name)
            .map(tine_names::page_key)
            .filter(|key| !key.is_empty())
            .collect();
        keys.dedup();
        for (failed, _) in unreadable.iter() {
            if failed == file {
                continue;
            }
            if keys
                .iter()
                .any(|key| self.store.graph.unreadable_page_could_own(failed, key))
            {
                return Err(Why::Refused(Refusal::UnreadableOwner {
                    file: failed.clone(),
                }));
            }
        }
        Ok(())
    }

    fn disk_twin(&self, file: &FileId, source: Option<&FileId>) -> Result<(), Why> {
        if !self.page(file) {
            return Ok(());
        }
        let path = self.path(file)?;
        let alt = alternate_extension_twin(&path).map_err(|error| {
            if error.kind() == io::ErrorKind::InvalidData {
                content_refusal(error)
            } else {
                Why::Failed(error.into())
            }
        })?;
        if let Some(alt) = alt {
            let existing = self.store.graph.rel_path(&alt);
            if source.is_none_or(|source| source.as_str() != existing) {
                return Err(Why::Refused(Refusal::Twin {
                    existing: PageId::from(existing),
                }));
            }
        }
        Ok(())
    }

    fn stage(&self, file: &FileId, expected: &FileRev) -> Result<Vec<u8>, Why> {
        let path = self.path(file)?;
        match if self.page(file) {
            crate::model::read_parse_bytes(&path)
        } else {
            fs::read(&path)
        } {
            Ok(bytes) if FileRev::from_bytes(&bytes) == *expected => Ok(bytes),
            Ok(bytes) => Err(Why::Conflict {
                file: file.clone(),
                disk: Some(FileRev::from_bytes(&bytes)),
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(Why::Conflict {
                file: file.clone(),
                disk: None,
            }),
            Err(error) if self.page(file) && error.kind() == io::ErrorKind::InvalidData => {
                Err(content_refusal(error))
            }
            Err(error) => Err(Why::Failed(error.into())),
        }
    }

    fn oversized_page_rev(
        &self,
        file: &FileId,
        expected: &FileRev,
    ) -> Result<Option<FileRev>, Why> {
        if !self.page(file) {
            return Ok(None);
        }
        let path = self.path(file)?;
        let len = match fs::metadata(&path) {
            Ok(metadata) => metadata.len(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(Why::Conflict {
                    file: file.clone(),
                    disk: None,
                })
            }
            Err(error) => return Err(failed(error)),
        };
        if len <= crate::model::PARSE_INPUT_MAX_BYTES {
            return Ok(None);
        }
        let disk = FileRev::from_file(&path).map_err(failed)?;
        if disk != *expected {
            return Err(Why::Conflict {
                file: file.clone(),
                disk: Some(disk),
            });
        }
        Ok(Some(disk))
    }

    /// Whether `file`'s name is taken, from one `metadata` call: never its
    /// content, so probing a name held by a large opaque asset costs no
    /// memory or reads (I-22). A directory at the name is a failure, as when
    /// [`Self::absent`] reads it.
    fn occupied(&self, file: &FileId) -> Result<bool, Why> {
        let path = self.path(file)?;
        match fs::metadata(&path) {
            Ok(meta) if meta.is_dir() => Err(Why::Failed(
                directory_read_error(io::Error::from(io::ErrorKind::IsADirectory), &path).into(),
            )),
            Ok(_) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(Why::Failed(directory_read_error(error, &path).into())),
        }
    }

    /// `Ok` when `file` does not exist; otherwise a conflict carrying its
    /// revision, hashed by streaming in 64 KiB chunks (bounded memory for any
    /// occupant size).
    fn absent(&self, file: &FileId) -> Result<(), Why> {
        if !self.occupied(file)? {
            return Ok(());
        }
        let path = self.path(file)?;
        match FileRev::from_file(&path) {
            Ok(rev) => Err(Why::Conflict {
                file: file.clone(),
                disk: Some(rev),
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(Why::Failed(directory_read_error(error, &path).into())),
        }
    }

    fn fixed_step_names(&self) -> HashSet<FileId> {
        let mut names = HashSet::new();
        for step in &self.steps {
            match step {
                Step::Save { id, .. } | Step::Rewrite { id, .. } => {
                    names.insert(id.file());
                }
                Step::Create { file, .. }
                | Step::Replace { file, .. }
                | Step::Expect { file, .. }
                | Step::Trash { file, .. } => {
                    names.insert(file.clone());
                }
                Step::Move { file, to, .. } => {
                    names.insert(file.clone());
                    names.insert(to.clone());
                }
                Step::Unique { .. } => {}
            }
        }
        names
    }

    fn trash_id(&self, file: &FileId) -> FileId {
        let rel = file.as_str();
        let config = self.store.graph.current_config();
        let path = Path::new(rel);
        let in_pages = tine_config::layout::contains(&config.pages_dir, rel);
        let in_journals = tine_config::layout::contains(&config.journals_dir, rel);
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let kind = if (in_pages || in_journals) && tine_core::model::is_sync_conflict(stem) {
            "conflicts"
        } else if in_pages {
            "pages"
        } else if in_journals {
            "journals"
        } else if rel.starts_with("assets/") {
            "assets"
        } else {
            "other"
        };
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
        FileId::from(format!(
            "logseq/.tine-trash/{kind}/{}",
            tine_files::atomic_file::prefixed_name(&format!("{}__", trash_stamp()), name)
        ))
    }

    /// Stage the pre-resolution bytes of a marker-bearing page in conflict
    /// trash (no-replace, fsync'd) before a `SaveBase::ResolvingMarkers`
    /// replaces them. A crash after this point leaves the old file plus its
    /// copy, or the resolved file plus the copy: never a lost side.
    pub(crate) fn stage_marker_file(&self, file: &FileId, old: &[u8]) -> Result<FileId, Why> {
        let name = Path::new(file.as_str())
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file");
        let id = FileId::from(format!(
            "logseq/.tine-trash/conflicts/{}",
            tine_files::atomic_file::prefixed_name(&format!("{}__markers__", trash_stamp()), name)
        ));
        self.write_trash_copy(&id, old)?;
        #[cfg(feature = "test-faults")]
        if fault(self.store, FaultPoint::AbortAfterMarkerStage) {
            std::process::abort();
        }
        Ok(id)
    }

    /// Write a byte-exact copy of retired bytes into graph trash. The copy is
    /// outside the live page area and uses the audited no-replace publication.
    fn write_trash_copy(&self, id: &FileId, old: &[u8]) -> Result<PathBuf, Why> {
        let path = self.path(id)?;
        self.store
            .create_folder_of(&path)
            .map_err(|error| failed_trash_dir(error, path.parent().unwrap_or(&path)))?;
        atomic_write_new(&path, old).map_err(failed)?;
        Ok(path.into_path())
    }

    fn fault_collision(&self, path: &Path) {
        if fault(self.store, FaultPoint::NoReplaceCollision) {
            // Simulate an external writer at the requested spelling, which
            // can be an alias of the checked spelling on a folding volume.
            let _ = tine_files::atomic_file::atomic_write_new(path, b"external collision");
        }
    }

    fn fault_mid_step(&self, index: usize) -> Result<(), Why> {
        if fault(self.store, FaultPoint::MidStepIo)
            || fault(self.store, FaultPoint::MidStepIoAt(index))
        {
            Err(failed(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "injected mid-step I/O error",
            )))
        } else {
            Ok(())
        }
    }

    fn arm_directory_sync_fault(&self) {
        #[cfg(all(feature = "test-faults", unix))]
        if fault(self.store, FaultPoint::DirectorySyncIo) {
            tine_files::directory_durability::fail_next_sync();
        }
    }

    fn apply(
        &self,
        index: usize,
        step: &mut Step,
        plan: &Prepared,
        undo: &mut Undo,
        temps: &mut Vec<WriteTarget>,
        fixed_names: &HashSet<FileId>,
    ) -> Result<StepResult, Why> {
        let src = self.path(&plan.src)?;
        let unique_info = match &*step {
            Step::Unique {
                area, stem, ext, ..
            } => Some((*area, stem.clone(), ext.clone())),
            _ => None,
        };
        match step {
            Step::Expect { .. } => {
                self.verify(&plan.src, plan.old.as_deref(), index)?;
                Ok(StepResult::Unchanged {
                    file: plan.src.clone(),
                    rev: FileRev::from_bytes(plan.old.as_deref().expect("guard baseline")),
                })
            }
            Step::Save { .. } | Step::Rewrite { .. } => unreachable!("{PLAN_ONLY}"),
            Step::Replace { .. } => {
                let new = plan.new.as_ref().expect("prepared write");
                let old = plan.old.as_deref();
                self.verify(&plan.src, old, index)?;
                if old == Some(new.as_slice()) {
                    // Equal bytes are reported as a success, so make them durable
                    // first: they may be another program's unsynced write.
                    tine_files::atomic_file::sync_existing(&src).map_err(failed)?;
                    return Ok(StepResult::Unchanged {
                        file: plan.src.clone(),
                        rev: FileRev::from_bytes(new),
                    });
                }
                self.store.create_folder_of(&src).map_err(failed)?;
                undo.new = Some(Expected::Bytes(new.clone()));
                if old.is_none() {
                    self.fault_collision(&src);
                }
                self.arm_directory_sync_fault();
                let result = if let Some(old) = old {
                    let changed = |_| {
                        io::Error::new(
                            io::ErrorKind::AlreadyExists,
                            "source changed after temp sync",
                        )
                    };
                    replace_if(
                        &src,
                        new,
                        old,
                        || {
                            if fault(self.store, FaultPoint::AfterTempSync) {
                                atomic_write(&src, b"external after temp sync")?;
                            }
                            Ok(())
                        },
                        changed,
                    )
                } else {
                    atomic_write_new(&src, new)
                };
                if let Err(error) = result {
                    if tine_files::directory_durability::is_directory_sync_failure(&error) {
                        undo.created = true;
                    }
                    return Err(collision(&plan.src, error, &src));
                }
                undo.created = true;
                self.fault_mid_step(index)?;
                Ok(StepResult::Written {
                    file: plan.src.clone(),
                    rev: FileRev::from_bytes(new),
                })
            }
            Step::Create { content, .. } | Step::Unique { content, .. } => {
                let unique = unique_info.is_some();
                let (area, stem, ext) =
                    unique_info.unwrap_or((Area::Assets, String::new(), String::new()));
                for attempt in 0usize.. {
                    let file = if unique {
                        let rel = if attempt == 0 {
                            format!("{stem}{ext}")
                        } else {
                            tine_files::atomic_file::marked_name(
                                &stem,
                                &format!("_{attempt}"),
                                &ext,
                            )
                        };
                        self.store
                            .file_id(area, &rel)
                            .map_err(|_| Why::Refused(Refusal::InvalidTarget(rel)))?
                    } else {
                        plan.src.clone()
                    };
                    if unique && fixed_names.contains(&file) {
                        return Err(Why::Refused(Refusal::RepeatedFile(file)));
                    }
                    if unique {
                        self.twin(&file, None, false)?;
                    }
                    let mut path = self.path(&file)?;
                    self.store.create_folder_of(&path).map_err(failed)?;
                    let expected = match content {
                        Content::Bytes(bytes) => Expected::Bytes(bytes.clone()),
                        Content::Stream { source, max_bytes } => {
                            source.seek(SeekFrom::Start(0)).map_err(failed)?;
                            let stage =
                                path.with_file_name(tine_files::atomic_file::fixed_temp_name(
                                    tine_files::atomic_file::FixedTempKind::Tx,
                                    &trash_stamp(),
                                ));
                            let stage = self.store.write_target(&file, &stage).map_err(failed)?;
                            if let Err(error) = atomic_copy_file_new(source, &stage, *max_bytes) {
                                if tine_files::directory_durability::is_directory_sync_failure(
                                    &error,
                                ) {
                                    let _ = remove_graph_file(&stage);
                                }
                                return Err(failed(error));
                            }
                            temps.push(stage.clone());
                            path = self.store.write_target(&file, &path).map_err(failed)?;
                            Expected::File(stage.into_path())
                        }
                    };
                    undo.src = file.clone();
                    undo.new = Some(expected);
                    self.fault_collision(&path);
                    self.arm_directory_sync_fault();
                    let result = match undo.new.as_ref().unwrap() {
                        Expected::Bytes(bytes) => atomic_write_new(&path, bytes),
                        Expected::File(stage) => atomic_copy_new(stage, &path),
                    };
                    match result {
                        Ok(()) => {
                            undo.created = true;
                            self.fault_mid_step(index)?;
                            let rev = match undo.new.as_ref().unwrap() {
                                Expected::Bytes(bytes) => FileRev::from_bytes(bytes),
                                Expected::File(stage) => {
                                    FileRev::from_file(stage).map_err(failed)?
                                }
                            };
                            undo.new_rev = Some(rev.clone());
                            if let Some(Expected::File(stage)) = undo.new.as_ref() {
                                if fault(self.store, FaultPoint::RemoveStreamStageAfterWrite) {
                                    fs::remove_file(stage).map_err(failed)?;
                                }
                            }
                            return Ok(StepResult::Written { file, rev });
                        }
                        Err(error) if unique && error.kind() == io::ErrorKind::AlreadyExists => {
                            continue
                        }
                        Err(error) => {
                            if tine_files::directory_durability::is_directory_sync_failure(&error) {
                                undo.created = true;
                            }
                            return Err(collision(&file, error, &path));
                        }
                    }
                }
                unreachable!()
            }
            Step::Move { .. } => self.apply_move(plan, undo, index),
            Step::Trash { .. } => {
                let old = plan.old.as_deref().expect("trash baseline");
                self.verify(&plan.src, Some(old), index)?;
                let trash_id = self.trash_id(&plan.src);
                let trash = self.path(&trash_id)?;
                self.store
                    .create_folder_of(&trash)
                    .map_err(|error| failed_trash_dir(error, trash.parent().unwrap_or(&trash)))?;
                undo.trash = Some(trash_id.clone());
                move_file_noreplace(&src, &trash).map_err(|e| collision(&plan.src, e, &src))?;
                undo.moved = true;
                sync_move_dirs(self.store, &src, &trash).map_err(failed)?;
                self.fault_mid_step(index)?;
                if fs::read(&trash).map_err(failed)? != old {
                    return Err(Why::Conflict {
                        file: plan.src.clone(),
                        disk: disk_rev(&trash),
                    });
                }
                Ok(StepResult::Trashed {
                    file: plan.src.clone(),
                    trashed: trash_id,
                })
            }
        }
    }

    fn undo<'b>(
        &self,
        record: &'b Undo,
        rollback: &mut Rollback,
        exact_copies: &mut Vec<(PathBuf, &'b Expected)>,
        old_copies: &mut Vec<(&'b Undo, FileId)>,
    ) {
        if matches!(record.kind, UndoKind::Expect) {
            return;
        }
        let spelling_move = record.dst.as_ref().is_some_and(|dst| {
            move_file::case_only(Path::new(record.src.as_str()), Path::new(dst.as_str()))
        });
        let live = match if spelling_move {
            self.spelled_path(&record.src)
        } else {
            self.path(&record.src).map(WriteTarget::into_path)
        } {
            Ok(path) => path,
            Err(error) => {
                rollback
                    .undo_failed
                    .push((record.src.clone(), io_helpers::unresolved_undo_path(&error)));
                return;
            }
        };
        if record.created {
            let (id, path) = match &record.dst {
                Some(dst) => match self.path(dst) {
                    Ok(path) => (dst, path.into_path()),
                    Err(error) => {
                        rollback
                            .undo_failed
                            .push((dst.clone(), io_helpers::unresolved_undo_path(&error)));
                        return;
                    }
                },
                None => (&record.src, live.clone()),
            };
            if fault(self.store, FaultPoint::UndoLiveWrite) {
                // Simulate an external writer as in `fault_collision`.
                if let Err(error) =
                    tine_files::atomic_file::atomic_write(&path, b"external during undo")
                {
                    rollback.undo_failed.push((id.clone(), error.into()));
                }
            }
            if fault(self.store, FaultPoint::UndoWithdrawalIo) {
                rollback.undo_failed.push((
                    id.clone(),
                    io::Error::new(io::ErrorKind::Other, "injected undo withdrawal error").into(),
                ));
                return;
            }
            // I-2 (C3 L07): the withdrawal below leaves no live name until the
            // old bytes are rewritten. Stage them in conflict trash first, as a
            // rewritten move does, so a crash or a failed rewrite (disk full) in
            // that window keeps them on disk; if they cannot be staged, withdraw
            // nothing and leave this transaction's bytes live.
            if let (UndoKind::Replace, None, Some(old)) = (&record.kind, &record.trash, &record.old)
            {
                match self.write_old_copy(id, old) {
                    Ok(copy) => old_copies.push((record, copy)),
                    Err(error) => {
                        rollback.undo_failed.push((id.clone(), error.into()));
                        return;
                    }
                }
            }
            let result = match record.new.as_ref().expect("undo expected") {
                Expected::Bytes(bytes) => self
                    .store
                    .graph
                    .transaction_withdraw_exact(id, &path, bytes, "tx-undo"),
                Expected::File(stage) => self
                    .store
                    .graph
                    .withdraw_file_to_conflict_if_matching_file(id, &path, stage, "tx-undo"),
            };
            #[cfg(feature = "test-faults")]
            if result.is_ok() && fault(self.store, FaultPoint::AbortAfterUndoWithdraw) {
                std::process::abort();
            }
            let withdrawn = result.is_ok();
            match result {
                Ok(Withdrawal::Exact(staged)) => {
                    exact_copies.push((staged, record.new.as_ref().expect("undo expected")));
                    if matches!(record.kind, UndoKind::Replace) {
                        if let Some(old) = &record.old {
                            if let Err(error) = self.restore_old_bytes(id, &path, old) {
                                rollback.undo_failed.push((id.clone(), error.into()));
                            }
                        }
                    }
                }
                Ok(Withdrawal::Missing) => {
                    if matches!(record.kind, UndoKind::Replace) {
                        if let Some(old) = &record.old {
                            if let Err(error) = self.restore_old_bytes(id, &path, old) {
                                rollback.undo_failed.push((id.clone(), error.into()));
                            }
                        }
                    }
                }
                // The old bytes of a replaced file are preserved once, by the
                // sweep in `commit` that compares every name with its baseline.
                Ok(Withdrawal::ExternalLive) => {
                    rollback.kept_external.push((id.clone(), None));
                }
                Ok(Withdrawal::ExternalRecovery(recovery)) => {
                    rollback.kept_external.push((
                        id.clone(),
                        Some(FileId::from(self.store.graph.rel_path(&recovery))),
                    ));
                }
                Err(error) => rollback.undo_failed.push((id.clone(), error.into())),
            }
            // A rename left nothing under the source name: put the baseline
            // back there. If a third party took that name, the sweep in
            // `commit` preserves the baseline in recovery.
            if withdrawn && matches!(record.kind, UndoKind::Rename) {
                if let Some(old) = &record.old {
                    if let Err(error) = self.restore_old_bytes(&record.src, &live, old) {
                        rollback
                            .undo_failed
                            .push((record.src.clone(), error.into()));
                    }
                }
            }
        }
        if record.moved {
            let trash_id = record.trash.as_ref().expect("moved trash");
            let trash = match self.path(trash_id) {
                Ok(path) => path,
                Err(error) => {
                    rollback
                        .undo_failed
                        .push((record.src.clone(), io_helpers::unresolved_undo_path(&error)));
                    return;
                }
            };
            if let Err(error) = self
                .store
                .write_target(&record.src, &live)
                .and_then(|live| move_file_noreplace(&trash, &live))
            {
                rollback
                    .undo_failed
                    .push((record.src.clone(), error.into()));
            } else {
                if let Err(error) = sync_move_dirs(self.store, &trash, &live) {
                    rollback
                        .undo_failed
                        .push((record.src.clone(), error.into()));
                }
            }
        }
    }

    fn restore_old_bytes(&self, file: &FileId, path: &Path, old: &[u8]) -> io::Result<()> {
        let path = self.store.write_target(file, path)?;
        atomic_write_new(&path, old)
    }

    fn preserve_old(&self, id: &FileId, bytes: &[u8], rollback: &mut Rollback) {
        if let Err(error) = self.write_old_copy(id, bytes) {
            rollback.undo_failed.push((id.clone(), error.into()));
        }
    }

    /// Write a file's pre-transaction bytes to a fresh `tx-old` conflict-trash
    /// copy and return its id.
    fn write_old_copy(&self, id: &FileId, bytes: &[u8]) -> io::Result<FileId> {
        let name = Path::new(id.as_str())
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file");
        let copy = FileId::from(format!(
            "logseq/.tine-trash/conflicts/{}",
            tine_files::atomic_file::prefixed_name(&format!("{}__tx-old__", trash_stamp()), name)
        ));
        let recovery = self.store.graph.root.join(copy.as_str());
        let recovery = self.store.own_target(&recovery)?;
        self.store.create_folder_of(&recovery)?;
        atomic_write_new(&recovery, bytes)?;
        Ok(copy)
    }

    /// Preflight reports the first refusal. Apply rechecks bytes before the
    /// change, including after a replacement's temp sync, then publishes.
    /// On crash the change is unapplied or applied. During replace or move
    /// undo the old name can be empty with its bytes in recovery. See
    /// [`Self::move_file`] for case-only moves.
    /// Failure attempts undo and reports remaining differences. Clean undo
    /// leaves the graph revision unchanged. A write can block without timeout,
    /// scan O(P) metadata and retain O(changed bytes) for undo.
    fn commit_non_page(mut self) -> TxOutcome {
        self.non_page = true;
        let store = self.store;
        let mut timing = crate::launch_diag::SaveTiming::start(self.steps.len());
        let outcome = self.commit_timed(&mut timing);
        store
            .graph
            .diag
            .save(timing, matches!(outcome, TxOutcome::Committed { .. }));
        outcome
    }

    /// The body of `commit`; `timing` splits the wait for reference
    /// publication and for the writer lock from the work itself.
    fn commit_timed(mut self, timing: &mut crate::launch_diag::SaveTiming) -> TxOutcome {
        self.await_reference_publication();
        timing.publication_waited();
        let writing = self.store.writing();
        timing.writer_acquired();
        let rev = || self.store.changes.rev();
        let names = match self.preflight_names(&writing) {
            Ok(names) => names,
            Err((step, why)) => {
                return TxOutcome::NotCommitted {
                    step,
                    why,
                    rollback: Rollback::default(),
                    publication_errors: Vec::new(),
                    graph_rev: rev(),
                }
            }
        };
        let pages = writing.pages(&names);
        let mut landing = writing.landing();
        let _guards = pages.lock();
        let plans = match self.prepare_steps(&writing) {
            Ok(plans) => plans,
            Err((step, why)) => {
                return TxOutcome::NotCommitted {
                    step,
                    why,
                    rollback: Rollback::default(),
                    publication_errors: Vec::new(),
                    graph_rev: rev(),
                }
            }
        };
        self.spelling_entries.borrow_mut().clear();
        let mut before = BTreeMap::new();
        for (plan, step) in plans.iter().zip(&self.steps) {
            if matches!(step, Step::Unique { .. } | Step::Expect { .. }) {
                continue;
            }
            before.insert(plan.src.as_str().to_owned(), plan.old.clone());
            if let Some(dst) = &plan.dst {
                before.insert(dst.as_str().to_owned(), None);
            }
        }
        let fixed_names = self.fixed_step_names();
        let mut steps = std::mem::take(&mut self.steps);
        let mut done = Vec::new();
        let mut results = Vec::new();
        let mut temps = Vec::new();
        let mut failure = None;
        for index in 0..steps.len() {
            let plan = &plans[index];
            let kind = match &steps[index] {
                Step::Save { .. } | Step::Rewrite { .. } => unreachable!("{PLAN_ONLY}"),
                Step::Replace { .. } => UndoKind::Replace,
                Step::Expect { .. } => UndoKind::Expect,
                Step::Create { .. } | Step::Unique { .. } => UndoKind::Create,
                Step::Move { .. } => UndoKind::Move,
                Step::Trash { .. } => UndoKind::Trash,
            };
            let mut undo = Undo {
                kind,
                src: plan.src.clone(),
                dst: plan.dst.clone(),
                trash: None,
                old: plan.old.clone(),
                new: None,
                new_rev: None,
                created: false,
                moved: false,
            };
            match self.apply(
                index,
                &mut steps[index],
                plan,
                &mut undo,
                &mut temps,
                &fixed_names,
            ) {
                Ok(result) => {
                    results.push(result);
                    if !matches!(steps[index], Step::Expect { .. }) {
                        done.push(undo);
                    }
                    if fault(self.store, FaultPoint::AbortAfterStep(index)) {
                        std::process::abort();
                    }
                }
                Err(why) => {
                    if !matches!(steps[index], Step::Expect { .. }) {
                        done.push(undo);
                    }
                    failure = Some((index, why));
                    break;
                }
            }
        }
        let mut rollback = Rollback::default();
        let mut exact_copies = Vec::new();
        let mut old_copies = Vec::new();
        // Files whose old bytes stay in an undo's staged copy need no second one.
        let mut kept_old = Vec::new();
        if failure.is_some() {
            for undo in done.iter().rev() {
                self.undo(undo, &mut rollback, &mut exact_copies, &mut old_copies);
            }
            // A rewritten move copies the old bytes to trash before replacing
            // the destination. Withdraw that copy only after undo has restored
            // the source; leave it recoverable if restoration was incomplete.
            // A marker resolution's staged copy and undo's own old-byte copy
            // (both `UndoKind::Replace`) are withdrawn under the same rule.
            let staged = done
                .iter()
                .filter(|record| {
                    matches!(record.kind, UndoKind::Rename | UndoKind::Replace) && !record.moved
                })
                .filter_map(|record| Some((record, record.trash.clone()?)))
                .chain(old_copies);
            for (record, trash_id) in staged {
                let trash_id = &trash_id;
                let Some(old) = &record.old else {
                    continue;
                };
                let result = (|| -> io::Result<()> {
                    let live = self
                        .path(&record.src)
                        .map_err(|error| io::Error::other(format!("{error:?}")))?;
                    let trash = self
                        .path(trash_id)
                        .map_err(|error| io::Error::other(format!("{error:?}")))?;
                    if matches!(record.kind, UndoKind::Replace) && fs::read(&live)? != *old {
                        // The original is not back at its name (an external
                        // writer raced the resolution), so this copy may be the
                        // only one left: keep it, recoverable in trash.
                        return Ok(());
                    }
                    if fs::read(&live)? != *old || fs::read(&trash)? != *old {
                        return Err(io::Error::new(
                            io::ErrorKind::AlreadyExists,
                            "move bytes changed during undo",
                        ));
                    }
                    crate::model::remove_graph_file(&trash)?;
                    tine_files::directory_durability::sync_directory_entry(
                        trash.parent().expect("trash parent"),
                    )
                })();
                if let Err(error) = result {
                    rollback.undo_failed.push((trash_id.clone(), error.into()));
                }
                if self.path(trash_id).is_ok_and(|trash| trash.exists()) {
                    kept_old.push(record.src.clone());
                }
            }
        }
        for undo in &done {
            before.entry(undo.src.as_str().into()).or_insert(None);
            if let Some(dst) = &undo.dst {
                if !before.contains_key(dst.as_str()) {
                    before.insert(dst.as_str().into(), None);
                }
            }
        }
        self.spelling_entries.borrow_mut().clear();
        let publication::FilePublication {
            spelling_moves,
            publication_errors,
        } = self.publish_final_files(
            &plans,
            &done,
            &before,
            failure.is_some(),
            &mut rollback,
            &kept_old,
            &mut landing,
        );
        let (published_rev, change) = landing.publish(false);
        // A clean rollback needs no second copy of bytes written by this
        // transaction. Keep every staged inode if recovery failed or an
        // external writer won; otherwise verify the entire named baseline
        // before discarding transaction-owned copies from conflict trash.
        if failure.is_some()
            && rollback.undo_failed.is_empty()
            && rollback.kept_external.is_empty()
            && before.iter().all(|(name, expected)| {
                let id = FileId::from(name.clone());
                let spelling_move = spelling_moves.contains(&id);
                let Ok(mut path) = (if spelling_move {
                    self.spelled_path(&id)
                } else {
                    self.path(&id).map(WriteTarget::into_path)
                }) else {
                    return false;
                };
                if spelling_move {
                    match self.listed_path(&path) {
                        Ok(Some(actual)) => path = actual,
                        Ok(None) => return expected.is_none(),
                        Err(_) => return false,
                    }
                }
                match fs::read(path) {
                    Ok(bytes) => expected.as_ref() == Some(&bytes),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => expected.is_none(),
                    Err(_) => false,
                }
            })
        {
            for (copy, expected) in exact_copies {
                let valid = self
                    .path(&FileId::from(self.store.graph.rel_path(&copy)))
                    .is_ok()
                    && match expected {
                        Expected::Bytes(bytes) => {
                            fs::read(&copy).is_ok_and(|found| found == *bytes)
                        }
                        Expected::File(stage) => fs::read(&copy)
                            .and_then(|found| fs::read(stage).map(|wanted| found == wanted))
                            .unwrap_or(false),
                    };
                if valid {
                    let _ = fs::remove_file(copy);
                }
            }
        }
        for temp in temps {
            let _ = remove_graph_file(&temp);
        }
        match failure {
            Some((step, why)) => TxOutcome::NotCommitted {
                step,
                why,
                rollback,
                publication_errors,
                graph_rev: published_rev,
            },
            None if !publication_errors.is_empty() => TxOutcome::PublicationIncomplete {
                steps: results,
                files: publication_errors,
                graph_rev: published_rev,
            },
            None => TxOutcome::Committed {
                steps: results,
                change,
                graph_rev: published_rev,
            },
        }
    }
}

#[cfg(test)]
mod day_index_tests {
    //! Day listing before the first view, including the private engine commit.
    use super::*;
    use crate::model::{
        entry_identity::{LISTINGS, SAME_FILE_CALLS},
        GRAPH_PREAMBLE_READS,
    };
    use crate::{model::GRAPH_LIST_CALLS, Day};
    use std::time::{Duration, SystemTime};
    use tine_files::path_identity::CANONICALIZATIONS;

    const DAY: Day = Day(20261214);
    const DATE: &str = "pages/2026_12_14.md";
    const PROPOSAL: &str = "journals/2026_12_14.md";
    const PAUSE: &str = ".tine-test-pause-load";

    fn write(path: &Path, bytes: &[u8]) {
        fs::write(path, bytes).unwrap();
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(3600))
            .unwrap();
    }

    fn paused() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["pages", "journals"] {
            fs::create_dir(dir.path().join(folder)).unwrap();
        }
        write(&dir.path().join(PAUSE), b"");
        write(&dir.path().join("pages/A.md"), b"- before\n");
        let store = Store::open(dir.path(), Default::default()).unwrap().0;
        store.watch.stop_background_for_test();
        (dir, store)
    }

    fn check(store: &Store, winner: Option<&str>) {
        assert_eq!(
            store.journal_id(DAY, false).as_str(),
            winner.unwrap_or(PROPOSAL)
        );
        assert_eq!(
            store.journal_days(),
            winner.map(|_| DAY).into_iter().collect::<Vec<_>>()
        );
    }

    #[derive(Clone, Copy, Debug)]
    enum Source {
        Engine,
        Watcher,
        Holder,
        Observation,
    }

    impl Source {
        fn publish(self, store: &Store, name: &str, bytes: Option<&[u8]>, walks: usize) {
            let path = store.graph.root.join(name);
            let id = FileId::from(name.to_owned());
            if matches!(self, Self::Engine) && !path.exists() {
                // Separate the create guard's cold twin discovery from the publication walk.
                let entry = store.graph.entry_for_path_in(&path, Some("")).unwrap();
                assert!(store.graph.find_entry(&entry.name, entry.kind).is_none());
            }
            GRAPH_LIST_CALLS.with(|calls| calls.set(0));
            match self {
                Self::Engine => {
                    let mut plan = store.page_plan(Some(crate::EditKind::ReplacePage));
                    match (FileRev::from_file(&path), bytes) {
                        (Ok(rev), Some(text)) => {
                            // Page replacement is admitted only for a host plan.
                            plan.for_host = true;
                            plan.replace_page_bytes(&PageId::from(name), rev, text.to_vec())
                        }
                        (Err(err), Some(text)) if err.kind() == io::ErrorKind::NotFound => {
                            plan.create(&id, Content::Bytes(text.to_vec()))
                        }
                        (Ok(rev), None) => plan.trash(&id, rev, TrashIf::Any),
                        (Err(err), _) => panic!("{err:?}"),
                    };
                    let result = plan.commit_timed(&mut crate::launch_diag::SaveTiming::start(1));
                    assert!(matches!(result, TxOutcome::Committed { .. }), "{result:?}");
                }
                Self::Watcher => {
                    let _writing = store.writing();
                    match bytes {
                        Some(text) => write(&path, text),
                        None => fs::remove_file(&path).unwrap(),
                    }
                    store.watch.reconcile_raced(&[path].into_iter().collect());
                }
                Self::Holder | Self::Observation => {
                    let writing = store.writing();
                    store.graph.held.spellings().spell(name, name);
                    writing.hold_current(name.into());
                    match bytes {
                        Some(text) => write(&path, text),
                        None => fs::remove_file(&path).unwrap(),
                    }
                    let rev = writing
                        .land_held(
                            name,
                            id,
                            bytes.map(Arc::from),
                            (matches!(self, Self::Holder) && bytes.is_none()).then_some(None),
                            None,
                            None,
                        )
                        .unwrap();
                    assert_eq!(rev, bytes.map(FileRev::from_bytes));
                }
            }
            if matches!(self, Self::Observation) {
                check(store, None);
            }
            assert_eq!(
                GRAPH_LIST_CALLS.with(|calls| calls.get()),
                walks,
                "{self:?} {name} {bytes:?}"
            );
            assert!(store.first_view_pending());
        }
    }

    #[test]
    fn day_listing_before_ready() {
        for source in [Source::Engine, Source::Watcher, Source::Holder] {
            for (name, text, winner, remove) in [
                ("pages/A.md", "- edited\n", None, false),
                ("pages/Ordinary.md", "- new\n", None, false),
                (DATE, "- notes\n", Some(DATE), false),
                (DATE, "title:: Ordinary\n\n- notes\n", None, false),
                (DATE, "- notes\n", Some(DATE), true),
                (
                    "pages/Held.md",
                    "title:: 2026-12-14\n\n- notes\n",
                    Some("pages/Held.md"),
                    false,
                ),
            ] {
                if name == "pages/Held.md" && !matches!(source, Source::Holder) {
                    continue;
                }
                let (dir, store) = paused();
                let walks = usize::from(name == DATE || winner.is_some());
                source.publish(&store, name, Some(text.as_bytes()), walks);
                check(&store, winner);
                if matches!(source, Source::Holder) {
                    source.publish(&store, name, Some(text.as_bytes()), walks);
                    check(&store, winner);
                }
                if remove {
                    source.publish(&store, name, None, 1);
                    check(&store, None);
                }
                fs::remove_file(dir.path().join(PAUSE)).unwrap();
                assert!(store.whole_graph().is_ok());
                check(&store, if remove { None } else { winner });
                store.close();
            }
        }
    }

    #[test]
    fn day_listing_before_ready_withdraws_held_winner() {
        let name = "pages/Held.md";
        for next in [
            Some("title:: Ordinary\n\n- notes\n"),
            Some("- notes\n"),
            Some("title:: Another name\n\n- notes\n"),
            None,
        ] {
            let (dir, store) = paused();
            Source::Holder.publish(&store, name, Some(b"title:: 2026-12-14\n\n- notes\n"), 1);
            check(&store, Some(name));
            GRAPH_PREAMBLE_READS.set(0);
            Source::Observation.publish(&store, name, next.map(str::as_bytes), 1);
            assert_eq!(GRAPH_PREAMBLE_READS.get(), 0);
            assert!(store
                .admit_journal_proposal(DAY, &PageId::from(PROPOSAL))
                .unwrap()
                .is_some());
            fs::remove_file(dir.path().join(PAUSE)).unwrap();
            assert!(store.whole_graph().is_ok());
            check(&store, None);
            store.close();
        }
    }

    #[test]
    fn day_listing_before_ready_unrelated_batch() {
        let (_dir, store) = paused();
        Source::Holder.publish(&store, "pages/Held.md", Some(b"- held\n"), 0);
        let counters = [
            &CANONICALIZATIONS,
            &LISTINGS,
            &SAME_FILE_CALLS,
            &GRAPH_PREAMBLE_READS,
            &GRAPH_LIST_CALLS,
        ];
        for count in [1, 8] {
            let paths = (0..count)
                .map(|i| {
                    let path = store.graph.root.join(format!("pages/other{count}-{i}.md"));
                    write(&path, b"- other\n");
                    path
                })
                .collect();
            let _writing = store.writing();
            for counter in counters {
                counter.set(0);
            }
            store.watch.reconcile_raced(&paths);
            // One root/parent pair per pass for held identity. The rest
            // belongs to the watcher's file checks, ten per path.
            assert_eq!(
                counters.map(|counter| counter.get()),
                [10 * count + 2, 0, 0, 0, 0],
                "{count}"
            );
        }
        // Isolate deferral from reconciliation, including a folded leaf
        // collision whose identity the watcher already settled.
        {
            let _writing = store.writing();
            let files = ["pages/held.md", "pages/elsewhere.md"].map(|name| {
                (
                    FileId::from(name.to_owned()),
                    crate::ChangeKind::Removed,
                    None,
                )
            });
            for counter in counters {
                counter.set(0);
            }
            store.changes.defer_publication(
                crate::Origin::External,
                files.into(),
                Default::default(),
                None,
            );
            assert_eq!(counters.map(|counter| counter.get()), [0; 5]);
        }
        store.close();
    }

    #[test]
    fn day_listing_miss_does_not_admit_a_second_file() {
        let (dir, store) = paused();
        let id = PageId::from(PROPOSAL);
        let proposal = store.admit_journal_proposal(DAY, &id).unwrap().unwrap();
        write(&dir.path().join(DATE), b"- outside\n");
        check(&store, None);
        assert!(store.admit_journal_proposal(DAY, &id).unwrap().is_none());
        assert_eq!(
            store.check_journal_create(&proposal, &id).unwrap(),
            Some(PageId::from(DATE))
        );
        assert!(store.first_view_pending());
        assert_eq!(
            fs::read_dir(dir.path().join("journals")).unwrap().count(),
            0
        );
        store.close();
    }

    #[test]
    fn day_listing_removal_of_a_released_title_day() {
        for source in [Source::Watcher, Source::Engine] {
            let (dir, store) = paused();
            let name = "pages/Held.md";
            Source::Holder.publish(&store, name, Some(b"title:: 2026-12-14\n\n- notes\n"), 1);
            store.writing().release_hold(name);
            check(&store, Some(name));
            // Neither the folder nor the stem identifies this removed winner.
            source.publish(&store, name, None, 1);
            check(&store, None);
            fs::remove_file(dir.path().join(PAUSE)).unwrap();
            assert!(store.whole_graph().is_ok());
            check(&store, None);
            store.close();
        }
    }
}

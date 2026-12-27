//! Narrow store boundary for `tine-pagehost`.
//!
//! Keeps graph storage internals (`Graph`, `WatchHandle`, `ReadSnapshot`,
//! `PagePlan` internals) private to `tine-store` while offering the page host
//! one semantic surface: write sections, ownership transitions, page locks,
//! spelling resolution, creation/admission guards, and OS metadata stamps.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tine_config::Config;
use tine_files::storage_diag::StorageCounters;
use tine_names::{Day, PageId};

use crate::root_binding::BoundDirectory;
use crate::{GraphRev, Store, StoreError};

#[cfg(not(target_arch = "wasm32"))]
pub use crate::store::restore::RestoreSession;
pub use crate::{
    model::entry_identity::{Identity as EntryIdentity, Spellings},
    model::read_back::{read_back, Written},
    model::read_parse_open_file,
    model::write_target::WriteTarget,
    store::page_read::DayProposal,
    store::writing::{NoSection, Writing},
    watch::{directory_identity, mark_observer_thread, Stamp, OBSERVED_WAIT},
};

/// Snapshot of the view and effective config that planned a `HostOp`.
#[derive(Clone, Debug)]
pub struct HostView(pub(crate) Option<(GraphRev, Arc<Config>)>);

impl HostView {
    /// No planning context: a commit that expects it is always admitted.
    pub fn unplanned() -> Self {
        Self(None)
    }

    /// Move the expected graph revision to `rev`; nothing when unplanned.
    pub fn advance(&mut self, rev: GraphRev) {
        if let Some((view, _)) = &mut self.0 {
            *view = rev;
        }
    }
}

/// Borrowed host-facing facade over a [`Store`].
pub struct HostStore<'a>(pub(crate) &'a Store);

impl Store {
    /// Borrow the store's narrow host boundary.
    pub fn host_seam(&self) -> HostStore<'_> {
        HostStore(self)
    }
}

impl HostStore<'_> {
    /// Launch attachments for the host's physical adapter: the bound root and
    /// shared storage diagnostics counters.
    pub fn launch_parts(&self) -> (BoundDirectory, Arc<StorageCounters>) {
        let g = &self.0.graph;
        (g.bound_directory(), g.storage_diag.clone())
    }

    /// Take what interrupted saves left, as noticed during open, using `known` bytes
    /// per path. A save's unpublished file only when `owned`: it could be a running
    /// Tine's.
    pub fn sweep_launch_displaced<'b>(&self, owned: bool, known: &dyn Fn(&Path) -> Vec<&'b [u8]>) {
        let displaced = self.0.graph.launch_displaced.0.lock().unwrap().take();
        for (entry, kind) in displaced.into_iter().flatten() {
            let ok = |dir| self.0.graph.ensure_write_target(dir).is_ok();
            let name = entry.file_name().and_then(|name| name.to_str());
            let left = name.and_then(tine_files::atomic_file::interrupted_save);
            let taken = left.is_some_and(|(_, displaced)| owned || displaced);
            if taken && entry.parent().is_some_and(ok) {
                let _ = tine_files::atomic_file::keep_displaced(&entry, kind, known);
            }
        }
    }

    /// Per-page path lock shared with transactions and the watcher.
    pub fn page_lock(&self, page: &PageId) -> Arc<Mutex<()>> {
        self.0
            .graph
            .page_lock(&self.0.graph.root.join(page.as_str()))
    }

    /// Identify which registered key (if any) a page path refers to on disk.
    pub fn identify_page(
        &self,
        page: &PageId,
        registered: &dyn Fn(&str) -> Vec<(String, String)>,
    ) -> EntryIdentity {
        self.0
            .graph
            .identify(&self.0.graph.root.join(page.as_str()), registered)
    }

    /// Whether `page` is an eligible page location inside the bound graph.
    pub fn valid_page_spot(&self, page: &PageId) -> bool {
        self.0.page_spot(page).is_ok()
    }

    /// Current disk spelling of `page` on a case-folding volume, if it differs.
    pub fn disk_spelling(&self, page: &PageId) -> Option<PageId> {
        self.0.disk_spelling(page)
    }

    /// Admit a vacant journal proposal for `day` at `page` under the writer, or else
    /// name the files that hold the day now, the day's page first.
    pub fn admit_journal_proposal(
        &self,
        day: Day,
        page: &PageId,
    ) -> Result<Result<DayProposal, Vec<PageId>>, StoreError> {
        use crate::store::page_read::{DayDepth, DayPath};
        let files = self.0.day_files(day)?;
        Ok(match self.0.journal_day_path(day, DayDepth::Claim)? {
            DayPath::Proposed(path) if path == *page && files.is_empty() => {
                Ok(DayProposal { day, path })
            }
            _ => Err(files),
        })
    }

    /// Whether `walked` and `graph` revisions plus `config` still match the live store.
    pub fn matches_view(&self, walked: GraphRev, graph: GraphRev, config: &Arc<Config>) -> bool {
        walked == graph && Arc::ptr_eq(config, &self.0.config().config)
    }

    /// Whether no publication or config change has moved the store past `view`.
    pub fn view_current(&self, view: &HostView) -> bool {
        self.0.view_current(&view.0)
    }

    /// Whether `bytes` for `page` are read-only under the store's current config.
    pub fn page_bytes_read_only(&self, page: &PageId, bytes: &[u8]) -> bool {
        crate::WholeGraph::page_bytes_read_only(&self.0.config(), Path::new(page.as_str()), bytes)
    }
}

/// Resolve a host custody payload under `root` (`.recycle/<leaf>`, legacy
/// `<bucket>/<leaf>`, or pre-upgrade bare `<leaf>`).
pub fn host_trash_path(root: &Path, payload: &str) -> Option<PathBuf> {
    crate::model::host_trash_path(root, payload)
}

/// Format a prefixed trash payload leaf for graph-relative `rel`.
pub fn trash_payload(rel: &str, prefix: &str) -> String {
    crate::model::trash_payload(rel, prefix)
}

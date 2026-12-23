use crate::EditKind;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use tine_names::rename::RenameMap;
use tine_names::{FileId, PageId};

/// A page's new content in a [`HostOp`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The page's file holds these bytes (created when it had none).
    Write(Arc<[u8]>),
    /// The page's file is removed.
    Delete,
}

/// The page content a [`HostOp`] was planned from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expected {
    /// The page's file held these bytes.
    Bytes(Arc<[u8]>),
    /// The page had no file.
    Absent,
}

/// One feature write (DESIGN §3.1).
#[derive(Clone, Debug)]
pub struct HostOp {
    /// Use distinct entries for an absent case-only target on a sensitive volume.
    pub separate_case_entries: bool,
    /// Host keys of pages a window holds input for that the host never took:
    /// the operation refuses to write their entries, wherever they are spelled.
    pub unsent: BTreeSet<String>,
    /// Every page's effect, with the content it was computed from.
    pub pages: Vec<(PageId, Effect, Expected)>,
    /// The edit kinds recorded for its pages (OG-RULES Rule 8).
    pub kinds: Vec<EditKind>,
    /// The writer's contract for unsaved input on its pages.
    pub policy: Input,
    /// Each `(receiver, source)`: the receiver's new bytes took the
    /// source's, which the operation deletes; its writes publish in a
    /// rename's order (the receivers, then the other pages, then the
    /// sources' deletions). No page is in two moves (S2: a namespace rename
    /// moves every page of the namespace in one operation).
    pub moves: Vec<(PageId, PageId)>,
    /// In-memory publication receipts, recorded at the guarded live rename,
    /// before any later host action. Kept by admitted work even if its caller
    /// times out. Only publications of this operation's bytes at its version
    /// or later produce receipts. Admission refuses a path already in this
    /// set under the same driver state that records publication, so a stale
    /// retry must replan rather than publish that path again.
    pub publications: Option<Arc<Mutex<BTreeSet<PageId>>>>,
    /// Transaction creation preconditions: page, optional DTO name, optional
    /// move source. In-memory admission metadata; no persisted format changes.
    /// Hand-built operations use an empty vector and the raw-create checks.
    pub(crate) creation_checks: Vec<(PageId, Option<String>, Option<tine_names::FileId>)>,
    /// The new file and selected ordinal, guarded by the calendar's creation check.
    pub journal_create: Option<(PageId, tine_names::Day)>,
    /// The planner's view (`Transaction::expect_view`, B2): admitted only
    /// while no publication or config delivery has happened since, else the
    /// feature replans (in-scope scenario: a sync service or an external
    /// editor changed a page or `config.edn` since the plan). In memory only.
    pub(crate) view: tine_store::host_seam::HostView,
    /// What the planner knows of each page it serialized (`PagePlan::plan`
    /// of a `save_page` step), in `pages` order. The host never reads it:
    /// a writer that checks what its bytes mean takes it before `apply`
    /// instead of parsing them again (PRINCIPLES 3). Hand-built operations
    /// leave it empty. Memory only.
    pub saved: Vec<(PageId, Saved)>,
    /// The names a rename changes in its linking pages. In memory only.
    pub(crate) renames: Option<Arc<RenameMap>>,
}

impl HostOp {
    /// Snapshot of the view and effective config that planned this operation.
    pub fn view(&self) -> tine_store::host_seam::HostView {
        self.view.clone()
    }

    /// Advance this operation's expected graph revision after a spelling step.
    pub fn advance_view(&mut self, rev: crate::GraphRev) {
        self.view.advance(rev);
    }

    /// This rename's rewrite of the links in a linking page's bytes, for a
    /// text its plan did not read; `None` for no rename. The rewrite passes
    /// the checks of a planned one, and answers `None` where that is refused.
    /// `held` are the pages the host holds, and whether each has a text: the
    /// published names can still miss one that was just made, or have one
    /// that is gone. A link to a page that exists now stays
    /// ([`RenameMap::settle`]). O(pages + page bytes), no I/O.
    pub fn relinker(
        &self,
        store: &Arc<crate::Store>,
    ) -> Option<
        impl Fn(&PageId, &[u8], &BTreeMap<String, bool>) -> Option<Arc<[u8]>> + Send + Sync + 'static,
    > {
        let (map, store) = (self.renames.clone()?, Arc::downgrade(store));
        Some(
            move |page: &PageId, bytes: &[u8], held: &BTreeMap<String, bool>| {
                let (store, file) = (store.upgrade()?, page.file());
                let door = store.write_door();
                let mut now = door.published_pages()?;
                now.retain(|(_, path)| held.get(path.as_str()) != Some(&false));
                let named = |path: &str| door.page_entry(&FileId::from(path.to_owned()), Some(""));
                for path in held.iter().filter_map(|(path, text)| text.then_some(path)) {
                    now.extend(named(path).map(|entry| (entry.name, path.clone())));
                }
                let mut map = (*map).clone();
                map.settle(&now);
                let path = std::path::Path::new(page.as_str());
                let (new, _) = super::validation::rewrite(bytes, path, &map).ok()?;
                let pages_dir = &store.config().pages_dir;
                super::preflight::rewritten(&file, bytes, &new, &map, pages_dir, false).ok()?;
                Some(new.into())
            },
        )
    }

    /// Planned creation preconditions for `page`, if any.
    pub fn creation_check(
        &self,
        page: &PageId,
    ) -> Option<(Option<&str>, Option<&tine_names::FileId>)> {
        self.creation_checks
            .iter()
            .find(|(id, ..)| id == page)
            .map(|(_, name, source)| (name.as_deref(), source.as_ref()))
    }

    /// Drop creation preconditions for pages that moved out of the plan.
    pub fn retain_creation_checks(&mut self, mut keep: impl FnMut(&PageId) -> bool) {
        self.creation_checks.retain(|(page, ..)| keep(page));
    }
}

/// One page a plan serialized: the name and kind its new bytes give it, and
/// the Document those bytes parse to (the serializer's own round-trip parse,
/// `Graph::prepare_page_content`), with the runtime ids of the plan's blocks.
#[derive(Clone, Debug)]
pub struct Saved {
    /// The page's name from its new bytes (`title::`, else its file name).
    pub name: String,
    /// Page or journal.
    pub kind: tine_names::PageKind,
    /// The new bytes' parse.
    pub document: tine_text::doc::Document,
}

/// A host operation's policy for unsaved input on its pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// Save input before planning, then recheck it at admission.
    /// A page whose save cannot complete (conflict, persistent save error)
    /// is returned, as today's stuck pages are.
    Flush,
    /// Refuse a touched page with unsaved input (today's message).
    Refuse,
}

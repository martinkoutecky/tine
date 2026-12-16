use crate::EditKind;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use tine_names::PageId;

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

/// Held input used to select an operation's write set. Admission checks the
/// entire set again, including pages excluded because their input was unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostInputs(
    pub(crate) u64,
    pub(crate) BTreeMap<String, (PageId, Option<Arc<[u8]>>, u64, bool)>,
);

impl HostInputs {
    /// Each held page's current spelling, buffer and saved-input status.
    pub fn pages(&self) -> impl Iterator<Item = (&PageId, Option<&[u8]>, bool)> {
        self.1
            .values()
            .map(|(id, text, _, clean)| (id, text.as_deref(), *clean))
    }
}

/// One feature write (DESIGN §3.1).
#[derive(Clone, Debug)]
pub struct HostOp {
    /// Use distinct entries for an absent case-only target on a sensitive volume.
    pub separate_case_entries: bool,
    /// Optional held-input selection guard, checked before admission effects.
    pub inputs: Option<HostInputs>,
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
    pub(crate) view: Option<(crate::GraphRev, Arc<tine_config::Config>)>,
    /// What the planner knows of each page it serialized (`PagePlan::plan`
    /// of a `save_page` step), in `pages` order. The host never reads it:
    /// a writer that checks what its bytes mean takes it before `apply`
    /// instead of parsing them again (PRINCIPLES 3). Hand-built operations
    /// leave it empty. Memory only.
    pub saved: Vec<(PageId, Saved)>,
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

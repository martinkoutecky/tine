//! The wire form of the store's name answers: the `page_inventory` answer and
//! its rows, one name's resolution and one page's alias group. The live app's
//! commands (`src-tauri/src/commands/discovery.rs`) and the browser core
//! (`crates/lsdoc-wasm`) serialize through these types.
use serde::Serialize;
use tine_core::query_plan::ObjectiveMatchClass;
use tine_names::{PageEntry, PageId, Resolved};
use tine_store::{InventoryEntry, InventoryScope, WholeGraph};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResolvedWire {
    Existing { id: String, others: Vec<String> },
    Alias { owners: Vec<String> },
    Absent { id: String },
}

impl From<Resolved> for ResolvedWire {
    fn from(value: Resolved) -> Self {
        Self::from(&value)
    }
}

impl From<&Resolved> for ResolvedWire {
    fn from(value: &Resolved) -> Self {
        let wire = |id: &PageId| id.as_str().to_owned();
        match value {
            Resolved::Existing { id, others, .. } => Self::Existing {
                id: wire(id),
                others: others.iter().map(wire).collect(),
            },
            Resolved::Alias { owners, .. } => Self::Alias {
                owners: owners.iter().map(wire).collect(),
            },
            Resolved::Absent { id, .. } => Self::Absent { id: wire(id) },
        }
    }
}

/// Resolve one name in the view, including its proposed path on absence.
pub fn resolve_name(view: &WholeGraph, name: &str, journal: bool) -> ResolvedWire {
    view.resolve(name, journal).into()
}

#[derive(Clone, Debug, Serialize)]
pub struct PageInventoryEntryWire {
    /// `tine_names::page_key(name)`: the frontend looks names up by this key only.
    pub key: String,
    pub name: String,
    pub is_journal: bool,
    pub day: Option<i64>,
    pub target: ResolvedWire,
    /// The resolver's link destination when it differs from this row.
    /// The common case uses the row's target directly.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<LinkWire>,
    /// Destinations for other exact dates grouped under this title.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub day_paths: Vec<(String, i64)>,
    /// Listed only because a listed name lies under it (`n` for `n/y`):
    /// sent only when true. The namespace views read it; none re-derives
    /// prefixes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub namespace_parent: bool,
    /// The namespace tree parent candidate (`InventoryEntry::parent`): the
    /// tree attaches the row below it when that typed row is listed (no
    /// alias). Omitted means no candidate: the views derive none from the
    /// prefix.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<LinkWire>,
    /// A day shown at the top of the namespace tree when it has no parent,
    /// even with nothing below it (`InventoryEntry::namespace_day`). Sent
    /// only when true.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub namespace_day: bool,
    /// Retired live flag (always false). Frozen published v1 rows retain
    /// their stored content-dependent opening answer.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub empty_alias: bool,
    /// The name has a `/` but is no namespace name (`./x`, `../x/y`, a URL
    /// with an origin: `refs::is_namespace_name`, model round 10 S15), so no
    /// namespace view splits or nests it. Sent only when true; the views read
    /// it and test no spelling themselves.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_namespace: bool,
    /// R10-Q2: this spelling is only an alias, outside the page universe.
    /// Keep it in completion/navigation, omit it from every namespace view.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub namespace_excluded: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct LinkWire {
    pub name: String,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// One inventory row in its wire shape.
pub fn entry_wire(entry: &InventoryEntry) -> PageInventoryEntryWire {
    PageInventoryEntryWire {
        key: tine_names::page_key(&entry.name),
        name: entry.name.clone(),
        is_journal: entry.is_journal,
        day: entry.day.map(|day| day.0),
        target: ResolvedWire::from(&entry.target),
        link: entry.link.as_ref().map(|link| LinkWire {
            name: link.name.clone(),
            kind: if link.is_journal { "journal" } else { "page" },
            path: link.path.as_ref().map(|path| path.as_str().to_owned()),
        }),
        day_paths: Vec::new(),
        namespace_parent: entry.namespace_parent,
        parent: entry.parent.as_ref().map(|parent| LinkWire {
            name: parent.name.clone(),
            kind: if parent.is_journal { "journal" } else { "page" },
            path: None,
        }),
        namespace_day: entry.namespace_day,
        empty_alias: entry.empty_alias,
        not_namespace: entry.name.contains('/') && !tine_core::refs::is_namespace_name(&entry.name),
        namespace_excluded: matches!(entry.target, Resolved::Alias { .. }),
    }
}

/// The page header's alias group (D-20261019-AL2): the other names with no
/// file of their own (a link opens an owner), and the other names a file
/// claims (a link opens that file).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct AliasGroupWire {
    pub aliases: Vec<String>,
    pub pages: Vec<String>,
}

pub fn alias_group_wire(view: &WholeGraph, name: &str) -> AliasGroupWire {
    let (mut aliases, mut pages) = (Vec::new(), Vec::new());
    for entry in &view.inventory(InventoryScope::AliasGroup(name)).0 {
        match entry.target {
            Resolved::Existing { .. } => pages.push(entry.name.clone()),
            _ => aliases.push(entry.name.clone()),
        }
    }
    AliasGroupWire { aliases, pages }
}

/// The whole name inventory as the window reads it: the rows, and the
/// unreadable files the window reports (I-2).
#[derive(Serialize)]
pub struct PageInventoryWire {
    /// The `GraphRev` the inventory was read at. The frontend drops a response
    /// older than one it already holds.
    pub rev: String,
    pub entries: Vec<PageInventoryEntryWire>,
    /// Graph-relative paths and read reasons, as on the journal feed wire.
    pub unreadable: Vec<String>,
}

pub fn page_inventory_wire(view: &WholeGraph) -> PageInventoryWire {
    PageInventoryWire {
        rev: view.rev().into(),
        entries: (view.inventory(InventoryScope::All).0.iter())
            .map(|entry| PageInventoryEntryWire {
                day_paths: view.shared_title_link_paths(entry),
                ..entry_wire(entry)
            })
            .collect(),
        unreadable: (view.unreadable_files().iter())
            .map(|(id, reason)| format!("{}: {reason}", id.as_str()))
            .collect(),
    }
}

/// The captured times used by All Pages. Graphs without mtimes return no rows.
#[derive(Serialize)]
pub struct PageModifiedWire {
    pub rev: String,
    pub modified: Vec<(String, i64)>,
}

/// O(P) in captured page times, with no stat or file read.
pub fn page_modified_wire(view: &WholeGraph) -> PageModifiedWire {
    PageModifiedWire {
        rev: view.rev().into(),
        modified: view.page_modified(),
    }
}

/// Owner files by path, reference-only pages by name, and publication revision.
pub type PageBacklinkCounts = (Vec<(String, usize)>, Vec<(String, usize)>, String);

/// Copy the graph-wide count snapshot for the initial All Pages view.
pub fn page_backlink_counts_wire(view: &WholeGraph) -> PageBacklinkCounts {
    let (files, references) = view.page_backlink_counts();
    (files, references, view.rev().into())
}

/// A page completion with its match class.
#[derive(Debug, Serialize)]
pub struct CompletionPageEntry {
    #[serde(flatten)]
    pub page: PageEntry,
    match_class: ObjectiveMatchClass,
}

pub fn completion_entries(hits: Vec<(PageEntry, ObjectiveMatchClass)>) -> Vec<CompletionPageEntry> {
    hits.into_iter()
        .map(|(page, match_class)| CompletionPageEntry { page, match_class })
        .collect()
}

/// Quick Capture's bounded page completion, capped at eight candidates.
pub fn capture_quick_switch(
    view: &WholeGraph,
    query: &str,
    limit: usize,
    transliteration: bool,
) -> Vec<CompletionPageEntry> {
    completion_entries(view.complete_page_names(query, limit.min(8), None, transliteration, None))
}

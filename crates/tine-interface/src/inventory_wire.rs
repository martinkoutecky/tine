//! The wire form of the store's name answers: the `page_inventory` answer and
//! its rows, one name's resolution and one page's alias group. The live app's
//! commands (`src-tauri/src/commands/discovery.rs`) and the browser core
//! (`crates/lsdoc-wasm`) serialize through these types.
use serde::Serialize;
use tine_index::query_plan::ObjectiveMatchClass;
use tine_names::inventory::InventoryScope;
use tine_names::Row;
use tine_names::{Day, PageEntry, PageId, Target};
use tine_store::{Served, WholeGraph};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResolvedWire {
    Existing { id: String, others: Vec<String> },
    Alias { owners: Vec<String> },
    Absent { id: String },
}

impl From<Target> for ResolvedWire {
    fn from(value: Target) -> Self {
        Self::from(&value)
    }
}

impl From<&Target> for ResolvedWire {
    fn from(value: &Target) -> Self {
        let wire = |id: &PageId| id.as_str().to_owned();
        if let Some(id) = value.claimant() {
            Self::Existing {
                id: wire(id),
                others: value.alternates().iter().map(wire).collect(),
            }
        } else if value.is_alias() {
            Self::Alias {
                owners: value.alias_owners().iter().map(wire).collect(),
            }
        } else {
            Self::Absent {
                id: value
                    .proposal()
                    .map(|proposal| wire(proposal.path()))
                    .unwrap_or_default(),
            }
        }
    }
}

/// Resolve one name in the view, including its proposed path on absence.
pub fn resolve_name(view: &WholeGraph, name: &str, journal: bool) -> ResolvedWire {
    view.resolve(&page_address(name, journal)).into()
}

/// The address a routed name of a kind asks: the request the view resolves
/// and the store's pre-view listing probes.
pub fn page_address(name: &str, journal: bool) -> tine_names::Address<'_> {
    if journal {
        tine_names::persisted_journal(name)
    } else {
        tine_names::persisted_page(name)
    }
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PageInventoryEntryWire {
    /// `tine_names::page_key(name)`: the frontend looks names up by this key only.
    pub key: String,
    pub name: String,
    pub is_journal: bool,
    pub day: Option<i64>,
    pub target: ResolvedWire,
    /// What a `[[name]]` link opens when that is not this entry itself
    /// (`WholeGraph::link_target`): sent only then, so most entries cost no
    /// bytes. `PageRef` routes by it; the frontend decides nothing itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub link: Option<LinkWire>,
    /// What a stored page route of this name opens, sent only when it differs
    /// from what a `[[name]]` link opens.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub persisted: Option<LinkWire>,
    /// Listed only because a listed name lies under it (`n` for `n/y`):
    /// sent only when true. The namespace views read it; none re-derives
    /// prefixes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional = nullable, type = "true"))]
    pub namespace_parent: bool,
    /// The namespace tree parent candidate (`InventoryEntry::parent`): the
    /// tree attaches the row below it when that typed row is listed (no
    /// alias). Omitted means no candidate: the views derive none from the
    /// prefix.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub parent: Option<LinkWire>,
    /// A day shown at the top of the namespace tree when it has no parent,
    /// even with nothing below it (`InventoryEntry::namespace_day`). Sent
    /// only when true.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional = nullable, type = "true"))]
    pub namespace_day: bool,
    /// Retired live flag (always false). Frozen published v1 rows retain
    /// their stored content-dependent opening answer.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional = nullable, type = "true"))]
    pub empty_alias: bool,
    /// The name has a `/` but is no namespace name (`./x`, `../x/y`, a URL
    /// with an origin: `refs::is_namespace_name`), so no
    /// namespace view splits or nests it. Sent only when true; the views read
    /// it and test no spelling themselves.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional = nullable, type = "true"))]
    pub not_namespace: bool,
    /// R10-Q2: this spelling is only an alias, outside the page universe.
    /// Keep it in completion/navigation, omit it from every namespace view.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional = nullable, type = "true"))]
    pub namespace_excluded: bool,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LinkWire {
    pub name: String,
    #[cfg_attr(feature = "ts", ts(as = "tine_names::PageKind"))]
    pub kind: &'static str,
}

/// One inventory row in its wire shape.
pub fn entry_wire(entry: &Row) -> PageInventoryEntryWire {
    let wire = |name: &str, journal| LinkWire {
        name: name.to_owned(),
        kind: if journal { "journal" } else { "page" },
    };
    let (link, persisted) = (entry.link.as_ref(), entry.persisted.as_ref());
    PageInventoryEntryWire {
        key: tine_names::page_key(&entry.name).into_string(),
        name: entry.name.clone(),
        is_journal: entry.is_journal,
        day: entry.day.map(Day::ordinal),
        target: ResolvedWire::from(&entry.target),
        link: link.map(|to| wire(&to.name, to.is_journal)),
        persisted: persisted.map(|to| wire(&to.name, to.is_journal)),
        namespace_parent: entry.namespace_parent,
        parent: entry
            .parent
            .as_ref()
            .map(|to| wire(&to.name, to.is_journal)),
        namespace_day: entry.namespace_day,
        empty_alias: false,
        not_namespace: entry.name.contains('/') && !tine_names::is_namespace_name(&entry.name),
        namespace_excluded: entry.target.is_alias(),
    }
}

/// The page header's alias group: the other names with no
/// file of their own (a link opens an owner), and the other names a file
/// claims (a link opens that file).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AliasGroupWire {
    pub aliases: Vec<String>,
    pub pages: Vec<String>,
}

pub fn alias_group_wire(view: &WholeGraph, name: &str) -> AliasGroupWire {
    let (mut aliases, mut pages) = (Vec::new(), Vec::new());
    for entry in &view.inventory(InventoryScope::AliasGroup(name)).0 {
        if entry.target.is_existing() {
            pages.push(entry.name.clone());
        } else {
            aliases.push(entry.name.clone());
        }
    }
    AliasGroupWire { aliases, pages }
}

/// The whole name inventory as the window reads it: the rows, and the
/// unreadable files the window reports (I-2).
#[derive(Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PageInventoryWire {
    pub entries: Vec<PageInventoryEntryWire>,
    /// Graph-relative paths and read reasons, as on the journal feed wire.
    pub unreadable: Vec<String>,
}

pub fn page_inventory_wire(view: &WholeGraph) -> Served<PageInventoryWire> {
    view.served(PageInventoryWire {
        entries: (view.inventory(InventoryScope::All).0.iter())
            .map(entry_wire)
            .collect(),
        unreadable: (view.unreadable_files().iter())
            .map(|(id, reason)| format!("{}: {reason}", id.as_str()))
            .collect(),
    })
}

/// The captured times used by All Pages. Graphs without mtimes return no rows.
/// Captured page times and the revision of the view that served them.
pub type PageModifiedWire = Served<Vec<(String, i64)>>;

/// O(P) in captured page times, with no stat or file read.
pub fn page_modified_wire(view: &WholeGraph) -> PageModifiedWire {
    view.served(view.page_modified())
}

/// Owner files by path and reference-only pages by name.
pub type PageBacklinkCounts = (Vec<(String, usize)>, Vec<(String, usize)>);

/// Copy the graph-wide count snapshot for the initial All Pages view.
pub fn page_backlink_counts_wire(view: &WholeGraph) -> Served<PageBacklinkCounts> {
    view.served(view.page_backlink_counts())
}

/// A page completion with its match class.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, to_value};

    #[test]
    fn inventory_markers_and_link_kinds_match_their_wire_types() {
        let mut row = PageInventoryEntryWire {
            key: "x".into(),
            name: "X".into(),
            is_journal: false,
            day: None,
            target: ResolvedWire::Absent {
                id: "pages/X.md".into(),
            },
            link: None,
            persisted: None,
            namespace_parent: false,
            parent: None,
            namespace_day: false,
            empty_alias: false,
            not_namespace: false,
            namespace_excluded: false,
        };
        assert_eq!(
            to_value(&row).unwrap(),
            json!({"key": "x", "name": "X", "is_journal": false, "day": null,
                   "target": {"kind": "absent", "id": "pages/X.md"}})
        );
        row.link = Some(LinkWire {
            name: "Day".into(),
            kind: "journal",
        });
        row.parent = Some(LinkWire {
            name: "Parent".into(),
            kind: "page",
        });
        row.namespace_parent = true;
        row.namespace_day = true;
        row.empty_alias = true;
        row.not_namespace = true;
        row.namespace_excluded = true;
        assert_eq!(
            to_value(&row).unwrap(),
            json!({"key": "x", "name": "X", "is_journal": false, "day": null,
                   "target": {"kind": "absent", "id": "pages/X.md"},
                   "link": {"name": "Day", "kind": "journal"},
                   "parent": {"name": "Parent", "kind": "page"},
                   "namespace_parent": true, "namespace_day": true, "empty_alias": true,
                   "not_namespace": true, "namespace_excluded": true})
        );
    }

    #[test]
    fn completion_flattens_the_row_and_serializes_virtual_paths_as_empty_strings() {
        for path in ["", "pages/Notes.md"] {
            let page = PageEntry {
                name: "Notes".into(),
                kind: tine_names::PageKind::Page,
                date_key: None,
                rel_path: (!path.is_empty()).then(|| PageId::from(path.to_owned())),
                path: std::path::PathBuf::from("/graph/physical.md"),
            };
            let entries = completion_entries(vec![(page, ObjectiveMatchClass::Exact)]);
            assert_eq!(
                serde_json::to_value(entries).unwrap(),
                serde_json::json!([{
                    "name": "Notes", "kind": "page", "path": path, "date_key": null, "match_class": "exact"
                }])
            );
        }
    }
}

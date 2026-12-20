use super::*;
use tine_store::{OpenOptions, Store};

fn graph(files: &[(&str, &str)]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for dir in ["pages", "journals", "logseq"] {
        std::fs::create_dir_all(root.path().join(dir)).unwrap();
    }
    for (rel, text) in files {
        let path = root.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    root
}

fn named(view: &WholeGraph, name: &str) -> Option<TemplateDto> {
    let mut found = view_templates(view, Some(name));
    assert!(
        found.len() <= 1,
        "{name:?} returned {} templates",
        found.len()
    );
    found.pop()
}

/// One definition, none, and the per-block rules (key case, Org drawers,
/// parent inclusion, ids, nested templates, exact name) are answered by
/// `view_templates`.
#[test]
fn view_templates_finds_single_or_absent_definitions() {
    let root = graph(&[
        (
            "pages/Daily templates.md",
            "- Daily\n  Template:: Daily Plan\n  template-including-parent:: false\n  - Prepare <%today%>\n    id:: 6500aaaa-0000-4000-8000-000000000001\n  - Notes\n    collapsed:: true\n    - hidden\n",
        ),
        (
            "pages/Org templates.org",
            "* Weekly\n:PROPERTIES:\n:template: Weekly Review\n:id: 6500aaaa-0000-4000-8000-000000000002\n:END:\n** Look back\n",
        ),
        (
            "pages/Nested.md",
            "- outer\n  template:: Outer\n  - inner\n    template:: Inner one\n",
        ),
        (
            "journals/2026_01_02.md",
            "- journal\n  template:: From a journal\n  - row\n",
        ),
        (
            "pages/Mentions.md",
            "- this page talks about a template but defines none\n",
        ),
        ("pages/Plain.md", "- nothing here\n"),
    ]);
    let store = Store::open(root.path(), OpenOptions::default()).unwrap().0;
    let view = store.view(tine_store::Purpose::Lookup).unwrap();
    let all = view_templates(&view, None);
    for name in [
        "Daily Plan",
        "Weekly Review",
        "Outer",
        "Inner one",
        "From a journal",
        "daily plan",
        "Daily  Plan",
        "Absent",
    ] {
        let expected = all.iter().find(|t| t.name == name).cloned();
        assert_eq!(
            serde_json::to_value(named(&view, name)).unwrap(),
            serde_json::to_value(expected).unwrap(),
            "{name}"
        );
    }
    let daily = named(&view, "Daily Plan").unwrap();
    assert_eq!(daily.page, "Daily templates");
    assert_eq!(daily.blocks.len(), 2, "children only, the root is excluded");
    assert_eq!(daily.blocks[0].raw, "Prepare <%today%>", "id:: is dropped");
    assert!(daily.blocks[1].collapsed);
    assert!(
        named(&view, "daily plan").is_none(),
        "names are case-sensitive"
    );
    store.close();
}

/// Two definitions of one name: `view_templates` returns the first in
/// discovery order for `Some(name)` and all definitions for `None`.
#[test]
fn two_definitions_of_the_name_take_first_in_discovery_order() {
    let root = graph(&[
        ("pages/A.md", "- one\n  template:: Daily\n  - from A\n"),
        ("pages/B.md", "- two\n  template:: Daily\n  - from B\n"),
        ("pages/C.md", "- three\n  template:: Other\n"),
    ]);
    let store = Store::open(root.path(), OpenOptions::default()).unwrap().0;
    let view = store.view(tine_store::Purpose::Lookup).unwrap();
    let all = view_templates(&view, None);
    assert_eq!(all.iter().filter(|t| t.name == "Daily").count(), 2);
    let picked = named(&view, "Daily").unwrap();
    assert_eq!(
        serde_json::to_value(&picked).unwrap(),
        serde_json::to_value(all.iter().find(|t| t.name == "Daily").unwrap()).unwrap()
    );
    assert!(named(&view, "Other").is_some());
    store.close();
}

/// A definition in a duplicate-day stray (e.g. `pages/2026_01_02.md` beside
/// `journals/2026_01_02.md`) is excluded from the view.
#[test]
fn a_stray_day_template_is_excluded_from_view_templates() {
    let root = graph(&[
        ("journals/2026_01_02.md", "- canonical\n"),
        ("pages/2026_01_02.md", "- stray\n  template:: Daily\n"),
    ]);
    let store = Store::open(root.path(), OpenOptions::default()).unwrap().0;
    let view = store.view(tine_store::Purpose::Lookup).unwrap();
    assert!(view_templates(&view, Some("Daily")).is_empty());
    store.close();
}

/// GH discussion #729 (OG parity): a `template::` in a page's property header
/// (the leading properties block of a Markdown page, the `#+KEY:` / head-drawer
/// header of an Org page) defines a template, as OG's `get-all-templates` /
/// `get-template-by-name` match any entity with `:block/properties :template`,
/// the page's pre-block included.
#[test]
fn a_page_property_header_template_is_listed_and_found() {
    let root = graph(&[
        (
            "pages/Usual note.md",
            "tags::  \nlink:: \ncreate-date:: <% today %>\ntemplate:: Usual note\n",
        ),
        (
            "pages/With rows.md",
            "template:: Page with rows\nicon:: x\n\n- first row\n- second row\n",
        ),
        (
            "pages/Parentless.md",
            "template:: No parent\ntemplate-including-parent:: false\n\n- row\n",
        ),
        (
            "pages/Org header.org",
            "#+TITLE: Org header\n#+TEMPLATE: Org page template\n\n* Row\n",
        ),
        (
            "pages/Org drawer.org",
            ":PROPERTIES:\n:template: Org drawer template\n:END:\n#+TITLE: Org drawer\n\n* Row\n",
        ),
        ("pages/Empty.md", "template::\n\n- row\n"),
    ]);
    let store = Store::open(root.path(), OpenOptions::default()).unwrap().0;
    let view = store.view(tine_store::Purpose::Lookup).unwrap();
    let all = view_templates(&view, None);
    let mut names: Vec<&str> = all.iter().map(|t| t.name.as_str()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "No parent",
            "Org drawer template",
            "Org page template",
            "Page with rows",
            "Usual note"
        ]
    );
    for name in &names {
        let expected = all.iter().find(|t| t.name == *name).cloned();
        assert_eq!(
            serde_json::to_value(named(&view, name)).unwrap(),
            serde_json::to_value(expected).unwrap(),
            "{name}"
        );
    }
    let usual = named(&view, "Usual note").unwrap();
    assert_eq!(usual.page, "Usual note");
    assert_eq!(usual.blocks.len(), 1);
    // The header block, `template::` stripped; the dynamic variable is left for
    // the insertion step (the frontend expands `<% today %>`).
    assert_eq!(
        usual.blocks[0].raw,
        "tags:: \nlink:: \ncreate-date:: <% today %>"
    );
    // OG's `get-template-by-name` resolves a page-header template to the
    // pre-block entity, which has no children: only the header is inserted.
    let rows = named(&view, "Page with rows").unwrap();
    assert_eq!(rows.blocks.len(), 1);
    assert_eq!(rows.blocks[0].raw, "icon:: x");
    assert!(rows.blocks[0].children.is_empty());
    // `template-including-parent:: false` drops the root: nothing remains.
    assert!(named(&view, "No parent").unwrap().blocks.is_empty());
    store.close();
}

/// The bullet forms of the same report already worked; they stay pinned: a
/// bulleted first block with an empty property line before `template::`.
#[test]
fn a_bulleted_first_block_with_an_empty_property_line_is_a_template() {
    let root = graph(&[
        ("pages/Bullet.md", "- tags::  \n  template:: Bulleted\n"),
        (
            "pages/Empty first.md",
            "- hello\n  tags::  \n  template:: Empty first\n  - child\n",
        ),
    ]);
    let store = Store::open(root.path(), OpenOptions::default()).unwrap().0;
    let view = store.view(tine_store::Purpose::Lookup).unwrap();
    for name in ["Bulleted", "Empty first"] {
        assert!(named(&view, name).is_some(), "{name} not listed");
    }
    store.close();
}

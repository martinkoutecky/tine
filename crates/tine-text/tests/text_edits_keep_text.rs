//! What an edit of a block's fields may take with it: nothing it was not asked
//! for.
use tine_text::block_regions::{edit, parse, Edit};

fn set(raw: &str, org: bool, value: Option<&str>) -> String {
    let set = Edit::Property {
        key: "status".into(),
        value: value.map(Into::into),
        exact: false,
    };
    edit(raw, org, set).unwrap()
}

/// W19, T07: a new Org drawer goes before a leading quote, and moves no
/// planning line.
#[test]
fn a_new_org_drawer_takes_no_line_with_it() {
    let drawer = ":PROPERTIES:\n:status: a\n:END:";
    for quote in ["> Quote", "#+BEGIN_QUOTE\nq\n#+END_QUOTE"] {
        assert_eq!(set(quote, true, Some("a")), format!("{drawer}\n{quote}"));
    }
    let low = "Body\nSCHEDULED: <2026-12-22 Tue>\nend";
    let raw = format!("Title\n{low}");
    assert_eq!(
        set(&raw, true, Some("a")),
        format!("Title\n{drawer}\n{low}")
    );
}

/// T07: clearing takes every line the field is read from, and only those.
#[test]
fn a_clear_leaves_a_same_named_line_that_is_not_the_field() {
    for kept in [
        "> status:: quoted",
        "* item\n  status:: item",
        "#+BEGIN_NOTE\nstatus:: note\n#+END_NOTE",
        "```\nstatus:: code\n```",
    ] {
        let raw = format!("Title\nstatus:: a\nBody\nstatus:: b\n{kept}");
        assert_eq!(set(&raw, false, None), format!("Title\nBody\n{kept}"));
    }
    let org = "Title\n:PROPERTIES:\n:status: a\n:END:\nBody\n:PROPERTIES:\n:status: b\n:END:";
    assert_eq!(set(org, true, None), "Title\nBody");
}

/// An `id` cell edits the row it shows, also one Org does not take for the
/// block's identity: never a second drawer.
#[test]
fn an_id_cell_edits_the_row_it_shows() {
    let raw = |id: &str| format!("Title\nBody\n:PROPERTIES:\n:id: {id}\n:END:");
    let cell = |value: Option<&str>| Edit::Property {
        key: "id".into(),
        value: value.map(Into::into),
        exact: true,
    };
    assert_eq!(edit(&raw("a"), true, cell(Some("b"))).unwrap(), raw("b"));
    assert_eq!(edit(&raw("a"), true, cell(None)).unwrap(), "Title\nBody");
}

/// Looking a property up answers with a row an edit would change.
#[test]
fn a_lookup_reads_the_last_line_of_the_field() {
    let raw = "Title\nsta-tus:: a\nBody\nSta_tus:: b\n* item\n  sta-tus:: item";
    let regions = parse(raw, false);
    assert_eq!(regions.property("sta tus").unwrap().value, "b");
    assert!(regions.property("item").is_none());
}

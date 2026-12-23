//! What an edit of a block's fields, or a save, may take with it: nothing it
//! was not asked for.
use tine_base::format::Format;
use tine_text::block_regions::{edit, parse, Edit};
use tine_text::doc::{parse_page, Document};
use tine_text::layout_retention::save_page;
use tine_text::org::org_editable;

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

/// A property that stands below the text is set there: one line, not a second
/// one under the title.
#[test]
fn a_set_below_the_text_adds_no_second_line() {
    let raw = "Title\nbody\nstatus:: a";
    assert_eq!(set(raw, false, Some("b")), "Title\nbody\nstatus:: b");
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

/// A block shows one `id`: the first of its own that is not blank, else the first; never a
/// `#+id:` line. The projection gives it last, and an edit writes that row and no other.
#[test]
fn the_id_a_block_shows_is_projected_last_and_is_the_one_an_edit_writes() {
    let md = |rows: &[&str]| format!("TODO first\n{}", rows.join("\n"));
    let org = |ids: &[&str]| {
        let rows: Vec<_> = ids.iter().map(|id| format!(":id: {id}")).collect();
        format!("TODO first\n:PROPERTIES:\n{}\n:END:", rows.join("\n"))
    };
    for (is_org, raw, shown, edited) in [
        (
            false,
            md(&["id:: ", "id:: a1"]),
            Some("a1"),
            md(&["id:: ", "id:: new"]),
        ),
        (
            false,
            md(&["id:: a1", "id:: b2"]),
            Some("a1"),
            md(&["id:: new", "id:: b2"]),
        ),
        (
            false,
            md(&["id:: ", "ID:: a1", "id:: b2"]),
            Some("a1"),
            md(&["id:: ", "ID:: new", "id:: b2"]),
        ),
        (
            false,
            md(&["owner:: Ada", "#+id: z", "id:: a1"]),
            Some("a1"),
            md(&["owner:: Ada", "#+id: z", "id:: new"]),
        ),
        (
            false,
            md(&["id:: ", "id:: "]),
            Some(""),
            md(&["id:: new", "id:: "]),
        ),
        (true, org(&["", "a1"]), Some("a1"), org(&["", "new"])),
        (true, org(&["a1", "b2"]), Some("a1"), org(&["new", "b2"])),
    ] {
        let mut block = tine_text::doc::DocBlock::new(raw.clone());
        block.set_org(is_org);
        let properties = block.projection().properties();
        let id = |(key, _): &&(String, String)| key.eq_ignore_ascii_case("id");
        let last = properties.iter().filter(id).last().map(|(_, v)| v.trim());
        assert_eq!(last, shown, "{raw}");
        let cell = Edit::Property {
            key: "id".into(),
            value: Some("new".into()),
            exact: true,
        };
        assert_eq!(edit(&raw, is_org, cell).unwrap(), edited, "{raw}");
    }
    // A block with nothing but a `#+id:` line shows no id.
    let block = tine_text::doc::DocBlock::new("TODO first\nowner:: Ada\n#+id: z".to_string());
    assert!(!block
        .projection()
        .properties()
        .iter()
        .any(|(k, _)| k == "id"));
}

/// Looking a property up answers with a row an edit would change.
#[test]
fn a_lookup_reads_the_last_line_of_the_field() {
    let raw = "Title\nsta-tus:: a\nBody\nSta_tus:: b\n* item\n  sta-tus:: item";
    let regions = parse(raw, false);
    assert_eq!(regions.property("sta tus").unwrap().value, "b");
    assert!(regions.property("item").is_none());
}

/// `text` read, edited and saved: the file's new bytes and the page they give.
fn save(text: &str, org: bool, edit: impl Fn(&mut Document)) -> (String, Document) {
    let format = if org { Format::Org } else { Format::Md };
    let (old, opts) = parse_page(format, text, true);
    let mut doc = old.clone();
    edit(&mut doc);
    let opts = opts.unwrap_or_default();
    let (out, _) = save_page(&mut doc, org, Some((text, &old, &opts))).unwrap();
    let read = parse_page(format, &out, true).0;
    (out, read)
}

/// W02: a byte mark is the file's, not the first line's: the page reads,
/// stays editable and saves as its twin without the mark.
#[test]
fn a_byte_mark_hides_no_first_line_and_stays_first() {
    for (org, body, word) in [
        (false, "- one\n- two\n", "two"),
        (false, "- one", "one"),
        (false, "title:: Name\n\n- one\n", "one"),
        (false, "# one\n\n- two\n", "two"),
        (true, "* one\n* two\n", "two"),
        (true, "#+TITLE: Name\n* one\n", "one"),
    ] {
        for eol in ["\n", "\r\n"] {
            let twin = body.replace('\n', eol);
            let text = format!("\u{feff}{twin}");
            assert!(!org || org_editable(&text), "{text:?}");
            let change = |doc: &mut Document| {
                let last = doc.roots.len() - 1;
                doc.roots[last].set_raw("changed");
            };
            let (out, read) = save(&text, org, |_| {});
            assert_eq!((&out, &read), (&text, &save(&twin, org, |_| {}).1));
            let out = save(&text, org, change).0;
            assert_eq!(out, text.replace(word, "changed"));
            assert_eq!(out[3..], save(&twin, org, change).0);
        }
    }
    for org in [false, true] {
        assert_eq!(save("\u{feff}", org, |_| {}).0, "\u{feff}");
    }
}

/// T02: a definition does not take in the block after it, and a page that
/// reads back as meant gets no line.
#[test]
fn a_definition_list_keeps_the_next_block_apart() {
    for eol in ["\n", "\r\n"] {
        let file = |text: &str| text.replace('\n', eol);
        let define = |doc: &mut Document| doc.roots[0].set_raw("x\n\nTerm\n: meaning");
        for (next, parted) in [
            ("- next\n", "\n- next\n"),
            ("\t- child\n", "\n\t- child\n"),
            ("-\n", "-\n"),
            ("", ""),
        ] {
            let (out, read) = save(&file(&format!("- x\n{next}")), false, define);
            let want = format!("- x\n\n  Term\n  : meaning\n{parted}");
            assert_eq!(out, file(&want), "before {next:?}");
            let blocks = read.roots.len() + read.roots[0].children.len();
            assert_eq!(blocks, 1 + usize::from(!next.is_empty()));
            assert_eq!(save(&out, false, |_| {}).0, out);
            assert_eq!(save(&out, false, define).0, out, "typed again");
        }
        // Org parts blocks by their stars.
        let out = save(&file("* x\n* next\n"), true, define).0;
        assert_eq!(out, file("* x\n\nTerm\n: meaning\n* next\n"));
        // Another block's edit leaves a file as it is, swallowed block and all.
        let old = file("- x\n\n  Term\n  : meaning\n- swallowed\n\n- last\n");
        assert_eq!(save(&old, false, |_| {}).0, old);
        let last = |doc: &mut Document| doc.roots.last_mut().unwrap().set_raw("changed");
        assert_eq!(save(&old, false, last).0, old.replace("last", "changed"));
    }
}

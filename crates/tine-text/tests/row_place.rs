//! Where a row Tine writes stands: the block reads it back, no other line
//! moves, and taking it away gives the block back. `block_regions/place.rs`.
use tine_text::block_regions::{block_id, edit, parse, Edit};
use tine_text::block_text::text_format;
use tine_text::editor_text::{join_preserving, split, HidePolicy};
use tine_text::BlockText;

const ID: &str = "11111111-1111-4111-8111-111111111111";
const DAY: &str = "<2026-11-24 Tue>";

fn property(key: &str, value: Option<&str>) -> Edit {
    let (key, value) = (key.into(), value.map(Into::into));
    let exact = false;
    Edit::Property { key, value, exact }
}
fn date(value: Option<&str>) -> Edit {
    let (which, value) = ("Scheduled".into(), value.map(Into::into));
    Edit::Planning { which, value }
}
fn clock() -> Edit {
    let (name, value) = ("LOGBOOK", "CLOCK: [2026-11-24 Tue 08:00:00]");
    let (name, value) = (name.into(), value.into());
    Edit::DrawerRow { name, value }
}

/// The reported texts, by the place each kind of row takes.
#[test]
fn a_row_goes_before_a_block_without_a_title_and_after_a_task_that_opens_a_box() {
    let colour = "background-color:: red";
    let set = |raw: &str| edit(raw, false, property("background-color", Some("red"))).unwrap();
    let table = "| a | b |\n|---|---|\n| 1 | 2 |";
    for bare in [
        table,
        "#+BEGIN_QUOTE\nx\n#+END_QUOTE",
        "[^1]: one\ntwo",
        "> q",
    ] {
        assert_eq!(set(bare), format!("{colour}\n{bare}"));
        let dated = edit(bare, false, date(Some(DAY))).unwrap();
        assert_eq!(dated, format!("\nSCHEDULED: {DAY}\n{bare}"));
        assert_eq!(edit(&dated, false, date(None)).unwrap(), bare);
    }
    for marked in [
        format!("TODO {table}"),
        "TODO #+BEGIN_QUOTE\nx\n#+END_QUOTE".into(),
        "## ```js\nx\n```".into(),
    ] {
        assert_eq!(set(&marked), format!("{marked}\n{colour}"));
    }
    // The quote and the footnote would take the next line in.
    for taking in ["TODO > q", "TODO [^1]: one"] {
        assert_eq!(set(taking), format!("{taking}\n\n{colour}"));
    }
    // A group that already stands below a quote takes the new row.
    let grouped = format!("> q\n\nid:: {ID}");
    let out = edit(&grouped, false, property("collapsed", Some("true"))).unwrap();
    assert_eq!(out, format!("{grouped}\ncollapsed:: true"));
    // Org reads a drawer only at the title or on the first line.
    let org = "| a |\n| b |";
    let drawer = ":PROPERTIES:\n:background-color: red\n:END:";
    let out = edit(org, true, property("background-color", Some("red"))).unwrap();
    assert_eq!(out, format!("{drawer}\n{org}"));
}

/// A date typed below a block without a title moves up on leaving the editor,
/// and keeps an empty first line above it: Logseq reads no date on a first line.
#[test]
fn a_date_moved_up_never_becomes_the_first_line() {
    let clock = ":LOGBOOK:\nCLOCK: [2026-11-24 Tue 08:00:00]\n:END:";
    for (org, body) in [
        (false, clock),
        (true, clock),
        (false, "id:: x\n```\nx\n```"),
        (true, ":PROPERTIES:\n:a: b\n:END:"),
    ] {
        let typed = format!("{body}\nSCHEDULED: {DAY}");
        let left = edit(&typed, org, Edit::NormalizePlanning).unwrap();
        assert_eq!(left, format!("\nSCHEDULED: {DAY}\n{body}"));
    }
}

/// A row placed below a quote stays readable when the id above it is taken
/// away, as copying the block does: nothing but the empty line keeps it out.
#[test]
fn a_date_below_an_id_is_still_read_when_the_id_goes() {
    for raw in ["TODO > q", "## > q", "TODO | a |\n> q"] {
        let with_id = edit(raw, false, property("id", Some(ID))).unwrap();
        assert_eq!(block_id(&with_id, false).as_deref(), Some(ID), "{raw:?}");
        let dated = edit(&with_id, false, date(Some(DAY))).unwrap();
        let left = edit(&dated, false, property("id", None)).unwrap();
        let text = BlockText::titled(&left, text_format(false));
        let shown = tine_text::block_regions::top_level_render_planning(&left, &text);
        assert!(shown.iter().any(|p| p.top_level), "{raw:?} -> {left:?}");
        assert!(left.starts_with(raw), "{raw:?} -> {left:?}");
    }
    // Org reads a date under an example, but not the clock that follows it.
    for raw in ["TODO : ex", "TODO | a |\nterm\n: def"] {
        let dated = edit(raw, true, date(Some(DAY))).unwrap();
        let clocked = edit(&dated, true, clock()).unwrap();
        let left = edit(&clocked, true, date(None)).unwrap();
        assert_eq!(parse(&left, true).drawers.len(), 1, "{raw:?} -> {left:?}");
    }
}

/// The parser cannot read `$$` right after a closed formula. Typing it neither
/// panics nor drops the id.
#[test]
fn text_the_parser_cannot_read_keeps_the_hidden_id() {
    let formula = "\\begin{align}\nx\n\\end{align}";
    let kept = format!("{formula}\nid:: {ID}");
    let hidden = split(&kept, false, &HidePolicy::Builtin).hidden;
    let typed = format!("{formula}$$");
    let out = join_preserving(&typed, &hidden, false, &kept, &HidePolicy::Builtin).unwrap();
    assert_eq!(out, format!("{typed}\nid:: {ID}"));
}

/// A date typed below a block without a title stays there: moved up, it would
/// stand inside the content.
#[test]
fn a_date_below_a_table_a_quote_or_a_box_stays_where_it_was_typed() {
    for body in [
        "| a |\n| b |",
        "> q\n> r",
        "#+BEGIN_QUOTE\nx\n#+END_QUOTE",
        "TODO | a |",
    ] {
        let typed = format!("{body}\nmore\nSCHEDULED: {DAY}");
        let left = edit(&typed, false, Edit::NormalizePlanning).unwrap();
        assert_eq!(left, typed);
    }
}

/// Openings times what follows them, in both formats.
fn blocks() -> Vec<(bool, String)> {
    let boxes = "#+BEGIN_QUOTE\nx\n#+END_QUOTE";
    let mut out = Vec::new();
    for (org, table, note) in [
        (false, "| a | b |\n|---|---|\n| 1 | 2 |", "[^1]: one"),
        (true, "| a | b |\n|---+---|\n| 1 | 2 |", "[fn:1] one"),
    ] {
        for lead in ["", "TODO ", "[#A] ", "Title\n", "TODO Title\n"] {
            for body in [table, boxes, note, "> q", "plain", "* one\n* two"] {
                for tail in ["", "\nbody", "\n> q", "\n| c | d |"] {
                    out.push((org, format!("{lead}{body}{tail}")));
                }
            }
        }
    }
    out
}

#[test]
fn every_written_row_reads_back_and_leaves_each_line_where_it_was() {
    let mut broken = Vec::new();
    for (org, raw) in blocks() {
        let mut check = |what: &str, on: Edit, read: &dyn Fn(&str) -> bool| {
            let out = edit(&raw, org, on).unwrap();
            // The lines of the block, in order, with only whole rows between them.
            // An Org drawer after a marker ends the title line there.
            let mut left = out.lines().peekable();
            let kept = raw.lines().all(|line| left.by_ref().any(|l| l == line));
            let split_title = org && ["TODO \n", "[#A] \n"].iter().any(|m| out.starts_with(m));
            if !read(&out) || !(kept || split_title) {
                broken.push(format!("{what} {org} {raw:?} -> {out:?}"));
            }
        };
        for (key, value) in [
            ("collapsed", "true"),
            ("background-color", "red"),
            ("logseq.order-list-type", "number"),
            ("tine.view", "grid"),
        ] {
            check(key, property(key, Some(value)), &|out| {
                let read = parse(out, org);
                (read.properties.iter()).any(|p| p.primary && p.key == key && p.value == value)
            });
        }
        check("id", property("id", Some(ID)), &|out| {
            block_id(out, org).as_deref() == Some(ID)
        });
        check("date", date(Some(DAY)), &|out| {
            let text = BlockText::titled(out, text_format(org));
            let shown = tine_text::block_regions::top_level_render_planning(out, &text);
            shown.iter().any(|p| p.top_level && p.value.is_some())
        });
        check("clock", clock(), &|out| parse(out, org).drawers.len() == 1);
    }
    assert!(broken.is_empty(), "{}\n{}", broken.len(), broken.join("\n"));
}

/// Typing a block that has an id letter by letter never meets the refusal to
/// lose it.
#[test]
fn typing_any_opening_keeps_the_hidden_id() {
    for (org, raw) in blocks() {
        let mut kept = edit("", org, property("id", Some(ID))).unwrap();
        for end in raw.char_indices().map(|(at, c)| at + c.len_utf8()) {
            let hidden = split(&kept, org, &HidePolicy::Builtin).hidden;
            kept = join_preserving(&raw[..end], &hidden, org, &kept, &HidePolicy::Builtin)
                .unwrap_or_else(|e| panic!("{org} {:?}: {e}", &raw[..end]));
            let id = block_id(&kept, org);
            assert_eq!(id.as_deref(), Some(ID), "{:?} -> {kept:?}", &raw[..end]);
        }
    }
}

/// A copy drops a row whichever way its name is spelled, as every reader does.
#[test]
fn a_copy_drops_the_same_rows_in_every_spelling() {
    let keys = |template: bool| match template {
        false => &["id", "ID", "custom_id", "custom-id", "Custom-ID"][..],
        true => &[
            "template",
            "template-including-parent",
            "template_including_parent",
            "Template_Including-Parent",
        ],
    };
    for (template, key) in [false, true]
        .map(|t| keys(t).iter().map(move |k| (t, k)))
        .into_iter()
        .flatten()
    {
        let copy = |raw: &str, org| edit(raw, org, Edit::StripCopy { template }).unwrap();
        let markdown = copy(&format!("x\n{key}:: v\nowner:: Ada"), false);
        assert_eq!(markdown, "x\nowner:: Ada", "{key}");
        let org = |row: &str| format!("x\n:PROPERTIES:\n{row}:owner: Ada\n:END:");
        assert_eq!(copy(&org(&format!(":{key}: v\n")), true), org(""), "{key}");
    }
    // A copy that is not a template application keeps the template rows.
    let raw = "x\ntemplate_including_parent:: true";
    assert_eq!(
        edit(raw, false, Edit::StripCopy { template: false }).unwrap(),
        raw
    );
}

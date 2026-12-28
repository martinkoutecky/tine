//! A condition Tine does not understand stays in the query as it was typed,
//! whatever else is changed and saved.
use super::*;
use crate::ir::ViewSettings;
use crate::print::{print_typed, query_print, PrintDialect};
use crate::{parse_query_input, QueryInput};
use tine_config::date::{JournalDate, JournalFormat};

/// The query of a `{{tine-query …}}` macro, as a block opens it.
fn open(argument: &str) -> Query {
    let today = JournalDate::from_ordinal(20260904);
    parse_query_input(argument, QueryInput::MacroTql, today, &()).0
}

fn print(query: &Query, dialect: PrintDialect) -> Result<String, Diagnostic> {
    query_print(
        query,
        &ViewSettings::default(),
        dialect,
        false,
        &JournalFormat::default(),
        tine_text::bound::parse_inline_bounded,
    )
}

fn save(query: &Query) -> String {
    print(query, PrintDialect::TqlMacro)
        .unwrap_or_else(|error| panic!("{:?}: {}", query.source, error.message))
}

/// The errors as the user reads them, without where they stand.
fn errors(query: &Query) -> Vec<(bool, String, Vec<String>)> {
    let shown = |d: &Diagnostic| (d.disabled, d.message.clone(), d.suggestions.clone());
    query.diagnostics.iter().map(shown).collect()
}

/// The kept texts of a filter, and whether each is switched off.
fn kept(filter: &Filter) -> Vec<(String, bool)> {
    fn walk(value: &serde_json::Value, off: bool, out: &mut Vec<(String, bool)>) {
        match value {
            serde_json::Value::Object(map) => {
                let off = off || map.get("kind").is_some_and(|kind| kind == "off");
                if map.get("kind").is_some_and(|kind| kind == "raw") {
                    out.push((map["text"].as_str().unwrap().to_string(), off));
                }
                map.values().for_each(|value| walk(value, off, out));
            }
            serde_json::Value::Array(items) => items.iter().for_each(|v| walk(v, off, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(&serde_json::to_value(filter).unwrap(), false, &mut out);
    out
}

/// The builder changes the last condition of the query's root.
fn change_last(query: &mut Query, to: &str) {
    let Filter::And { items } = &mut query.filter else {
        panic!("{:?}", query.filter);
    };
    *items.last_mut().unwrap() = Filter::page_ref(to);
}

#[test]
fn a_refused_condition_stands_as_typed_after_another_is_changed_and_saved() {
    for (before, refused) in [
        ("", "stat = 'x'"),
        ("not ", "stat = 'x'"),
        ("", "content not like 5"),
        ("", "content not regexp 5"),
        ("", "content NOT  REGEXP  5"),
        ("", "any(refs, #a)"),
        ("", "([[foo]]) = 'x'"),
        ("", "[[foo]] is null"),
        ("", "stat is not null"),
        ("", "(stat) = 'x'"),
        ("", "day between 'zzz' and today"),
        ("", "priority in ('A', /* or */ [b])"),
        ("", "stat = 'x' /* not yet */"),
        ("", "raw_hex('nonsense', '61')"),
        ("", "raw_hex('syntax', 'zz')"),
        ("", "cont\u{e9}nt = '\u{732b} it''s'"),
    ] {
        let mut query = open(&format!("@block and {before}{refused} and #b"));
        let error = errors(&query);
        assert!(query.is_invalid(), "{refused}");
        change_last(&mut query, "c");
        let first = save(&query);
        assert_eq!(first, format!("@block and {before}{refused} and [[c]]"));
        let mut query = open(&first);
        assert_eq!(errors(&query), error, "{refused}");
        assert_eq!(kept(&query.filter), [(refused.to_string(), false)]);
        change_last(&mut query, "d");
        assert_eq!(save(&query), first.replace("[[c]]", "[[d]]"));
        assert!(open(&save(&query)).is_invalid());
        // The text pane shows what was typed too.
        let pane = print(&query, PrintDialect::Tql).unwrap();
        assert_eq!(pane, format!("{before}{refused} and [[d]]"));
    }
}

/// Text that cannot stand by itself is still in the capsule, and a capsule of
/// an older file is read as before; its next save writes what was typed.
#[test]
fn only_text_that_cannot_stand_by_itself_is_written_as_a_capsule() {
    let mut query = open("@block and stat = 'x' -- why");
    assert_eq!(
        kept(&query.filter),
        [("stat = 'x' -- why".to_string(), false)]
    );
    query.filter = Filter::and(vec![query.filter, Filter::page_ref("b")]);
    let saved = save(&query);
    assert!(saved.contains("raw_hex('unknown_ident', '"), "{saved}");
    assert_eq!(kept(&open(&saved).filter), kept(&query.filter));
    let off = parse("-- task = '\nand #b");
    assert!(save(&off).contains("off(raw_hex('syntax', '"));
    let old = "@block and raw_hex('unknown_ident', '73746174203d20277827') and #b";
    let query = open(old);
    assert_eq!(
        query.diagnostics[0].message,
        "`stat = 'x'` is not part of the query language"
    );
    assert_eq!(save(&query), "@block and stat = 'x' and [[b]]");
    // An open quote would swallow the end of the macro, so there it is a capsule.
    let tag = parse("#it's and #b");
    let pane = print(&tag, PrintDialect::Tql).unwrap();
    assert_eq!(pane, "#it's and #b");
    assert_eq!(kept(&open(&save(&tag)).filter), kept(&tag.filter));
    assert_eq!(
        print(&open(&save(&tag)), PrintDialect::Tql).unwrap(),
        "#it's and [[b]]"
    );
    // One that does not apply is as good as any other on its own row.
    let hex = |text| encode_raw_hex(text);
    let valid = format!(
        "@block and raw_hex('not_applicable', '{}') and [[b]]",
        hex("task = 'TODO'")
    );
    assert_eq!(save(&open(&valid)), valid);
    assert!(open(&valid).is_invalid());
}

/// The forms of the language, `?` where a condition stands and `%` where a
/// value stands, by the row they are about.
const BLOCK: [&str; 10] = [
    "any(children, ?)",
    "every(descendants, ?)",
    "none(parent, ?)",
    "any(ancestors, (? or #n))",
    "not ?",
    "not (?)",
    "(? or [[n\u{e9}]])",
    "(#n and (task = 'TODO' or ?))",
    "off(?)",
    "off(any(children, #n and ?))",
];
const PAGE: [&str; 8] = [
    "any(blocks, any(children, @))",
    "none(blocks, @)",
    "any(links, ?)",
    "every(linked_by, not ?)",
    "near(?, 2)",
    "near((name = 'n, m' or ?), 1, 'out')",
    "off(near(?, 2))",
    "(? or name = 'n) and')",
];
/// What Tine refuses about a block, a page, an atom and a reference.
const VALUES: [&str; 22] = [
    "stat = 'x'",
    "stat != 'it''s ) , and'",
    "stat is null",
    "(stat) is not null",
    "stat in ('a', 'b')",
    "stat not in (1, 2)",
    "stat between 1 and 2",
    "stat not between 'a' and today",
    "stat LIKE '%\u{732b}%'",
    "stat  not like 'a'",
    "stat regexp 'a.b'",
    "stat not regexp '('",
    "raw_hex('bad', '61')",
    "raw_hex('syntax', '6')",
    "#foo.",
    "#a[[b]]d",
    "#[[a b]].",
    "#work[plan](private)",
    "[[]]",
    "stat not like #foo.",
    "stat in ('a', #ns:b)",
    "any(#C#, #b)",
];
const ON_BLOCK: [&str; 16] = [
    "content = 5 + 1",
    "content like 5",
    "content not like 5",
    "content regexp 5",
    "task regexp 'a'",
    "scheduled in ('a')",
    "scheduled like '2026%'",
    "priority < 'B'",
    "name = 'x'",
    "any(blocks, #a and #b)",
    "near(name = 'x', 2)",
    "any(props, #x)",
    "tag(#x)",
    "[[a, b]] = 'x'",
    "stat",
    "5",
];
const ON_PAGE: [&str; 7] = [
    "task = 'TODO'",
    "any(children, #a or #b)",
    "near(name = 'x', 2.5)",
    "near(name = 'x', 2, 'up')",
    "name regexp 'a'",
    "page.name = 'x'",
    "journal like 't%'",
];

/// The same with a note inside or at an end.
const NOTED: [&str; 3] = [
    "stat /* n */ = 'x'",
    "/* value */ stat is null",
    "#foo. = /* and */ 5 /* n */",
];

/// Every form with a refused piece in every place, beside a good condition
/// that is changed and saved, twice.
#[test]
fn every_refused_piece_in_every_place_survives_two_saves() {
    let on_block: Vec<&str> = VALUES.into_iter().chain(NOTED).chain(ON_BLOCK).collect();
    let on_page: Vec<&str> = VALUES.into_iter().chain(NOTED).chain(ON_PAGE).collect();
    // (anchor, what stands around the piece, the piece)
    let mut all: Vec<(&str, String, &str)> = Vec::new();
    for form in BLOCK.into_iter().chain(["?"]) {
        for piece in &on_block {
            all.push(("@block", form.to_string(), piece));
            for outer in BLOCK {
                all.push(("@block", outer.replace('?', form), piece));
            }
        }
    }
    for form in PAGE.into_iter().chain(["?"]) {
        let pieces = if form.contains('@') {
            &on_block
        } else {
            &on_page
        };
        for piece in pieces {
            all.push(("@page", form.replace('@', "?"), piece));
        }
    }
    for quant in ["any", "every", "none"] {
        for piece in VALUES.into_iter().chain(NOTED).chain([
            "value between 1",
            "/* n */ value > 'a'",
            "value > 'a'",
        ]) {
            let atom = format!("{quant}(prop('k'), ? and value != 'z')");
            // `value between 1` ends the whole query: it has no conditions.
            if piece != "value between 1" {
                all.push(("@block", atom.clone(), piece));
                all.push(("@page", atom.replace("prop", "page_prop"), piece));
                all.push(("@block", format!("{quant}(prop('k'), not (?))"), piece));
            }
        }
        for piece in VALUES
            .into_iter()
            .chain(["name != 'x'", "any(children, true)", "[[a]]"])
        {
            all.push(("@block", format!("{quant}(direct_refs, ?)"), piece));
            all.push((
                "@block",
                format!("{quant}(direct_refs, day > today and not ?)"),
                piece,
            ));
        }
    }
    assert!(all.len() > 3_000, "{}", all.len());
    for (n, (anchor, form, piece)) in all.iter().enumerate() {
        let good = ["[[ok]]", "name = 'ok'"][usize::from(*anchor == "@page")];
        // White space around a piece is not part of it.
        let space = ["", " ", "  "][n % 3];
        let typed = form.replace('?', &format!("{space}{piece}{space}"));
        let mut query = open(&format!("{anchor} and {typed} and {good}"));
        let off = form.contains("off(");
        let here = [(piece.to_string(), off)];
        assert_eq!(kept(&query.filter), here, "{typed}");
        assert_eq!(query.is_invalid(), !off, "{typed}: {:?}", query.diagnostics);
        let error = errors(&query);
        assert!(!error.is_empty(), "{typed}");
        assert!(
            error.iter().all(|(disabled, ..)| *disabled == off),
            "{typed}"
        );
        let mut saves = Vec::new();
        for _ in 0..2 {
            change_last(&mut query, "changed");
            // A page name is compared on a page row.
            if *anchor == "@page" {
                let Filter::And { items } = &mut query.filter else {
                    unreachable!()
                };
                *items.last_mut().unwrap() = ok("page.name = 'changed'");
            }
            let saved = save(&query);
            assert!(saved.contains(piece), "{typed}\n=> {saved}");
            assert!(!saved.contains("false"), "{typed}\n=> {saved}");
            let filter = query.normalized().filter;
            query = open(&saved);
            if *anchor == "@block" {
                assert_eq!(query.normalized().filter, filter, "{typed}\n=> {saved}");
            }
            assert_eq!(kept(&query.filter), here, "{typed}\n=> {saved}");
            assert_eq!(errors(&query), error, "{typed}\n=> {saved}");
            saves.push(saved);
        }
        assert_eq!(saves[0], saves[1], "{typed}");
    }
}

/// `off` as a line of the text pane: the refused condition stays switched off
/// and as typed there, and in the saved macro.
#[test]
fn a_refused_condition_in_a_switched_off_line_stays_as_typed() {
    for piece in VALUES.into_iter().chain(ON_BLOCK) {
        let pane = format!("-- {piece}\nand [[b]]");
        let query = parse(&pane);
        assert_eq!(kept(&query.filter), [(piece.to_string(), true)], "{piece}");
        assert!(!query.is_invalid() && !query.diagnostics.is_empty());
        assert_eq!(print(&query, PrintDialect::Tql).unwrap(), pane);
        let saved = save(&query);
        assert_eq!(saved, format!("@block and off({piece}) and [[b]]"));
        assert_eq!(print(&open(&saved), PrintDialect::Tql).unwrap(), pane);
        assert_eq!(errors(&open(&saved)), errors(&query));
    }
    // A note in the line would be a note of the line, so this one is a call.
    let query = open("@block and off(stat = 'x' /* n */) and #b");
    let pane = print(&query, PrintDialect::Tql).unwrap();
    assert_eq!(pane, "off(stat = 'x' /* n */)\nand [[b]]");
    assert_eq!(errors(&parse(&pane)), errors(&query));
}

/// A query refused as a whole has no conditions to change: the text pane shows
/// it as typed and nothing else prints it.
#[test]
fn a_query_refused_as_a_whole_is_written_by_nothing_but_its_text() {
    for text in [
        "#a and",
        "content = 'x",
        "(#a",
        "#a extra",
        "@page and name in (select 1)",
        "#a and content = $1",
    ] {
        let mut query = open(text);
        assert!(query.is_invalid(), "{text}");
        assert_eq!(query.filter, Filter::False, "{text}");
        assert_eq!(print(&query, PrintDialect::Tql).unwrap(), text);
        let reason = query.diagnostics[0].message.clone();
        for filter in [
            Filter::False,
            Filter::and(vec![Filter::False, Filter::page_ref("b")]),
            Filter::and(Vec::new()),
        ] {
            query.filter = filter;
            for dialect in [PrintDialect::TqlMacro, PrintDialect::Og] {
                assert_eq!(print(&query, dialect).unwrap_err().message, reason);
            }
        }
        // Its title is not the query: that edit keeps the text.
        let same = query_print(
            &query,
            &ViewSettings::default(),
            PrintDialect::TqlMacro,
            true,
            &JournalFormat::default(),
            tine_text::bound::parse_inline_bounded,
        );
        assert_eq!(open(&same.unwrap()).source.original(), Some(text));
    }
}

/// Find is switched between blocks and pages as the builder does it: the text
/// is printed for the other row and read again.
#[test]
fn a_switch_to_the_other_row_and_back_gives_the_first_query_again() {
    let switched = |query: &Query| {
        let mut query = query.clone();
        query.anchor = match query.anchor {
            Anchor::Block => Anchor::Page,
            Anchor::Page => Anchor::Block,
        };
        open(&save(&open(&save(&query))))
    };
    for text in [
        "@block and task = 'TODO' and [[a]]",
        "@block and any(children, stat = 'x' or task = 'TODO') and not stat like 5",
        "@block and near(name = 'x', 2) and off(scheduled > today) and any(children, name = 'x')",
        "@page and name = 'A' and day > today and near(name = 'x', 2.5)",
        "@page and page.name = 'A' and task = 'TODO'",
        "@page and task /* keep this explanation */ = 'TODO' and name = 'A'",
        "@page and any(/* n */ children, task = 'TODO') and not (task = 'TODO' /* n */)",
        "@page and any(/* n */ children, stat = 'x') and off(task /* n */ is null)",
        "@block and blocks /* n */ = 5 and name /* n */ = 'x'",
        "@page and any(blocks, task = 'TODO' and day = today) and task in (5)",
    ] {
        let first = open(text);
        let there = switched(&first);
        let back = switched(&there);
        let again = switched(&switched(&back));
        assert_eq!(kept(&back.filter), kept(&first.filter), "{text}");
        assert_eq!(errors(&back), errors(&first), "{text}");
        assert_eq!(save(&back), save(&again), "{text}");
        // `name` is `page.name` for a block; nothing else is spelled anew.
        assert_eq!(
            save(&back).replace("page.name", "name"),
            save(&first).replace("page.name", "name")
        );
    }
}

/// A note is part of what was typed: a call around a refused condition that
/// holds one somewhere else is kept whole, not printed anew without it.
#[test]
fn a_note_beside_a_refused_condition_stays_through_two_saves() {
    for typed in [
        "off(any(/* keep this note */ children, stat = 'x'))",
        "any(/* n */ children, stat = 'x')",
        "off(any(children, task = 'TODO' /* n */ and stat = 'x'))",
        "off(any(children, not /* n */ (stat = 'x')))",
        "off(every /* n */ (children, any(parent, stat = 'x')))",
        "off(any(children, stat = 'x') /* n */)",
        "off(any(children, any(/* n */ parent, stat = 'x') and #n))",
        "off(any(children, stat = 'x' /* n */))",
        "off(none(prop('k'), value > 1 /* n */ and #a = 2))",
        "any(children, raw_hex('syntax', '7a') /* n */)",
        "not stat = 'x' /* n */",
    ] {
        let mut query = open(&format!("@block and {typed} and #b"));
        let (error, invalid) = (errors(&query), query.is_invalid());
        assert_eq!(invalid, !typed.starts_with("off"), "{typed}");
        for to in ["c", "d"] {
            change_last(&mut query, to);
            let saved = save(&query);
            let wanted = typed.replace("[[n]]", "#n");
            let saved_as = saved.replace("[[n]]", "#n");
            assert_eq!(saved_as, format!("@block and {wanted} and [[{to}]]"));
            query = open(&saved);
            assert_eq!(errors(&query), error, "{typed}");
        }
    }
    // By itself the inner `off` is no refused condition, so this is a capsule.
    let twice = open("@block and off(any(children, off(stat = 'x') /* n */)) and #b");
    let text = [("off(stat = 'x') /* n */".to_string(), true)];
    assert_eq!(kept(&twice.filter), text);
    assert_eq!(kept(&open(&save(&twice)).filter), text);
    let page = "@page and near(/* n */ name = 'a', 2, 'out') and off(near(stat = 'x' or name = 'b' /* n */, 2)) and name = 'c'";
    assert_eq!(
        save(&open(page)),
        page.replacen("/* n */ ", "", 1),
        "a condition Tine reads has no place for a note"
    );
    // What is switched off inside a condition does not stop that condition.
    let runs = open("@block and any(children, #n or off(stat = 'x') /* n */) and #b");
    assert!(!runs.is_invalid());
    assert_eq!(kept(&runs.filter), [("stat = 'x'".to_string(), true)]);
}

/// Behind `not` and at the start of the text a kept condition has its brackets
/// where the parser would read the text without them as something else.
#[test]
fn a_kept_condition_that_begins_with_a_note_reads_back_where_it_is_printed() {
    let test = "value between 'a' and 'b'";
    for note in [
        "",
        "/* n */ ",
        "/* n */ /* value */",
        "-- n\n",
        "-- n\n/* m */ ",
    ] {
        for (before, after) in [("off(", ")"), ("", "")] {
            for condition in [test, "VALUE LIKE 5", "stat = 'x'"] {
                let typed = format!("{before}any(prop('k'), not ({note}{condition})){after}");
                let mut query = parse(&format!("{typed} and #b"));
                let (first, error) = (query.clone(), errors(&query));
                assert_eq!(kept(&first.filter).len(), 1, "{typed}");
                for _ in 0..2 {
                    change_last(&mut query, "b");
                    query = parse(&print(&query, PrintDialect::Tql).unwrap());
                    assert_eq!(kept(&query.filter), kept(&first.filter), "{typed}");
                    assert_eq!(errors(&query), error, "{typed}");
                    let saved = open(&save(&query));
                    assert_eq!(kept(&saved.filter), kept(&first.filter), "{typed}");
                    assert_eq!(saved.is_invalid(), first.is_invalid(), "{typed}");
                }
            }
        }
    }
    // A line that begins with a note would be a switched-off line.
    for typed in ["(-- n\nstat = 'x') and [[b]]", "(-- n\nstat = 'x')"] {
        let query = parse(typed);
        assert_eq!(
            kept(&query.filter),
            [("-- n\nstat = 'x'".to_string(), false)]
        );
        assert_eq!(print(&query, PrintDialect::Tql).unwrap(), typed);
    }
}

#[test]
fn printing_kept_conditions_takes_time_in_proportion_to_their_length() {
    let time = |bytes: usize| {
        let line = "stat = 'x'";
        let query = parse(&vec![line; bytes / (line.len() + 5)].join(" and "));
        let start = std::time::Instant::now();
        let text = print(&query, PrintDialect::Tql).unwrap();
        assert!(!text.contains("raw_hex"));
        start.elapsed()
    };
    let mut best = (time(4_000), time(32_000));
    for _ in 0..10 {
        if best.1 < best.0 * 16 {
            break;
        }
        best = (best.0.min(time(4_000)), best.1.min(time(32_000)));
    }
    assert!(best.1 < best.0 * 16, "{best:?}");
}

/// The box of a query edited as text is left with `text` in it: what is written.
fn leave_box(text: &str, options: &str) -> Result<String, Diagnostic> {
    let (dialect, argument) = leave_box_of(PrintDialect::TqlMacro, text, options)?;
    assert_eq!(dialect, PrintDialect::TqlMacro);
    // From a `{{query}}` the same is written, unless Logseq's language says it.
    let (dialect, from_og) = leave_box_of(PrintDialect::Og, text, options)?;
    if dialect == PrintDialect::TqlMacro {
        assert_eq!(from_og, argument, "{text}");
    } else {
        let today = JournalDate::from_ordinal(20260904);
        let read = parse_query_input(&from_og, QueryInput::MacroQuery, today, &()).0;
        assert!(!typed(text).is_invalid() && !read.is_invalid(), "{text}");
        let meant = typed(text).normalized();
        assert_eq!(read.normalized().filter, meant.filter, "{text}: {from_og}");
        assert_eq!(read.anchor, meant.anchor, "{text}: {from_og}");
        assert_eq!(read.source.og_options(), options);
        let raw = format!("before {{{{query {from_og}}}}} after");
        let found = crate::query_macro_extents(&raw);
        assert_eq!(found.len(), 1, "{raw}");
        assert_eq!(&raw[found[0].end..], " after");
    }
    Ok(argument)
}

fn leave_box_of(
    stands_in: PrintDialect,
    text: &str,
    options: &str,
) -> Result<(PrintDialect, String), Diagnostic> {
    let mut query = typed(text);
    if let Source::Tql { og_options, .. } = &mut query.source {
        *og_options = options.to_string();
    }
    print_typed(
        &query,
        &ViewSettings::default(),
        stands_in,
        &JournalFormat::default(),
        tine_text::bound::parse_inline_bounded,
    )
}

/// What the box of `query` shows.
fn shown(query: &Query) -> String {
    print(query, PrintDialect::Tql).unwrap()
}

fn typed(text: &str) -> Query {
    let today = JournalDate::from_ordinal(20260904);
    parse_query_input(text, QueryInput::Tql, today, &()).0
}

/// Texts with a mistake: those a macro holds as typed (true), and those it does not (false).
const LEFT: &[(bool, &str)] = &[
    (true, "#a and"),
    (true, "(#a"),
    (true, "@page and ("),
    (true, "stat = 'x'"),
    (true, "#b and   stat = 'x'"),
    (true, "true and"),
    (true, "cont\u{e9}nt = '\u{732b} it''s' and #b"),
    (true, "#b and stat = 'raw_hex(1)'"),
    (true, "#b and stat = 'raw_hex(''syntax'', ''7a'')'"),
    (false, "#a and {"),
    (false, "content = 'x"),
    (false, "content = 'x  "),
    (false, " content = 'x\n "),
    (false, "#it's and #b"),
    (false, "#a and [[b"),
    (false, "#a }} b"),
    (false, "#a } b"),
    (false, "#a and\n#b and"),
    (false, "#a\n-- and #b\nand"),
    (false, "#a\r\nand"),
    (false, "[[a]] and"),
    (false, "#a {:title \"x\"}"),
    // What reads as a capsule itself, whole or in part.
    (false, "raw_hex('syntax', '2361')"),
    (false, "raw_hex('syntax', '')"),
    (
        false,
        "raw_hex('syntax', '7261775f686578282773796e746178272c202732333631272729')",
    ),
    (false, "raw_hex('syntax', '7a') and #b"),
    (false, "#b and raw_hex('nonsense', '61')"),
    (false, "RAW_HEX('syntax', '7a') and #b and stat = 5"),
];

/// A text with a mistake comes back from its block to the letter, with the same
/// error and no condition that could run, whatever is in it, and nothing of it
/// is left beside the macro.
#[test]
fn a_text_left_in_its_box_comes_back_as_typed_with_its_error() {
    for &(as_typed, text) in LEFT {
        for options in ["", "{:title \"T\"}"] {
            assert!(typed(text).is_invalid(), "{text}");
            let argument = leave_box(text, options).unwrap_or_else(|e| panic!("{text}: {e:?}"));
            let kept = argument.strip_suffix(options).unwrap().trim_end();
            assert_eq!(kept == text, as_typed, "{text}: {argument}");
            let raw = format!("before {{{{tine-query {argument}}}}} after");
            let found = crate::query_macro_extents(&raw);
            assert_eq!(found.len(), 1, "{raw}");
            assert_eq!(found[0].argument, argument);
            assert_eq!(&raw[found[0].end..], " after");
            let read = open(&argument);
            assert!(read.is_invalid(), "{text}");
            assert_eq!(read.source.og_options(), options);
            assert_eq!(errors(&read), errors(&typed(text)), "{text}");
            assert_eq!(shown(&read), text);
            // An edit of its title or view writes the same again.
            assert_eq!(keep(&read).unwrap(), argument);
        }
    }
}

/// `query` with its text kept, as an edit of its title or view writes it.
fn keep(query: &Query) -> Result<String, Diagnostic> {
    query_print(
        query,
        &ViewSettings::default(),
        PrintDialect::TqlMacro,
        true,
        &JournalFormat::default(),
        tine_text::bound::parse_inline_bounded,
    )
}

/// A capsule never runs, however it is written, whatever stands in it and
/// whichever reader it is given to.
#[test]
fn a_capsule_is_refused_wherever_it_is_read() {
    let today = JournalDate::from_ordinal(20260904);
    for held in [
        "#a",
        "",
        "true",
        "@page",
        "content = 'a}b'",
        "#a and",
        "#a or #b",
    ] {
        let hex = encode_raw_hex(held);
        for form in [
            format!("raw_hex('syntax', '{hex}')"),
            format!("raw_hex('syntax','{hex}')"),
            format!("(raw_hex('syntax', '{hex}'))"),
            format!("@block and raw_hex('syntax', '{hex}')"),
            format!("raw_hex('syntax', '{hex}') {{:title \"T\"}}"),
        ] {
            for input in [QueryInput::Tql, QueryInput::MacroTql] {
                let query = parse_query_input(&form, input, today, &()).0;
                assert!(query.is_invalid(), "{form}");
                // Nor does anything written from it.
                for dialect in [PrintDialect::TqlMacro, PrintDialect::Og] {
                    if let Ok(saved) = print(&query, dialect) {
                        assert!(open(&saved).is_invalid(), "{form}: {saved}");
                    }
                }
            }
        }
        let read = open(&format!("raw_hex('syntax', '{hex}')"));
        assert_eq!(shown(&read), held);
        assert_eq!(read.filter, Filter::False);
        assert!(print(&read, PrintDialect::TqlMacro).is_err());
    }
}

/// A text without a mistake is never written as hex when it has a spelling the
/// macro can hold. One that has none does not run, and says which sign it is.
#[test]
fn a_text_without_a_mistake_is_spelled_for_its_macro_or_says_what_stops_it() {
    for (text, saved) in [
        ("#a", "@block and [[a]]"),
        ("#a\nand #b", "@block and [[a]] and [[b]]"),
        ("#a\n-- and #b", "@block and [[a]] and off([[b]])"),
        ("[[a]] or #b", "@block and [[a]] or [[b]]"),
        ("#{a", "@block and [[{a]]"),
        (
            "content = 'raw_hex(1)'\nand #b",
            "@block and content = 'raw_hex(1)' and [[b]]",
        ),
    ] {
        assert_eq!(leave_box(text, "").unwrap(), saved);
        assert!(!open(saved).is_invalid());
    }
    for (text, sign, at) in [
        ("content = 'a}b'", "`}`", 12),
        ("#b\nand /* } */ content = 'a}b'", "`}`", 27),
        ("#b and [[c}d]]", "`}`", 10),
        ("content = 'a#{b'", "`#{`", 12),
        ("content = 'a\nb'", "a line end", 12),
        ("content = 'a, [[b]]tail'", "`[[` behind a comma", 14),
        ("content like '%a}b%'", "`}`", 16),
        ("content like '%#{x%'", "`#{`", 15),
        ("prop('k') = 'a}b'", "`}`", 14),
    ] {
        assert!(!typed(text).is_invalid(), "{text}");
        let saved = leave_box(text, "").unwrap();
        assert!(saved.starts_with("raw_hex('syntax', '"), "{text}: {saved}");
        let read = open(&saved);
        assert!(read.is_invalid(), "{text}");
        assert_eq!(shown(&read), text);
        let [why] = &read.diagnostics[..] else {
            panic!("{:?}", read.diagnostics)
        };
        assert!(why.message.contains(sign), "{text}: {}", why.message);
        assert_eq!(why.span.unwrap().start, at, "{text}");
    }
}

/// Every text of up to three of these pieces: with a mistake it comes back to the
/// letter and does not run, without one it runs as typed or does not run at all.
#[test]
fn every_text_of_awkward_pieces_is_kept_or_runs_as_typed() {
    const PIECES: [&str; 15] = [
        "#a",
        " and ",
        " or #b",
        "content = 'x'",
        "content = 'a}b'",
        "stat = 5",
        "'",
        "[[c]]",
        "[[",
        "}",
        "{:title \"x\"}",
        "\n",
        "\n-- and #d\n",
        "raw_hex('syntax', '2361')",
        "/* raw_hex */",
    ];
    let one = || PIECES.into_iter().chain([""]);
    for text in one().flat_map(|a| one().flat_map(move |b| one().map(move |c| [a, b, c].concat())))
    {
        let query = typed(&text);
        let saved = leave_box(&text, "").unwrap_or_else(|e| panic!("{text:?}: {e:?}"));
        let read = open(&saved);
        if query.is_invalid() || read.is_invalid() {
            assert!(read.is_invalid(), "{text:?}: {saved}");
            let whole = saved.starts_with("raw_hex('syntax', '") && shown(&read) == text;
            assert!(whole || shown(&read) == text.trim(), "{text:?}: {saved}");
            if !query.is_invalid() {
                assert!(print(&query, PrintDialect::TqlMacro).is_err(), "{text:?}");
            }
        } else {
            assert_eq!(read.normalized().filter, query.normalized().filter);
        }
    }
}

#[test]
fn blanks_around_a_text_that_stands_as_typed_are_no_part_of_it() {
    assert_eq!(leave_box(" #a and \n", "").unwrap(), "#a and");
    assert_eq!(
        leave_box("#a and ", "{:title \"T\"}").unwrap(),
        "#a and {:title \"T\"}"
    );
}

#[test]
fn a_text_too_long_for_a_block_is_refused() {
    let long = format!("#a and\n{}", "x".repeat(crate::QUERY_SOURCE_MAX_BYTES / 2));
    assert_eq!(leave_box(&long, "").unwrap_err().kind, DiagnosticKind::Size);
}

/// A new title or display setting writes the query as its file has it, or nothing:
/// what runs is never coded, and a condition that is refused stays one of several.
#[test]
fn an_edit_of_the_title_keeps_the_text_of_the_file_or_is_refused() {
    let retitled = |argument: &str| {
        let mut query = open(argument);
        if let Source::Tql { og_options, .. } = &mut query.source {
            *og_options = "{:title \"T\"}".to_string();
        }
        keep(&query)
    };
    for runs in [
        "@block and content = 'a}b'",
        "@block and content = 'a#{b'",
        "[[a]] and #b",
        "@block and any(children, [[a]])",
    ] {
        assert!(!open(runs).is_invalid(), "{runs}");
        assert!(retitled(runs).is_err(), "{runs}: {:?}", retitled(runs));
    }
    for stands in [
        "@block and #b and raw_hex('syntax', '2361')",
        "@block and [[b]] and raw_hex('syntax', '636f6e74656e74203d202778')",
        "@block and   #a  or #b",
        "#a and",
    ] {
        let expected = format!("{stands} {{:title \"T\"}}");
        assert_eq!(retitled(stands).unwrap(), expected);
    }
}

/// Whatever stops the Logseq spelling of a text typed in a `{{query}}`, the text is kept.
#[test]
fn a_text_that_a_logseq_query_cannot_hold_is_kept_in_coded_form() {
    for text in [
        "content like '%a}b%'",
        "content like '%#{x%'",
        "prop('k') = 'a}b'",
    ] {
        let format = JournalFormat::default();
        let view = ViewSettings::default();
        assert!(crate::print::og_expressible(&typed(text), &view, &format));
        let (dialect, argument) = leave_box_of(PrintDialect::Og, text, "").unwrap();
        assert_eq!(dialect, PrintDialect::TqlMacro);
        assert_eq!(shown(&open(&argument)), text);
    }
    let (dialect, argument) = leave_box_of(PrintDialect::Og, "[[a]]", "").unwrap();
    assert_eq!((dialect, argument.as_str()), (PrintDialect::Og, "[[a]]"));
    // A `{{tine-query}}` has flat options (`macro_safe`), so beside a map in the map of a
    // Logseq query only what stays in that query is written.
    let nested = "{:title \"T\" :x {:a 1}}";
    let kept = leave_box_of(PrintDialect::Og, "#a", nested).unwrap();
    assert_eq!(kept, (PrintDialect::Og, format!("(and [[a]]) {nested}")));
    assert!(leave_box_of(PrintDialect::Og, "#a and", nested).is_err());
}

//! What the text of one block means and how it is drawn (P5), and the form it gets when the cursor leaves it (P4).
use page::{
    CountedFrom, DateKind, Day, Directory, Kind, Look, MarkKind, Moment, Patch, Priority, PropertyName, Repeat,
    Settings, State, Time, Unit, When, beginning, card_of, file_form, meaning, name_in_list, paint, read, set_date,
    set_priority, set_property, set_state, start_clock, stop_clock, visible, write,
};
use rules::{Block, BlockId, Edit, Page, PageId, Pages, Stamp, Stamps, apply};
use std::sync::Arc;

const PAGE: PageId = PageId(Stamp::new(1, 1_000_000));

fn block(text: &str) -> Block {
    Block::new(BlockId(Stamp::new(9, 0)), 0, text.to_owned(), Stamp::new(9, 1))
}

#[test]
fn a_task() {
    let text = "## TODO [#A] Water the beds\ncollapsed:: true\nprice:: 5\n:LOGBOOK:\nCLOCK: [2026-12-10 Thu 14:00:05]\nCLOCK: [2026-12-09 Wed 14:00]--[2026-12-09 Wed 15:00] =>  01:00\n:END:";
    let said = meaning(&block(text), Kind::Markdown);
    assert_eq!(said.state, Some((State::Todo, 3..7)));
    assert_eq!(&text[said.priority.clone().unwrap()], "[#A]");
    assert_eq!((said.heading, &text[said.title..][..5]), (Some(2), "Water"));
    assert!(said.folded());
    let lines: Vec<_> =
        said.property_lines().iter().map(|p| (p.spelled.as_str(), p.value.as_str(), &text[p.line.clone()])).collect();
    assert_eq!(lines, [("collapsed", "true", "collapsed:: true"), ("price", "5", "price:: 5")]);
    assert!(text[said.records[0].clone()].starts_with(":LOGBOOK:") && text[said.records[0].clone()].ends_with(":END:"));
    let time = |day, hour, second| Moment { day: page::Day::new(2026, 12, day).unwrap(), hour, minute: 0, second };
    let clocks: Vec<_> = said.clocks.iter().map(|c| (c.from, c.to)).collect();
    assert_eq!(clocks, [(time(10, 14, 5), None), (time(9, 14, 0), Some(time(9, 15, 0)))]);
    assert_eq!(visible(&block(text), Kind::Markdown), "## TODO [#A] Water the beds\nprice:: 5");
}

/// A name taken from a block reads as one sees the block (chapter 10).
#[test]
fn how_a_block_is_called() {
    let cases = [
        ("a **bold** word with [[Oak]]\nmore", "a bold word with Oak"),
        ("## TODO [#A] Water ==the== beds\nprice:: 5", "TODO [#A] Water the beds"),
        ("id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n*late* line", "late line"),
        ("\nsecond", ""),
        ("", ""),
        ("3 * 4 * 5", "3 * 4 * 5"),
    ];
    for (text, called) in cases {
        assert_eq!(beginning(&block(text), Kind::Markdown), called, "{text}");
    }
}

/// By what a list is sorted (chapter 02).
#[test]
fn the_name_of_a_block_in_a_list() {
    let cases = [
        ("a **bold** word with [[Oak]]\nmore", Kind::Markdown, "a bold word with Oak"),
        ("## TODO [#A] Water ==the== beds\nprice:: 5", Kind::Markdown, "Water the beds"),
        ("DONE [Heat](https://a.example)", Kind::Markdown, "Heat"),
        ("id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\nauthor:: Eco\n*Baudolino*", Kind::Markdown, "Baudolino"),
        ("\nSCHEDULED: <2026-08-01 Sat>\nthen", Kind::Markdown, "then"),
        ("\nsecond", Kind::Markdown, "second"),
        ("author:: Eco", Kind::Markdown, ""),
        ("", Kind::Markdown, ""),
        ("DONE [#B] /Solaris/\n:PROPERTIES:\n:by: Lem\n:END:", Kind::Org, "Solaris"),
    ];
    for (text, kind, name) in cases {
        assert_eq!(name_in_list(&block(text), kind), name, "{text}");
    }
    let long = "word ".repeat(40);
    assert_eq!(name_in_list(&block(&long), Kind::Markdown), long.trim());
}

#[test]
fn what_is_hidden() {
    let cases = [
        ("a\nid:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\nb", Kind::Markdown, "a\nb"),
        ("id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\nb", Kind::Markdown, "b"),
        ("id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001", Kind::Markdown, ""),
        ("a\nid:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\ncollapsed:: true", Kind::Markdown, "a"),
        ("a\ntine.author:: Vera", Kind::Markdown, "a"),
        ("a\ntine.author::  ", Kind::Markdown, "a"),
        (
            "a\nheading:: 2\nbackground-color:: red\nquery-table:: true\nTine_X:: 1\ntine.type:: date",
            Kind::Markdown,
            "a\nTine_X:: 1",
        ),
        ("a\n:PROPERTIES:\n:id: 12\n:collapsed: true\n:END:\nb", Kind::Org, "a\nb"),
        ("a\n:PROPERTIES:\n:id: 12\n:price: 5\n:END:\nb", Kind::Org, "a\n:PROPERTIES:\n:price: 5\n:END:\nb"),
        ("```\nid:: 5\n```", Kind::Markdown, "```\nid:: 5\n```"),
    ];
    for (text, kind, shown) in cases {
        assert_eq!(visible(&block(text), kind), shown, "{text:?}");
    }
}

#[test]
fn where_a_line_is_broken_instead_of_the_block() {
    for (text, inside) in
        [("```js\nlet x\n```\nafter", "let x\n"), ("a\n```\nopen\nstill", "open\nstill"), ("plain", "")]
    {
        let code = meaning(&block(text), Kind::Markdown).code;
        assert_eq!(code.first().map_or("", |c| &text[c.body.clone()]), inside, "{text:?}");
        assert!(code.len() < 2);
    }
}

#[test]
fn marks() {
    let shown = |text: &str, kind| -> Vec<(String, MarkKind)> {
        paint(&block(text), kind).into_iter().map(|m| (text[m.from..m.to].to_owned(), m.kind)).collect()
    };
    let md = |text| shown(text, Kind::Markdown);
    let sign = |s: &str| (s.to_owned(), MarkKind::Sign);
    assert_eq!(md("plain"), []);
    assert_eq!(md("a **b**"), [("**b**".into(), MarkKind::Bold), sign("**"), sign("**")]);
    assert_eq!(md("`x`"), [("`x`".into(), MarkKind::Code), sign("`"), sign("`")]);
    let embed = MarkKind::PageLink("Čaj".into());
    assert_eq!(md("{{embed [[Čaj]]}}"), [("{{embed [[Čaj]]}}".into(), embed), sign("{{embed [["), sign("]]}}")]);
    assert_eq!(md("[[Čaj]]"), [("[[Čaj]]".into(), MarkKind::PageLink("Čaj".into())), sign("[["), sign("]]")]);
    assert_eq!(
        md("[see]([[A]])"),
        [("[see]([[A]])".into(), MarkKind::PageLink("A".into())), sign("["), sign("]([[A]])")]
    );
    assert_eq!(md("#tag"), [("#tag".into(), MarkKind::Tag("tag".into()))]);
    assert_eq!(
        md("#[[two words]]"),
        [("#[[two words]]".into(), MarkKind::Tag("two words".into())), sign("[["), sign("]]")]
    );
    let id = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";
    let reference = format!("(({id}))");
    assert_eq!(md(&reference)[0].1, MarkKind::BlockLink(id.into()));
    assert_eq!(md("((ab-c))"), [], "words between brackets, as in Logseq");
    assert_eq!(md("http://x.y")[0].1, MarkKind::Address("http://x.y".into()));
    assert_eq!(md("[Ada](mailto:ada@x.y)")[0].1, MarkKind::Address("mailto:ada@x.y".into()));
    assert_eq!(
        md("to <ada@x.y>"),
        [("<ada@x.y>".into(), MarkKind::Address("mailto:ada@x.y".into())), sign("<"), sign(">")]
    );
    assert_eq!(md("## Hi")[..2], [("## Hi".into(), MarkKind::Heading(2)), sign("## ")]);
    assert_eq!(md("DONE x"), [("DONE".into(), MarkKind::State(State::Done))]);
    assert_eq!(md("a\n```\nb\n```")[0].1, MarkKind::CodeBlock);
    assert_eq!(
        md("a\nprice:: 5"),
        [("price:: 5".into(), MarkKind::Property), ("price".into(), MarkKind::PropertyName)]
    );
    assert_eq!(shown("*b* [[id:12]]", Kind::Org)[0].1, MarkKind::Bold);
    assert_eq!(shown(&format!("[[id:{id}]]"), Kind::Org)[0].1, MarkKind::BlockLink(id.into()));
    assert_eq!(md(&"x".repeat(100_001))[0].1, MarkKind::Plain);
}

#[test]
fn a_blocks_own_look() {
    let look = |text: &str, kind| {
        let look = meaning(&block(text), kind).look();
        (look.ground.map(|g| (g.color, g.is_dark)), look.heading)
    };
    let md = |text| look(text, Kind::Markdown);
    assert_eq!(
        md("a\nbackground-color:: red\nheading:: true"),
        (Some(("var(--ls-highlight-color-red)".into(), None)), Some(0))
    );
    assert_eq!(md("a\nbackground-color:: #533e7d"), (Some(("#533e7d".into(), Some(true))), None));
    assert_eq!(md("a\nbackground-color:: red; position: fixed\nheading:: 9"), (None, None));
    assert_eq!(md("## a\nheading:: true"), (None, None)); // its signs say it
    assert_eq!(look("a\n:PROPERTIES:\n:heading: 2\n:END:", Kind::Org), (None, Some(2)));
}

/// The page with its second block typed in, and with that block left.
fn left(source: &str, typed: &str) -> (Pages, Pages, Edit, Vec<BlockId>) {
    let row = read(source.as_bytes(), Kind::Markdown, &mut Stamps::of(1)).row;
    let mut row = row;
    row[1] = Arc::new(Block::new(row[1].id, row[1].depth, typed.to_owned(), Stamp::new(9, 0)));
    let mut directory = Directory::new(&Settings::default());
    let page = Page::of(PAGE, "a".into(), "pages/a.md", row);
    directory.read(&page, card_of(&page));
    let (edit, apart) = file_form(&page, page.row()[1].id, Some(&directory), &mut Stamps::of(5));
    let mut pages = Pages::default();
    pages.put(Arc::new(page));
    let after = apply(&pages, &edit);
    (pages, after, edit, apart)
}

fn outline(pages: &Pages) -> String {
    let lines = pages.get(PAGE).unwrap().blocks().map(|b| format!("{}{}\n", "  ".repeat(b.depth.into()), b.text()));
    lines.collect()
}

#[test]
fn a_block_that_is_left_gets_its_file_form() {
    let cases = [
        ("plain", "plain\n  under\nlast\n"),
        ("a\n- milk", "a\n  milk\n  under\nlast\n"),
        ("a\n- milk\n\t- skimmed\n- eggs", "a\n  milk\n    skimmed\n  eggs\n  under\nlast\n"),
        ("a\nmore\n# Head\ntext", "a\nmore\n  # Head\ntext\n  under\nlast\n"),
        ("a\n\n", "a\n  under\nlast\n"),
        ("```\n- no block\n```", "```\n- no block\n```\n  under\nlast\n"),
        ("a\nid:: 12", "a\nid: 12\n  under\nlast\n"),
        (
            "a\nid:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001",
            "a\nid:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n  under\nlast\n",
        ),
    ];
    for (typed, wanted) in cases {
        let (_, after, ..) = left("- x\n\t- under\n- last\n", typed);
        assert_eq!(outline(&after), wanted, "{typed:?}");
    }
}

#[test]
fn an_id_of_another_block_is_taken_apart() {
    let source = "- x\n- y\n  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n";
    let (_, after, _, apart) = left(source, "x\nid:: 6A3F0C1E-0001-4c2b-9d5a-7e10b2c40001");
    assert_eq!(apart.len(), 1);
    assert!(outline(&after).starts_with("x\nid: 6A3F"));
    let twins = "- x\n  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n- y\n  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n";
    let row = read(twins.as_bytes(), Kind::Markdown, &mut Stamps::of(1)).row;
    let page = Page::of(PAGE, "a".into(), "pages/a.md", row);
    let mut directory = Directory::new(&Settings::default());
    directory.read(&page, card_of(&page));
    let (edit, _) = file_form(&page, page.row()[1].id, Some(&directory), &mut Stamps::of(5));
    assert!(edit.is_empty(), "two that came so from a file stay so");
}

#[test]
fn leaving_and_saving_give_the_same_blocks() {
    let typed = [
        "a\n- milk\n\t- skimmed\n- eggs",
        "- a",
        "a\n\n\n- b\n\n",
        "a\n```\n- b\n```\n- c",
        "\n- b",
        "a\n  - b\n- c\n    - d",
        "a\n-\n- \nb",
        "a\n- b\n  more\n  - c",
        "TODO a\n- DONE b\n  id:: x",
    ];
    for typed in typed {
        let (before, after, ..) = left("- x\n\t- under\n\t\t- deeper\n- last\n", typed);
        let done = write(before.get(PAGE).unwrap(), &Look::new(Kind::Markdown), &mut Stamps::of(6)).unwrap();
        let says = |b: &Arc<Block>| {
            (b.id, b.depth, b.text().replace("id:: x", "id: x"), b.letters(0..b.text().len()).first().copied())
        };
        let left: Vec<_> = after.get(PAGE).unwrap().blocks().map(says).collect();
        assert_eq!(left, done.row[1..].iter().map(says).collect::<Vec<_>>(), "{typed:?}");
        let again = file_form(after.get(PAGE).unwrap(), left[0].0, None, &mut Stamps::of(7)).0;
        assert_eq!(again, Edit::default(), "{typed:?}: once is enough");
    }
}

fn patched(text: &str, patches: impl IntoIterator<Item = Patch, IntoIter: DoubleEndedIterator>) -> String {
    let mut text = text.to_owned();
    for patch in patches.into_iter().rev() {
        text.replace_range(patch.part, &patch.text);
    }
    text
}

#[test]
fn a_state_is_set() {
    let cases = [
        ("a", Some(State::Todo), "TODO a"),
        ("TODO a", Some(State::Done), "DONE a"),
        ("TODO a", None, "a"),
        ("TODO", None, ""),
        ("## [#A] a", Some(State::Doing), "## DOING [#A] a"),
        ("## TODO a", None, "## a"),
        ("", Some(State::Todo), "TODO "),
        ("a\nprice:: 5", Some(State::Todo), "TODO a\nprice:: 5"),
    ];
    for (text, state, wanted) in cases {
        assert_eq!(patched(text, set_state(&block(text), Kind::Markdown, state)), wanted);
    }
}

#[test]
fn a_property_is_set_and_taken_away() {
    let cases = [
        ("a", "a\ncollapsed:: true"),
        ("a\nmore", "a\ncollapsed:: true\nmore"),
        ("a\nprice:: 5\nmore", "a\nprice:: 5\ncollapsed:: true\nmore"),
        ("a\nSCHEDULED: <2026-12-10 Thu>", "a\nSCHEDULED: <2026-12-10 Thu>\ncollapsed:: true"),
        ("```\ncode\n```", "collapsed:: true\n```\ncode\n```"),
        ("| a |\n|---|\n| 1 |", "collapsed:: true\n| a |\n|---|\n| 1 |"),
        ("words\n| a |\n|---|\n| 1 |", "words\ncollapsed:: true\n| a |\n|---|\n| 1 |"),
        ("", "\ncollapsed:: true"),
    ];
    for (text, wanted) in cases {
        let with =
            patched(text, set_property(&block(text), Kind::Markdown, &PropertyName::of("collapsed"), Some("true")));
        assert_eq!(with, wanted);
        assert!(meaning(&block(&with), Kind::Markdown).folded(), "{with:?}");
        assert_eq!(set_property(&block(&with), Kind::Markdown, &PropertyName::of("collapsed"), Some("true")), []);
        assert_eq!(
            patched(&with, set_property(&block(&with), Kind::Markdown, &PropertyName::of("collapsed"), None)),
            text
        );
    }
    let with = patched("a\nb", set_property(&block("a\nb"), Kind::Org, &PropertyName::of("collapsed"), Some("true")));
    assert_eq!(with, "a\n:PROPERTIES:\n:collapsed: true\n:END:\nb");
    let table = "| a |\n|---|\n| 1 |";
    let with_table = patched(table, set_property(&block(table), Kind::Org, &PropertyName::COLLAPSED, Some("true")));
    assert_eq!(with_table, "| a |\n|---|\n| 1 |\n:PROPERTIES:\n:collapsed: true\n:END:");
    let two = patched(&with, set_property(&block(&with), Kind::Org, &PropertyName::of("x"), Some("1")));
    assert_eq!(two, "a\n:PROPERTIES:\n:collapsed: true\n:x: 1\n:END:\nb");
    assert_eq!(patched(&with, set_property(&block(&with), Kind::Org, &PropertyName::of("collapsed"), None)), "a\nb");
}

#[test]
fn a_time_record_is_kept() {
    let time = |hour, second| Moment { day: page::Day::new(2026, 7, 7).unwrap(), hour, minute: 30, second };
    let started =
        patched("DOING a\nprice:: 5", start_clock(&block("DOING a\nprice:: 5"), Kind::Markdown, time(14, 5), true));
    assert_eq!(started, "DOING a\nprice:: 5\n:LOGBOOK:\nCLOCK: [2026-07-07 Tue 14:30:05]\n:END:");
    let stopped = patched(&started, stop_clock(&block(&started), Kind::Markdown, time(15, 6), true));
    assert_eq!(
        stopped,
        "DOING a\nprice:: 5\n:LOGBOOK:\nCLOCK: [2026-07-07 Tue 14:30:05]--[2026-07-07 Tue 15:30:06] =>  01:00:01\n:END:"
    );
    assert_eq!(stop_clock(&block(&stopped), Kind::Markdown, time(15, 6), true), None);
    let again = patched(&stopped, start_clock(&block(&stopped), Kind::Markdown, time(16, 0), false));
    assert_eq!(meaning(&block(&again), Kind::Markdown).clocks.len(), 2);
}

#[test]
fn dates_and_what_belongs_to_a_block() {
    let text = "TODO a\nSCHEDULED: <2026-12-10 Thu>\nDEADLINE: <2026-12-12 Sat>\nprice:: 5\nwords\nsee DEADLINE: <2026-12-12 Sat>";
    let said = meaning(&block(text), Kind::Markdown);
    let dates: Vec<_> = said.dates.iter().map(|d| (d.name.as_page(), &text[d.line.clone()])).collect();
    assert_eq!(dates, [("scheduled", "SCHEDULED: <2026-12-10 Thu>"), ("deadline", "DEADLINE: <2026-12-12 Sat>")]);
    let own: String = said.own_lines(text).into_iter().map(|l| text[l].to_owned()).collect();
    assert_eq!(own, "\nSCHEDULED: <2026-12-10 Thu>\nDEADLINE: <2026-12-12 Sat>\nprice:: 5");
}

#[test]
fn a_date_is_put_where_it_counts() {
    let on = |day, time: Option<(u8, u8)>, repeat| When {
        day: page::Day::new(2026, 12, day).unwrap(),
        time: time.map(|(hour, minute)| Time { hour, minute }),
        repeat,
    };
    let weekly = Repeat { from: page::CountedFrom::Finished, every: 2, unit: Unit::Week };
    let (saturday, late) = (on(12, None, None), on(19, Some((17, 0)), Some(weekly)));
    let (scheduled, deadline) = (DateKind::Scheduled, DateKind::Deadline);
    let cases = [
        ("TODO a\narea:: garden", scheduled, Some(saturday), "TODO a\nSCHEDULED: <2026-12-12 Sat>\narea:: garden"),
        ("a\nmore", scheduled, Some(saturday), "a\nSCHEDULED: <2026-12-12 Sat>\nmore"),
        ("a", deadline, Some(late), "a\nDEADLINE: <2026-12-19 Sat 17:00 .+2w>"),
        (
            "a\nSCHEDULED: <2026-12-01 Tue>\nb",
            deadline,
            Some(saturday),
            "a\nSCHEDULED: <2026-12-01 Tue>\nDEADLINE: <2026-12-12 Sat>\nb",
        ),
        (
            "a\nDEADLINE: <2026-12-01 Tue>",
            scheduled,
            Some(saturday),
            "a\nSCHEDULED: <2026-12-12 Sat>\nDEADLINE: <2026-12-01 Tue>",
        ),
        (
            "a\nSCHEDULED: <2026-12-01 Tue 9:00 ++1d> words",
            scheduled,
            Some(saturday),
            "a\nSCHEDULED: <2026-12-12 Sat> words",
        ),
        // both in one line
        (
            "a\nSCHEDULED: <2026-12-01 Tue> DEADLINE: <2026-12-02 Wed>",
            deadline,
            Some(saturday),
            "a\nSCHEDULED: <2026-12-01 Tue> DEADLINE: <2026-12-12 Sat>",
        ),
        ("a\nSCHEDULED: <2026-12-01 Tue> DEADLINE: <2026-12-02 Wed>", scheduled, None, "a\nDEADLINE: <2026-12-02 Wed>"),
        (
            "a\nCLOSED: [2026-12-01 Tue 14:30]\nb",
            scheduled,
            Some(saturday),
            "a\nSCHEDULED: <2026-12-12 Sat>\nCLOSED: [2026-12-01 Tue 14:30]\nb",
        ),
        ("a\nSCHEDULED: <2026-12-01 Tue>\nb", scheduled, None, "a\nb"),
        ("a\nSCHEDULED: <2026-12-01 Tue>", scheduled, None, "a"),
        // only text
        ("a\nsee SCHEDULED: <2026-12-01 Tue>", scheduled, None, "a\nsee SCHEDULED: <2026-12-01 Tue>"),
        ("SCHEDULED: <2026-12-01 Tue>", scheduled, Some(saturday), "\nSCHEDULED: <2026-12-12 Sat>"),
        ("a\n```\nSCHEDULED: <2026-12-01 Tue>\n```", scheduled, None, "a\n```\nSCHEDULED: <2026-12-01 Tue>\n```"),
        ("```\ncode\n```", scheduled, Some(saturday), "\nSCHEDULED: <2026-12-12 Sat>\n```\ncode\n```"),
        ("> said", scheduled, Some(saturday), "\nSCHEDULED: <2026-12-12 Sat>\n> said"),
        ("", scheduled, Some(saturday), "\nSCHEDULED: <2026-12-12 Sat>"),
    ];
    for (before, which, when, after) in cases {
        let new = patched(before, set_date(&block(before), Kind::Markdown, which, when.as_ref()));
        assert_eq!(new, after, "{before:?}");
        // it is so already, and its file says the same
        assert_eq!(set_date(&block(&new), Kind::Markdown, which, when.as_ref()), [], "{new:?}");
        let found = meaning(&block(&new), Kind::Markdown);
        let found: Vec<_> = found.dates.iter().filter_map(|d| d.as_date()).filter(|d| d.0 == which).collect();
        assert_eq!(found, when.map(|w| (which, w)).into_iter().collect::<Vec<_>>(), "{new:?}");
        assert!(left("- x\n", &new).2.is_empty(), "{new:?}");
    }
    let org = "a\n:PROPERTIES:\n:x: 5\n:END:";
    let new = set_date(&block(org), Kind::Org, scheduled, Some(&saturday));
    assert_eq!(patched(org, new), "a\nSCHEDULED: <2026-12-12 Sat>\n:PROPERTIES:\n:x: 5\n:END:");
}

/// Q38: what Logseq takes for a date is one here too, and what isn't understood in it stays.
#[test]
fn dates_written_otherwise() {
    let day = |d| Day::new(2026, 7, d).unwrap();
    let two = Some(Time { hour: 14, minute: 0 });
    let weekly = Some(Repeat { from: CountedFrom::Planned, every: 1, unit: Unit::Week });
    // as written; what it says; on the next day, at four, each two weeks
    let cases = [
        ("2026-07-07 Tue 14:00-15:30", two, None, "2026-07-08 Wed 16:00-17:30 +2w"),
        ("2026-07-07 Tue 14:00-15:30 +1w", two, weekly, "2026-07-08 Wed 16:00-17:30 +2w"),
        ("2026-07-07 Tue -3d", None, None, "2026-07-08 Wed 16:00 +2w -3d"),
        ("2026-07-07 Tue +1w -3d", None, weekly, "2026-07-08 Wed 16:00 +2w -3d"),
        ("2026-07-07 Tue 14:00 +1w -3d", two, weekly, "2026-07-08 Wed 16:00 +2w -3d"),
        ("2026-07-07 Tue +1w/3w", None, weekly, "2026-07-08 Wed 16:00 +2w"),
        ("2026-7-7 Di", None, None, "2026-07-08 Wed 16:00 +2w"),
    ];
    for (stamp, time, repeat, after) in cases {
        let text = format!("a\nDEADLINE: <{stamp}>\nb");
        let date = |text: &str| meaning(&block(text), Kind::Markdown).dates.first().and_then(|d| d.as_date());
        let is = When { day: day(7), time, repeat };
        assert_eq!(date(&text), Some((DateKind::Deadline, is)), "{stamp}");
        let set = |when| set_date(&block(&text), Kind::Markdown, DateKind::Deadline, Some(&when));
        assert_eq!(set(is), [], "{stamp}");
        let repeat = weekly.map(|weekly| Repeat { every: 2, ..weekly });
        let new = When { day: day(8), time: Some(Time { hour: 16, minute: 0 }), repeat };
        assert_eq!(patched(&text, set(new)), format!("a\nDEADLINE: <{after}>\nb"), "{stamp}");
    }
    for stamp in ["2026-07-07", "2026-07-07 +1w", "2026-07-07 Út"] {
        let text = format!("a\nDEADLINE: <{stamp}>");
        assert!(meaning(&block(&text), Kind::Markdown).dates.is_empty(), "{stamp}: for Logseq neither");
    }
}

#[test]
fn a_priority_stands_behind_the_state() {
    let cases = [
        ("TODO a", Some(Priority::A), "TODO [#A] a"),
        ("a", Some(Priority::B), "[#B] a"),
        ("## TODO a", Some(Priority::C), "## TODO [#C] a"),
        ("## a", Some(Priority::C), "## [#C] a"),
        ("TODO", Some(Priority::A), "TODO [#A]"),
        ("", Some(Priority::A), "[#A] "),
        ("TODO [#A] a", Some(Priority::B), "TODO [#B] a"),
        ("TODO [#A] a", None, "TODO a"),
        ("[#A] a [#B]", None, "a [#B]"),
        ("a [#B]", None, "a [#B]"),
        ("a [#B]", Some(Priority::A), "[#A] a [#B]"),
    ];
    for (before, priority, after) in cases {
        let new = patched(before, set_priority(&block(before), Kind::Markdown, priority));
        assert_eq!(new, after, "{before:?}");
        assert_eq!(set_priority(&block(&new), Kind::Markdown, priority), None, "{new:?}");
    }
}

#[test]
fn a_typed_date_goes_to_its_place_when_the_block_is_left() {
    let (sat, sun) = ("SCHEDULED: <2026-12-12 Sat>", "DEADLINE: <2026-12-13 Sun>");
    let cases = [
        (format!("a\nx:: 1\nmore\n{sat}"), format!("a\n{sat}\nx:: 1\nmore")),
        (format!("a\nmore\n{sun}\nb\n{sat} words"), format!("a\n{sat} words\n{sun}\nmore\nb")),
        (format!("a\n{sat}\nmore\n{sun}"), format!("a\n{sat}\n{sun}\nmore")),
        (format!("a\n{sun}\nmore\n{sat}"), format!("a\n{sat}\n{sun}\nmore")),
        (format!("a\nmore\n{sat} {sun}"), format!("a\n{sat} {sun}\nmore")),
        // there already, or only text
        (format!("a\n{sun}\n{sat}\nmore"), format!("a\n{sun}\n{sat}\nmore")),
        (format!("a\n```\n{sat}\n```"), format!("a\n```\n{sat}\n```")),
        (format!("{sat}\nmore"), format!("{sat}\nmore")),
        (format!("```\ncode\n```\n{sat}"), format!("```\ncode\n```\n{sat}")),
    ];
    for (typed, wanted) in cases {
        let (_, after, ..) = left("- x\n- last\n", &typed);
        assert_eq!(outline(&after), format!("{wanted}\nlast\n"), "{typed:?}");
    }
    let row = read(format!("- a\n  more\n  {sat}\n").as_bytes(), Kind::Markdown, &mut Stamps::of(1)).row;
    let page = Page::of(PAGE, "a".into(), "pages/a.md", row);
    assert!(
        file_form(&page, page.row()[1].id, None, &mut Stamps::of(5)).0.is_empty(),
        "one that came with a file stays"
    );
}

#[test]
fn a_property_that_stands_more_than_once() {
    let text = "a\nMy_Prop:: 1\nother:: x\nmy-prop:: 2";
    let set =
        |text: &str, kind, value| patched(text, set_property(&block(text), kind, &PropertyName::of("my prop"), value));
    assert_eq!(meaning(&block(text), Kind::Markdown).property(&PropertyName::of("my-prop")).unwrap().value, "2");
    assert_eq!(set(text, Kind::Markdown, Some("3")), "a\nMy_Prop:: 3\nother:: x\nmy-prop:: 3");
    assert_eq!(set(text, Kind::Markdown, None), "a\nother:: x");
    assert_eq!(set("my-prop:: 1\nmy-prop:: 2\na", Kind::Markdown, None), "a");
    // a date is none in the first line
    let dated = "my-prop:: 1\nDEADLINE: <2026-07-07 Tue>\n```\nb\n```";
    assert_eq!(set(dated, Kind::Markdown, None), "\nDEADLINE: <2026-07-07 Tue>\n```\nb\n```");
    let org = "a\n:PROPERTIES:\n:My_Prop: 1\n:my-prop: 2\n:END:\nb";
    assert_eq!(set(org, Kind::Org, Some("3")), "a\n:PROPERTIES:\n:My_Prop: 3\n:my-prop: 3\n:END:\nb");
    assert_eq!(set(org, Kind::Org, None), "a\nb");
    let empty = "a\n:PROPERTIES:\n:END:\nb";
    assert_eq!(set(empty, Kind::Org, Some("3")), "a\n:PROPERTIES:\n:my-prop: 3\n:END:\nb");
}

#[test]
fn when_it_was_closed_belongs_to_the_block() {
    let text = "DONE a\nCLOSED: [2026-07-07 Tue 14:00] SCHEDULED: <2026-07-07 Tue> call\nb";
    let said = meaning(&block(text), Kind::Org);
    assert_eq!(said.dates.iter().map(|d| d.name.as_page()).collect::<Vec<_>>(), ["closed", "scheduled"]);
    let own: String = said.own_lines(text).into_iter().map(|l| text[l].to_owned()).collect();
    assert_eq!(own, "\nCLOSED: [2026-07-07 Tue 14:00] SCHEDULED: <2026-07-07 Tue> call");
}

/// Below its first line a record would be read as part of the quote or of the code.
#[test]
fn a_clock_beside_a_quote_and_code() {
    let now = Moment { day: page::Day::new(2026, 7, 7).unwrap(), hour: 14, minute: 30, second: 5 };
    for text in ["DOING > a", "DOING > a\nb", "> a", "```\na\n```"] {
        let now = patched(text, start_clock(&block(text), Kind::Markdown, now, true));
        assert_eq!(meaning(&block(&now), Kind::Markdown).clocks.len(), 1, "{now}");
    }
}

/// The programs read a line with an id under a quote as what ends it, but no other property.
#[test]
fn what_stood_below_an_id_is_not_quoted_without_it() {
    let text = "> a\nid:: 1\np:: 2\n:LOGBOOK:\nx\n:END:";
    let now = patched(text, set_property(&block(text), Kind::Markdown, &PropertyName::ID, None));
    assert_eq!(now, "> a\n\np:: 2\n:LOGBOOK:\nx\n:END:");
    let said = meaning(&block(&now), Kind::Markdown);
    assert_eq!((said.values().count(), said.records.len()), (1, 1));
}

/// Two lines `---` with something between that is no property, also where the head has become a block.
#[test]
fn nothing_goes_between_the_lines_of_another_program() {
    let text = "---\na: 1\nwords\n---";
    let with = patched(text, set_property(&block(text), Kind::Markdown, &PropertyName::of("p"), Some("2")));
    assert_eq!(with, format!("p:: 2\n{text}"));
}

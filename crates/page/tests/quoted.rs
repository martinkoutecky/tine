//! What stands at a reference to a block (chapter 04).
use page::{
    Answer, Directory, GivenId, InItsPlace, Kind, MarkKind, Quotation, Settings, SlotKind, as_read, beginning, card_of,
    in_its_place, quoted, reference_at, slots,
};
use rules::{Block, BlockId, Page, PageId, Stamp};
use std::sync::Arc;

const ID: &str = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";
/// `a-1` and `A-1` stand for an id as programs give them.
fn with_ids(text: &str) -> String {
    text.replace("a-1", ID).replace("A-1", &ID.to_uppercase())
}
fn block(text: &str) -> Block {
    Block::new(BlockId(Stamp::new(9, 0)), 0, with_ids(text), Stamp::new(9, 1))
}
fn said(text: &str, kind: Kind) -> Quotation {
    quoted(&block(text), kind, &[])
}

#[test]
fn the_first_line_with_words() {
    let is = |text: &str, line: &str, more: bool| {
        let said = said(text, Kind::Markdown);
        assert_eq!((said.text.as_str(), said.more), (line, more), "{text}");
    };
    is("milk", "milk", false);
    is("milk\nid:: 5", "milk", false);
    is("id:: 5\nmilk", "milk", false);
    is("id:: 5\n\nmilk\nsalt", "milk", true);
    is("id:: 5", "", false);
    is("", "", false);
    is(
        "TODO [#A] milk\nSCHEDULED: <2026-12-10 Thu>\n:LOGBOOK:\nCLOCK: [2026-12-10 Thu 14:00:05]\n:END:",
        "TODO [#A] milk",
        false,
    );
    is("price:: 5\nmilk\nprice:: 6", "milk", false);
    is("```rust\nlet a;\nlet b;\n```", "let a;", true);
    is("#+BEGIN_QUOTE\nmilk\n#+END_QUOTE", "milk", false);
    is("$$a\nb$$ is\nx", "$$a\nb$$ is", true);
    let long = "é".repeat(3000);
    let cut = said(&long, Kind::Markdown);
    assert!(cut.more && cut.text.chars().count() == 500);
}

#[test]
fn it_looks_as_words_among_others() {
    let is = said("## DONE **a** ((a-1)) $1$", Kind::Markdown);
    let kinds: Vec<_> = is.marks.iter().map(|m| (&is.text[m.from..m.to], &m.kind)).collect();
    assert!(
        kinds.contains(&("**a**", &MarkKind::Bold)) && kinds.contains(&("DONE", &MarkKind::State(page::State::Done)))
    );
    assert!(!is.marks.iter().any(|m| matches!(m.kind, MarkKind::Heading(_))));
    assert_eq!(
        is.slots.iter().map(|s| &is.text[s.from..s.to]).collect::<Vec<_>>(),
        [with_ids("((a-1))").as_str(), "$1$"]
    );
    assert_eq!(is.plain().words, "DONE a … $1$");
    let ticked = |text: &str| said(text, Kind::Markdown).ticked;
    let states = ["DONE x", "CANCELED x", "CANCELLED x", "WAITING x", "x"];
    assert_eq!(states.map(ticked), [Some(true), Some(true), Some(true), Some(false), None]);
}

#[test]
fn only_without_words_of_its_own() {
    let found = |text: &str, kind| {
        let of = |s: page::Slot| {
            if let SlotKind::Reference(id) = s.what {
                Some((with_ids(text)[s.from..s.to].to_owned(), id.to_string()))
            } else {
                None
            }
        };
        slots(&block(text), kind).into_iter().filter_map(of).collect::<Vec<_>>()
    };
    let none: Vec<(String, String)> = vec![];
    let is = |part: &str| vec![(with_ids(part), ID.to_owned())];
    assert_eq!(found("see ((A-1)), *so*", Kind::Markdown), is("((A-1))"));
    assert_eq!(found("*so ((a-1))*", Kind::Markdown), none, "as in Logseq");
    assert_eq!(found("[so](((a-1)))", Kind::Markdown), none);
    assert_eq!(found("`((a-1))` {{embed ((a-1))}}", Kind::Markdown), none);
    assert_eq!(found("see ((a-1))", Kind::Org), is("((a-1))"));
    assert_eq!(found("see [[id:a-1]]", Kind::Org), is("[[id:a-1]]"));
    assert_eq!(found("see [[id:a-1][so]]", Kind::Org), none);
    assert_eq!(beginning(&block("**see** ((a-1)) x"), Kind::Markdown), "see … x", "nobody reads an id");
}

/// `|` in what comes out: where the cursor goes.
#[track_caller]
fn turned(text: &str, kind: Kind, of: &str, its: Kind, into: InItsPlace, after: &str) {
    let holder = block(text);
    let at = holder.text().find(ID).unwrap();
    let reference = reference_at(&holder, kind, &(at..at + ID.len())).unwrap();
    assert_eq!(reference.id.as_written(), ID);
    let (patches, at) = in_its_place(&holder, kind, &reference, Some((&block(of), its)), into);
    let mut now = holder.text().to_owned();
    for patch in patches.iter().rev() {
        now.replace_range(patch.part.clone(), &patch.text);
    }
    now.insert(at, '|');
    assert_eq!(now, with_ids(after));
}

#[test]
fn what_comes_in_the_place_of_a_reference() {
    use InItsPlace::*;
    use Kind::*;
    let task = "## TODO [#A] buy **milk**\nSCHEDULED: <2026-12-10 Thu>\nid:: a-1\nand *salt*\nprice:: 5";
    turned("see ((a-1)) now", Markdown, task, Markdown, Words, "see buy **milk** and *salt*| now");
    turned("((a-1))", Markdown, task, Markdown, Words, "buy **milk**\nand *salt*|");
    turned("x\n  ((a-1))", Markdown, task, Markdown, Words, "x\n  buy **milk**\n  and *salt*|");
    turned("see ((a-1))", Org, "**milk**", Markdown, Words, "see *milk*|");
    turned("see [so](((a-1))) now", Markdown, "milk", Markdown, Words, "see milk| now");
    turned("see ((a-1)) now", Markdown, "milk", Markdown, Embed, "see {{embed ((a-1))}}| now");
    turned("see ((a-1)) now", Markdown, "milk", Markdown, Nothing, "see |now");
    turned("see ((a-1)), now", Markdown, "milk", Markdown, Nothing, "see |, now");
    turned("((a-1)) now", Markdown, "milk", Markdown, Nothing, "|now");
    turned("see [so *it*](((a-1))) now", Markdown, "milk", Markdown, Nothing, "see so *it*| now");
    turned("see [[id:a-1][so]] now", Org, "milk", Org, Nothing, "see so| now");
    turned("see ((a-1)) now", Markdown, "TODO **milk** [[salt]]\nx", Markdown, Label, "see [milk salt|](((a-1))) now");
    turned("see [[((a-1))][so]] now", Org, "milk", Org, Nothing, "see so| now");
    turned("see ((a-1)) now", Org, "milk", Org, Label, "see [[id:a-1][milk|]] now");
    turned("see [so](((a-1))) now", Markdown, "milk", Markdown, Label, "see [so](((a-1)))| now");
}

/// What is drawn as a reference is counted as one, and nothing else: so nothing breaks that was shown without a word.
#[test]
fn what_is_drawn_is_counted() {
    let writings = [
        "((a-1))",
        "((A-1))",
        "((my-note))",
        "((some words))",
        "[so](((a-1)))",
        "[so](((my-note)))",
        "[so](id:a-1)",
        "[[id:a-1]]",
        "[[id:a-1][so]]",
        "[[id:my-note]]",
        "[[id:my-note][so]]",
        "[[((a-1))][so]]",
        "[[((my-note))][so]]",
        "`((a-1))`",
        "*so ((a-1))*",
        "$((a-1))$",
        "(((a-1)))",
        "id:a-1",
        "[so](https://x.y/((a-1)))",
    ];
    for kind in [Kind::Markdown, Kind::Org] {
        for text in writings {
            let block = block(&format!("see {text} now"));
            let drawn = page::paint(&block, kind).iter().any(|m| matches!(m.kind, MarkKind::BlockLink(_)));
            let row = vec![block];
            let page = Page::new(PageId(Stamp::new(1, 1)), "x".into(), Kind::Markdown, BlockId(Stamp::new(1, 2)));
            let name = if kind == Kind::Org { "pages/x.org" } else { "pages/x.md" };
            let row = std::iter::once(page.head().clone()).chain(row.into_iter().map(Into::into)).collect();
            let page = Page::of(page.id, "x".into(), name, row);
            assert_eq!(!page::card_of(&page).refers.is_empty(), drawn, "{text} in {kind:?}");
        }
    }
}

/// In a value too, as in any other text; and what is counted as a reference is what shows the words.
#[test]
fn in_the_values_of_properties() {
    let page = |text: &str, kind: Kind| {
        let ending = if kind == Kind::Org { "org" } else { "md" };
        let head = Block::new(BlockId(Stamp::new(1, 0)), 0, String::new(), Stamp::new(1, 1));
        let row = [head, Block::new(BlockId(Stamp::new(9, 0)), 1, with_ids(text), Stamp::new(9, 1))];
        Page::of(PageId(Stamp::new(8, 0)), "a".into(), &*format!("pages/a.{ending}"), row.map(Arc::new).into())
    };
    let counted = |text: &str, kind| {
        let page = page(text, kind);
        let mut directory = Directory::new(&Settings::default());
        directory.read(&page, card_of(&page));
        let Answer::Is(who) = directory.who_refers(&GivenId::of(ID)) else { panic!("all is read") };
        who.len()
    };
    let drawn = |text: &str, kind| -> Vec<String> {
        let all = slots(&block(text), kind).into_iter().filter(|s| matches!(s.what, SlotKind::Reference(_)));
        all.map(|s| with_ids(text)[s.from..s.to].to_owned()).collect()
    };
    for (text, kind, how_many) in [
        ("x\nauthor:: ((a-1))", Kind::Markdown, 1),
        ("x\nauthor:: see ((a-1)), and ((A-1))", Kind::Markdown, 2),
        ("žluť\nautoři:: žába ((a-1))", Kind::Markdown, 1),
        ("author:: ((a-1))\nx ((a-1))", Kind::Markdown, 2),
        ("x\ntags:: ((a-1)), b", Kind::Markdown, 1),
        ("x\n:PROPERTIES:\n:author: ((a-1))\n:END:", Kind::Org, 1),
        ("x\n:PROPERTIES:\n:author: [[id:a-1]]\n:END:", Kind::Org, 1),
        ("x\nauthor:: ((no-id))", Kind::Markdown, 0),
        ("x\nauthor:: `((a-1))`", Kind::Markdown, 0),
    ] {
        let drawn = drawn(text, kind);
        assert_eq!(drawn.len(), how_many, "{text}: {drawn:?}");
        assert!(drawn.iter().all(|d| [with_ids("((a-1))"), with_ids("((A-1))"), with_ids("[[id:a-1]]")].contains(d)));
        assert_eq!(counted(text, kind) > 0, how_many > 0, "{text}");
    }
    // and something else can come in its place there, in one line
    let (from, of) = (block("x\nauthor:: see ((a-1))"), block("milk\nand salt"));
    let at = from.text().find("((").unwrap();
    let reference = reference_at(&from, Kind::Markdown, &(at + 3..at + 3)).unwrap();
    let (patches, _) = in_its_place(&from, Kind::Markdown, &reference, Some((&of, Kind::Markdown)), InItsPlace::Words);
    assert_eq!(patches, [page::Patch { part: at..from.text().len(), text: "milk and salt".into() }]);
}

/// In a list one reads the words of an embed and of a table, and no signs.
#[test]
fn an_embed_and_a_table_in_a_list() {
    let read = |text: &str, sought: &str| {
        let quoted = |id: &GivenId| (*id == GivenId::of(ID)).then(|| said("**milk**", Kind::Markdown).plain());
        let places = |text: &str| {
            text.match_indices(sought).filter(|_| !sought.is_empty()).map(|(at, s)| at..at + s.len()).collect()
        };
        let is = as_read(&block(text), Kind::Markdown, &Settings::default().properties, &quoted, places);
        (is.places.iter().map(|p| is.words[p.clone()].to_owned()).collect::<Vec<_>>(), is.words)
    };
    for (text, words) in [
        ("so {{embed ((a-1))}} here", "so milk here"),
        ("{{embed [[Tea]]}}", "Tea"),
        ("| what | who |\n|---|---|\n| ((a-1)) | **me** |\n| | x |", "what · who\nmilk · me\nx"),
        ("see\n| a | b |\nend", "see\na · b\nend"),
        ("by:: ((a-1))", "by:: milk"),
    ] {
        assert_eq!(read(text, "").1, words, "{text}");
    }
    assert_eq!(read("| a | ber |\n| c | d |", "ber"), (vec!["ber".to_owned()], "a · ber\nc · d".to_owned()));
}

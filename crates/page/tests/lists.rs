//! Lists inside a block (chapter 02, Typing): Enter, Tab and Backspace in their lines.
use page::{Kind, Patch, nested, next_item, signs_before};
use rules::{Block, BlockId, Stamp};

fn block(text: &str) -> Block {
    Block::new(BlockId(Stamp::new(9, 0)), 0, text.to_owned(), Stamp::new(9, 1))
}
/// `|` is the cursor.
fn cut(said: &str) -> (Block, usize) {
    (block(&said.replace('|', "")), said.find('|').unwrap())
}
fn with(text: &str, patches: &[Patch]) -> String {
    let apart = patches.windows(2).all(|w| w[0].part.end < w[1].part.start);
    assert!(apart, "in order, and none touches another: {patches:?}");
    patches.iter().rev().fold(text.to_owned(), |mut text, p| {
        text.replace_range(p.part.clone(), &p.text);
        text
    })
}

fn enter(kind: Kind, said: &str) -> String {
    let (block, at) = cut(said);
    let Some((patches, to)) = next_item(&block, kind, at) else { return "none".to_owned() };
    let mut text = with(block.text(), &patches);
    text.insert(to, '|');
    text
}
#[track_caller]
fn md(before: &str, after: &str) {
    assert_eq!(enter(Kind::Markdown, before), after, "{before:?}");
}

#[test]
fn enter_goes_on_with_the_list() {
    md("* one|", "* one\n* |");
    md("buy:\n+ milk| and eggs", "buy:\n+ milk\n+ |and eggs");
    md("* one\n  * two|\n* three", "* one\n  * two\n  * |\n* three");
    md("*   wide|", "*   wide\n*   |");
    md("* |one", "* \n* |one");
    md("* [x] done|", "* [x] done\n* [ ] |");
    md("* [ ] a|\n* [ ] b", "* [ ] a\n* [ ] |\n* [ ] b");
    md("1. a|", "1. a\n2. |");
    md("list\n9. a|\n10. b\n11. c\nend", "list\n9. a\n10. |\n11. b\n12. c\nend");
    md("1. a|\n   1. in it\n   2. in it\n2. b", "1. a\n2. |\n   1. in it\n   2. in it\n3. b");
    md("1. a|\n1. b\n1. c", "1. a\n2. |\n1. b\n1. c"); // somebody wants them so
    assert_eq!(enter(Kind::Org, "+ [X] a|"), "+ [X] a\n+ [ ] |");
    assert_eq!(enter(Kind::Org, "say\n- a|"), "say\n- a\n- |");
}

#[test]
fn enter_in_an_empty_line_of_it_ends_it() {
    md("* one\n* |", "* one\n|");
    md("1. one\n2. [ ] |", "1. one\n|");
    md("* one\n  * |\n* two", "* one\n|\n* two");
    md("* |", "|");
}

#[test]
fn what_is_no_list_is_left_alone() {
    for said in [
        "one|",
        "**bold**|",
        "1.5 l|",
        "*|",
        "|* one",
        "*| one",
        "* one\nwords|",
        "* one\n  its words|",
        "- a|",
        "```\n* one|\n```",
        "$$\n+ 3|\n$$",
    ] {
        md(said, "none");
    }
    assert_eq!(enter(Kind::Org, "* one|"), "none");
}

fn moved(kind: Kind, said: &str, out: bool) -> String {
    let (block, at) = cut(said);
    nested(&block, kind, at, out).map_or("none".to_owned(), |patches| with(block.text(), &patches))
}

/// It counts as a word, and is of two bytes.
#[test]
fn a_line_that_begins_with_a_hard_blank_is_moved_too() {
    let (deeper, back) = ("* a\n  * b\n    \u{a0}c\n\u{a0}d", "* a\n* b\n  \u{a0}c\n\u{a0}d");
    assert_eq!(moved(Kind::Markdown, &deeper.replace("* b", "* b|"), true), back);
}

#[test]
fn a_line_goes_below_the_one_above_it_and_back() {
    for (before, after) in [
        ("* a\n* b|", "* a\n  * b"),
        ("* a\n* b|\n  * its own\n* c", "* a\n  * b\n    * its own\n* c"),
        ("* a\n* b|\n  and more\n* c", "* a\n  * b\n    and more\n* c"),
        ("1. a\n2. b|\n3. c", "1. a\n   1. b\n2. c"),
        ("1. a\n   1. x\n2. b|\n3. c", "1. a\n   1. x\n   2. b\n2. c"),
        ("5. a\n6. b|", "5. a\n   1. b"),
        ("* a\n\t* x\n* b|", "* a\n\t* x\n\t* b"),
        ("* [ ] a\n* [ ] b|", "* [ ] a\n  * [ ] b"),
    ] {
        assert_eq!(moved(Kind::Markdown, before, false), after, "{before:?}");
        let back = after.replacen('b', "b|", 1);
        assert_eq!(moved(Kind::Markdown, &back, true), before.replace('|', ""), "back from {after:?}");
    }
    assert_eq!(moved(Kind::Markdown, "1. a\n   1. b|\n   2. c\n2. d", true), "1. a\n2. b\n   1. c\n3. d");
    assert_eq!(moved(Kind::Org, "+ a\n+ b|", false), "+ a\n  + b");
}

#[test]
fn it_stays_where_it_cannot_go() {
    for (said, out) in [("words\n* a|", false), ("* a\n  * b|", false), ("* a\n* b|", true)] {
        assert_eq!(moved(Kind::Markdown, said, out), said.replace('|', ""), "{said:?}");
    }
    assert_eq!(moved(Kind::Org, "x\n+ a\n * b|", true), "x\n+ a\n * b");
    for said in ["* a|\n* b", "words\nand|", "```\n* a\n* b|\n```"] {
        assert_eq!(moved(Kind::Markdown, said, false), "none", "{said:?}: the whole block goes");
    }
}

#[test]
fn backspace_behind_its_signs_takes_them_all() {
    let taken = |said: &str| {
        let (block, at) = cut(said);
        signs_before(&block, Kind::Markdown, at).map(|part| block.text()[part].to_owned())
    };
    assert_eq!(taken("a\n  * [ ] |b").as_deref(), Some("  * [ ] "));
    assert_eq!(taken("12. |b").as_deref(), Some("12. "));
    for said in ["* b|", "*| b", "a |b", "```\n* |b\n```"] {
        assert_eq!(taken(said), None, "{said:?}");
    }
}

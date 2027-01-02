use super::small::*;
use acts::*;
use page::{Kind, print_of};
use rules::Place;

const N: &str = "logseq.order-list-type:: number";

/// `1. ` stands for what makes a block a numbered one.
fn outline(said: &str) -> String {
    let line = |line: &str| {
        let Some((blanks, words)) = line.split_once("- 1. ") else { return format!("{line}\n") };
        let first = format!("{blanks}- {words}");
        format!("{}\n{blanks}  {N}\n", first.trim_end())
    };
    said.lines().map(line).collect()
}
#[track_caller]
fn makes_so(before: &str, what: impl Fn(&Graph) -> What, after: &str) {
    makes(&outline(before), what, &outline(after));
}

fn number(lines: &'static [&'static str], on: Option<bool>) -> impl Fn(&Graph) -> What {
    move |g| What::Number(Number { page: PAGE, blocks: lines.iter().map(|l| g.id(l)).collect(), on })
}

#[test]
fn blocks_get_numbers_and_lose_them() {
    makes_so("- a\n- b\n", number(&["a", "b"], None), "- 1. a\n- 1. b\n");
    makes_so("- 1. a\n- b\n", number(&["a", "b"], None), "- 1. a\n- 1. b\n");
    makes_so("- 1. a\n- 1. b\n", number(&["a", "b"], None), "- a\n- b\n");
    makes_so("- a\n- 1. b\n", number(&["a"], Some(false)), "- a\n- 1. b\n");
}

fn enter(line: &'static str) -> impl Fn(&Graph) -> What {
    move |g| What::Enter(Enter { spot: g.spot(line) })
}

#[test]
fn enter_goes_on_with_the_numbers_and_ends_them() {
    makes_so("- 1. a\n- c\n", enter("a|"), "- 1. a\n- 1. \n- c\n");
    makes_so("- 1. ab\n", enter("a|b"), "- 1. a\n- 1. b\n");
    makes_so("- 1. ab\n", enter("|ab"), "- 1. \n- 1. ab\n");
    makes_so("- 1. a\n\t- b\n", enter("a|"), "- 1. a\n\t-\n\t- b\n");
    makes_so("- 1. a\n- 1. \n", enter("|"), "- 1. a\n-\n");
    makes_so("- 1. a\n\t- 1. \n", enter("|"), "- 1. a\n\t-\n");
}

#[test]
fn the_cursor_stands_before_the_line_that_says_so() {
    let mut g = Graph::of(&outline("- 1. a\n"));
    g.does(What::Enter(Enter { spot: g.spot("a|") }));
    assert_eq!(g.with_cursor(), format!("- a\n  {N}\n- |\n  {N}\n"));
}

#[test]
fn what_is_dropped_or_pasted_among_them_is_numbered_too() {
    let drop = |to: Option<&'static str>| {
        move |g: &Graph| {
            let to = Place { page: PAGE, under: None, after: to.map(|line| g.id(line)) };
            What::Move(Move { page: PAGE, blocks: vec![g.id("x")], to })
        }
    };
    makes_so("- 1. a\n- 1. b\n- c\n- x\n", drop(Some("a")), "- 1. a\n- 1. x\n- 1. b\n- c\n");
    makes_so("- 1. a\n- 1. b\n- c\n- x\n", drop(None), "- 1. x\n- 1. a\n- 1. b\n- c\n");
    makes_so("- 1. a\n- b\n- c\n- x\n", drop(Some("b")), "- 1. a\n- b\n- x\n- c\n");
    let paste = |line: &'static str| {
        move |g: &Graph| {
            let at = PasteAt::Spot(g.spot(line));
            What::Paste(Paste { at, text: "- x\n\t- under\n- y".into(), instead_of: None, clip: None, is_plain: false })
        }
    };
    makes_so("- 1. a\n- 1. b\n", paste("a|"), "- 1. a\n- 1. x\n\t- under\n- 1. y\n- 1. b\n");
    makes_so("- 1. a\n- 1. \n", paste("|"), "- 1. a\n- 1. x\n\t- under\n- 1. y\n");
}

/// What joins a block has its words alone, not its number.
#[test]
fn a_join_leaves_the_upper_one_as_it_is() {
    let join = |g: &Graph| What::Join(Join { page: PAGE, upper: Some(g.id("a")), lower: g.id("b") });
    makes_so("- a\n- 1. b\n", join, "- ab\n");
    makes_so("- 1. a\n- b\n", join, "- 1. ab\n");
}

/// 02 says dropped or pasted: a block that a key moves past a list, or into it and out again, is as it was.
#[test]
fn a_block_on_its_way_past_them_gets_no_number() {
    let text = "- x\n- 1. a\n- 1. b\n";
    let shift = |down| move |g: &Graph| What::Shift(Shift { page: PAGE, blocks: vec![g.id("x")], down, day: None });
    makes_so(text, shift(true), "- 1. a\n- x\n- 1. b\n");
    makes_so("- 1. a\n- x\n- 1. b\n", shift(false), text);
    let indent = |g: &Graph| What::Indent(Indent { page: PAGE, blocks: vec![g.id("x")] });
    makes_so("- a\n\t- 1. b\n- x\n", indent, "- a\n\t- 1. b\n\t- x\n");
}

#[test]
fn what_is_cut_and_pasted_among_them_is_numbered_too() {
    let mut g = Graph::of(&outline("- 1. a\n- 1. b\n- c\n- x\n"));
    let (x, page) = (g.id("x"), g.pages.get(PAGE).unwrap());
    let print = print_of(page.block(x).unwrap(), Kind::Markdown);
    g.does(What::Cut(Cut { page: PAGE, blocks: vec![Seen { block: x, print }], unseen: false }));
    let clip = Some(Clip { page: PAGE, blocks: vec![x], is_mine: true });
    let at = PasteAt::Spot(g.spot("a|"));
    g.does(What::Paste(Paste { at, text: "- x".into(), instead_of: None, clip, is_plain: false }));
    assert_eq!(g.text(), outline("- 1. a\n- 1. x\n- 1. b\n- c\n"));
}

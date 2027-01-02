use super::small::*;
use acts::*;
use rules::apply;
use std::time::{Duration, Instant};

fn nests(spot: rules::Spot, over: Option<rules::Letters>, out: bool) -> What {
    What::Nest(Nest { page: spot.page, block: spot.block, spot, over, out })
}

fn nest(text: &'static str, out: bool) -> impl Fn(&Graph) -> What {
    move |g| nests(g.spot_in(text), None, out)
}

#[test]
fn a_line_of_a_list_moves_in_its_block() {
    makes("- x\n- buy\n  1. a\n  2. b\n", nest("buy\n1. a\n2. b|", false), "- x\n- buy\n  1. a\n     1. b\n");
    makes("- x\n- buy\n  1. a\n     1. b\n", nest("buy\n1. a\n   1. |b", true), "- x\n- buy\n  1. a\n  2. b\n");
    let first = "- x\n- buy\n  * a\n";
    makes(first, nest("buy\n* a|", false), first); // there is none above it, and the block stays too
}

#[test]
fn elsewhere_the_block_moves() {
    makes("- x\n- y\n", nest("y|", false), "- x\n\t- y\n");
    makes("- x\n- * y\n", nest("* y|", false), "- x\n\t- * y\n");
    makes("- x\n\t- y\n", nest("|y", true), "- x\n- y\n");
}

#[test]
fn the_cursor_stays_at_its_letter() {
    let mut g = Graph::of("- buy\n  * a\n  * bc\n");
    let spot = g.spot_in("buy\n* a\n* b|c");
    g.does(nests(spot, None, false));
    assert_eq!(g.cursor, Cursor::Stays);
    assert_eq!(g.text(), "- buy\n  * a\n    * bc\n");
}

/// Chapter 03: in code Tab moves its lines and not the block, and he writes on behind the blanks.
#[test]
fn in_code_the_line_moves() {
    let mut g = Graph::of("- x\n- ```\n  if a:\n  \n  ```\n");
    let begins = g.text();
    g.does(nests(g.spot_in("```\nif a:\n|"), None, false));
    assert_eq!(g.with_cursor(), "- x\n- ```\n  if a:\n      |\n  ```\n");
    g.does(nests(g.spot_in("```\nif a:\n    |"), None, true));
    assert_eq!(g.text(), begins);
    let first = "- x\n- ```\n  a\n  ```\n";
    makes(first, nest("```\n|a", true), first); // it can't go further out, and the block stays too
    makes(first, nest("```|", false), "- x\n\t- ```\n\t  a\n\t  ```\n"); // its first line is no code
}

#[test]
fn selected_lines_of_code_move_together() {
    let mut g = Graph::of("- ```\n  a\n  b\n  c\n  ```\n");
    let (page, block) = g.found("```");
    let from = block.text().find('a').unwrap();
    let over = Some(rules::Letters { page, block: block.id, runs: block.letters(from..from + 3) });
    let spot = g.spot_in("```\n|");
    g.does(nests(spot, over.clone(), false));
    assert_eq!(g.text(), "- ```\n      a\n      b\n  c\n  ```\n");
    assert_eq!(g.cursor, Cursor::Stays);
    g.does(nests(spot, over, true));
    assert_eq!(g.text(), "- ```\n  a\n  b\n  c\n  ```\n");
}

/// W14: in an embed's first row the letters are the source's and the bullet is its holder's.
#[test]
fn in_an_embed_the_line_or_its_holder_moves() {
    let does = |source: &str, at: &str| {
        let mut g = Graph::of(source);
        let (spot, holder) = (g.spot_in(at), g.id("holder"));
        g.does(What::Nest(Nest { spot, over: None, page: PAGE, block: holder, out: false }));
        g.text()
    };
    assert_eq!(
        does("- x\n- holder\n- buy\n  * a\n  * b\n", "buy\n* a\n* b|"),
        "- x\n- holder\n- buy\n  * a\n    * b\n"
    );
    assert_eq!(
        does("- x\n- holder\n- buy\n  * a\n  * b\n", "buy|\n* a\n* b"),
        "- x\n\t- holder\n- buy\n  * a\n  * b\n"
    );
}

/// Chapter 03 and 20: also a long code goes in and out, and back by Undo, without a wait. Each line was once gone through the
/// whole block for, several times.
#[test]
fn thousands_of_lines_of_code_go_in_and_out() {
    let code = |step: &str| (0..4000).map(|i| format!("  {step}{}ž{i}\n", "  ".repeat(i % 3))).collect::<String>();
    let text = |step: &str| format!("- ```\n{}  ```\n", code(step));
    let mut g = Graph::of(&text(""));
    let spot = g.spot_in("```\n|");
    let began = Instant::now();
    let mut steps = vec![];
    for (out, wanted) in [(false, text("  ")), (false, text("    ")), (true, text("  ")), (true, text(""))] {
        let (page, block) = g.found("```");
        let runs = block.letters("```\n".len()..block.text().len() - "\n```".len());
        let over = Some(rules::Letters { page, block: block.id, runs });
        let wish = g.wish(nests(spot, over, out));
        let Outcome::Edited(done) = g.outcome(&wish) else { panic!("it is done") };
        let before = g.pages.clone();
        g.make(done.clone());
        assert!(g.text() == wanted, "out: {out}");
        steps.push(Back::of(&before, &done.edit));
    }
    for (back, wanted) in steps.iter().rev().zip([text("  "), text("    "), text("  "), text("")]) {
        assert!(back.stands(&g.pages));
        g.pages = apply(&g.pages, &back.reverse(&g.pages));
        assert!(g.text() == wanted);
    }
    assert!(began.elapsed() < Duration::from_secs(10), "{:?}", began.elapsed());
}

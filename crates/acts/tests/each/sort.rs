use super::small::*;
use acts::*;
use rules::BlockId;

/// What stands under `under` in this order; blocks are named by their first lines.
fn sort(g: &Graph, under: &str, lines: &[&str]) -> What {
    let blocks = lines.iter().map(|l| g.id(l)).collect();
    What::Sort(Sort { lists: vec![Sorted { page: PAGE, under: g.id(under), blocks }] })
}

#[test]
fn each_goes_with_all_that_is_under_it() {
    makes(
        "- L\n  collapsed:: true\n\t- c\n\t  by:: 1\n\t\t- z\n\t\t- y\n\t- a\n\t- b\n\t\t- x\n- d\n",
        |g| sort(g, "L", &["a", "b", "c"]),
        "- L\n  collapsed:: true\n\t- a\n\t- b\n\t\t- x\n\t- c\n\t  by:: 1\n\t\t- z\n\t\t- y\n- d\n",
    );
    makes(
        "- o\n\t- L\n\t\t- b\n\t\t- a\n\t- c\n",
        |g| sort(g, "L", &["a", "b"]),
        "- o\n\t- L\n\t\t- a\n\t\t- b\n\t- c\n",
    );
    makes("- L\n- d\n", |g| sort(g, "L", &[]), "- L\n- d\n");
}

#[test]
fn in_org_and_in_a_numbered_list() {
    let mut g = Graph::at("pages/a.org", "* L\n** b\n*** x\n** a\n:PROPERTIES:\n:p: 1\n:END:\n");
    g.does(sort(&g, "L", &["a", "b"]));
    assert_eq!(g.text(), "* L\n** a\n:PROPERTIES:\n:p: 1\n:END:\n** b\n*** x\n");
    let number = "logseq.order-list-type:: number";
    makes(
        &format!("- L\n\t- b\n\t  {number}\n\t- c\n\t- a\n\t  {number}\n"),
        |g| sort(g, "L", &["a", "b", "c"]),
        &format!("- L\n\t- a\n\t  {number}\n\t- b\n\t  {number}\n\t- c\n"),
    );
}

/// Every order of five, and no more is moved than has to be.
#[test]
fn whatever_the_order_was() {
    let names = ["a", "b", "c", "d", "e"];
    for n in 0..5usize.pow(5) {
        let order: Vec<&str> = (0..5).map(|i| names[n / 5usize.pow(i) % 5]).collect();
        if names.iter().any(|name| !order.contains(name)) {
            continue;
        }
        let list = |all: &[&str]| all.iter().map(|b| format!("\t- {b}\n\t\t- under {b}\n")).collect::<String>();
        makes(&format!("- L\n{}", list(&order)), |g| sort(g, "L", &names), &format!("- L\n{}", list(&names)));
    }
    let mut g = Graph::of("- L\n\t- b\n\t- c\n\t- d\n\t- a\n");
    let wish = g.wish(sort(&g, "L", &["a", "b", "c", "d"]));
    let Outcome::Edited(done) = g.outcome(&wish) else { panic!() };
    assert_eq!(done.edit.0.len(), 1, "only a moves");
    let wish = g.wish(sort(&g, "L", &["b", "c", "d", "a"]));
    let Outcome::Edited(done) = g.outcome(&wish) else { panic!() };
    assert!(done.edit.0.is_empty(), "it is so already, and there is nothing to undo");
}

/// Somebody else has changed the list since it was seen: what is new stays behind its neighbour, and what left stays away.
#[test]
fn a_list_that_has_changed_since() {
    let before = "- L\n\t- new\n\t- c\n\t- newer\n\t- a\n- b\n";
    makes(before, |g| sort(g, "L", &["a", "b", "c", "c"]), "- L\n\t- new\n\t- a\n\t- c\n\t- newer\n- b\n");
    let mut g = Graph::of("- L\n\t- b\n\t- a\n- c\n");
    let what = sort(&g, "L", &["a", "b"]);
    g.does(What::Delete(Delete { page: PAGE, blocks: g.seen(&["L", "b", "a"]), unseen: false }));
    g.does(what);
    assert_eq!(g.text(), "- c\n");
}

#[test]
fn several_lists_and_the_cursor() {
    let mut g = Graph::of("- L\n\t- b\n\t- a\n");
    g.and(OTHER, "pages/b.md", "- M\n\t- y\n\t- x\n");
    let list = |page, under: &str, blocks: [&str; 2]| Sorted {
        page,
        under: g.id(under),
        blocks: blocks.map(|b| g.id(b)).into(),
    };
    let what = What::Sort(Sort { lists: vec![list(PAGE, "L", ["a", "b"]), list(OTHER, "M", ["x", "y"])] });
    let mut wish = g.wish(what);
    wish.given.cursor = Cursor::At(g.spot("b|"));
    g.takes(&wish);
    assert_eq!((g.text(), g.text_of(OTHER)), ("- L\n\t- a\n\t- b\n".into(), "- M\n\t- x\n\t- y\n".into()));
    assert_eq!(g.cursor, Cursor::Stays);
}

#[test]
fn a_long_list_is_done_at_once() {
    let count = 2000;
    let line = |n: usize| format!("\t- n{:04}\n", n * 733 % count);
    let mut g = Graph::of(&format!("- L\n{}", (0..count).map(line).collect::<String>()));
    let mut all: Vec<(String, BlockId)> =
        g.pages.get(PAGE).unwrap().blocks().skip(1).map(|b| (b.text().to_owned(), b.id)).collect();
    all.sort();
    let blocks = all.iter().map(|b| b.1).collect();
    let wish = g.wish(What::Sort(Sort { lists: vec![Sorted { page: PAGE, under: g.id("L"), blocks }] }));
    let begun = std::time::Instant::now();
    let Outcome::Edited(done) = g.outcome(&wish) else { panic!() };
    println!("{count} blocks: {:?}", begun.elapsed());
    g.make(done);
    assert_eq!(g.text(), format!("- L\n{}", all.iter().map(|b| format!("\t- {}\n", b.0)).collect::<String>()));
}

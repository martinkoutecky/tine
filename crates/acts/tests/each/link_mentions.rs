use super::small::*;
use acts::*;

fn links(g: &Graph, lines: &[&str]) -> What {
    What::LinkMentions(LinkMentions { to: "Tea".into(), letters: lines.iter().map(|l| g.letters(l)).collect() })
}

#[test]
fn each_place_becomes_a_link() {
    let mut g = Graph::of("- tea and TEA\n\t- under\n");
    g.does(links(&g, &["tea and [TEA]", "[tea] and TEA"]));
    assert_eq!(g.text(), "- [[tea]] and [[TEA]]\n\t- under\n");
}

#[test]
fn not_where_brackets_make_none_by_now() {
    let all = [
        ("- `tea` x\n", "`[tea]` x"),
        ("- teapot x\n", "[tea]pot x"),
        ("- tea x\n", "[tea x]"),
        ("- www.shop.cz/tea x\n", "www.shop.cz/[tea] x"),
    ];
    for (before, line) in all {
        let mut g = Graph::of(before);
        assert!(matches!(g.refuses(links(&g, &[line])), Reason::ChangedSince(_)), "{before}");
    }
}

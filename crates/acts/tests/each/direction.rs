use super::small::*;
use acts::*;
use page::Direction::{self, LeftToRight, RightToLeft};

fn read(g: &Graph, blocks: &[&str], direction: Option<Direction>) -> What {
    let blocks = blocks.iter().map(|b| g.id(b)).collect();
    What::SetDirection(SetDirection { page: PAGE, blocks, direction })
}

#[test]
fn one_way_the_other_and_as_its_words_say() {
    let mut g = Graph::of("- hello\n\t- سلام\n");
    g.does(read(&g, &["hello", "سلام"], Some(RightToLeft)));
    assert_eq!(g.text(), "- \u{200f}hello\n\t- \u{200f}سلام\n");
    g.does(read(&g, &["\u{200f}hello"], Some(LeftToRight)));
    assert_eq!(g.text(), "- \u{200e}hello\n\t- \u{200f}سلام\n");
    g.does(read(&g, &["\u{200e}hello", "\u{200f}سلام"], None));
    assert_eq!(g.text(), "- hello\n\t- سلام\n");
}

/// The mark is no blank: right before such signs it would make mere words of them.
#[test]
fn what_it_stands_before_stays_what_it_is() {
    for (source, with) in [
        ("TODO hello", "TODO \u{200f}hello"),
        ("DOING [#A] hello", "DOING [#A] \u{200f}hello"),
        ("## hello", "## \u{200f}hello"),
        ("#work hello", "\u{200f}#work hello"),
        ("> hello", "> \u{200f}hello"),
        ("**hello**", "\u{200f}**hello**"),
        ("[[Page]] hello", "\u{200f}[[Page]] hello"),
        ("12", "\u{200f}12"),
    ] {
        let mut g = Graph::of(&format!("- {source}\n"));
        g.does(read(&g, &[source], Some(RightToLeft)));
        assert_eq!(g.text(), format!("- {with}\n"));
        g.does(read(&g, &[with], None));
        assert_eq!(g.text(), format!("- {source}\n"));
    }
    for source in ["- ```\n  x\n  ```\n", "- hello\n"] {
        let mut g = Graph::of(source);
        let first = source[2..].lines().next().unwrap();
        g.does(read(&g, &[first], if first == "hello" { None } else { Some(RightToLeft) }));
        assert_eq!(g.text(), source);
    }
}

#[test]
fn what_is_typed_next_stands_behind_it() {
    for (before, to, after) in [
        ("|hello", Some(RightToLeft), "\u{200f}|hello"),
        ("\u{200f}|hello", Some(LeftToRight), "\u{200e}|hello"),
        ("\u{200f}|hello", None, "|hello"),
    ] {
        let text = before.replace('|', "");
        let mut g = Graph::of(&format!("- {text}\n"));
        let what = read(&g, &[text.as_str()], to);
        let mut wish = g.wish(what);
        wish.given.cursor = Cursor::At(g.spot(before));
        g.takes(&wish);
        assert_eq!(g.with_cursor(), format!("- {after}\n"), "{before}");
    }
}

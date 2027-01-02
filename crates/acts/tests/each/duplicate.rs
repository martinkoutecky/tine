use super::small::*;
use acts::*;

fn duplicate(g: &Graph, lines: &[&str], below: bool) -> What {
    What::Duplicate(Duplicate { page: PAGE, blocks: lines.iter().map(|l| g.id(l)).collect(), below })
}

#[test]
fn with_all_that_is_under_them() {
    let before = with_ids("- a\n  id:: A\n  b:: 2\n\t- b\n\t  id:: B\n- c\n");
    makes(
        &before,
        |g| duplicate(g, &["a"], true),
        &with_ids("- a\n  id:: A\n  b:: 2\n\t- b\n\t  id:: B\n- a\n  b:: 2\n\t- b\n- c\n"),
    );
    makes(
        &before,
        |g| duplicate(g, &["a"], false),
        &with_ids("- a\n  b:: 2\n\t- b\n- a\n  id:: A\n  b:: 2\n\t- b\n\t  id:: B\n- c\n"),
    );
    makes("- a\n- b\n- c\n", |g| duplicate(g, &["a", "b"], true), "- a\n- b\n- a\n- b\n- c\n");
    makes("- a\n\t- b\n- c\n- d\n", |g| duplicate(g, &["b", "d"], true), "- a\n\t- b\n\t- b\n- c\n- d\n- d\n");
}

#[test]
fn the_cursor_goes_on_in_the_copy() {
    let mut g = Graph::of(&with_ids("- a\n\t- bcd\n\t  id:: B\n\t  more\n"));
    for (spot, below, after) in [
        ("b|cd", true, "- a\n\t- bcd\n\t  id:: B\n\t  more\n- a\n\t- b|cd\n\t  more\n"),
        ("b|cd", false, "- a\n\t- b|cd\n\t  more\n- a\n\t- bcd\n\t  id:: B\n\t  more\n"),
    ] {
        let mut g = Graph {
            pages: g.pages.clone(),
            directory: g.directory.clone(),
            settings: g.settings.clone(),
            ..Graph::of("")
        };
        let what = duplicate(&g, &["a"], below);
        let mut wish = g.wish(what);
        wish.given.cursor = Cursor::At(g.spot(spot));
        g.takes(&wish);
        assert_eq!(g.with_cursor(), with_ids(after));
    }
    let what = duplicate(&g, &["a"], true);
    let mut wish = g.wish(what);
    wish.given.cursor = Cursor::Selects { page: PAGE, blocks: vec![g.id("a")] };
    let old = g.id("a");
    g.takes(&wish);
    assert!(matches!(&g.cursor, Cursor::Selects { blocks: new, .. } if new.len() == 1 && new[0] != old));
}

#[test]
fn the_root_of_a_section_has_nothing_beside_it() {
    let mut g = Graph::of("- a\n\t- b\n");
    g.within = Some(g.id("a"));
    assert_eq!(g.refuses(duplicate(&g, &["a"], true)), Reason::CannotGoThere);
    g.does(duplicate(&g, &["b"], true));
    assert_eq!(g.text(), "- a\n\t- b\n\t- b\n");
}

/// Of a template there would be two of one name, and a copy of it is no template.
#[test]
fn the_copy_of_a_template_is_none() {
    let of = "- form\n  template:: Form\n  template-including-parent:: false\n  p:: 1\n\t- a\n";
    makes(of, |g| duplicate(g, &["form"], true), &format!("{of}- form\n  p:: 1\n\t- a\n"));
}

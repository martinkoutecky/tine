//! What the commands of folding ask for, in a section with its own folds.
mod small;
use acts::{Fold, What};
use near::Folding;
use small::*;

const SOURCE: &str = "- a\n\t- b\n\t\t- c\n\t\t\t- d\n\t- e\n- f\n\t- g\n- h\n";

fn arrives(core: &mut Core, from: &mut Screen, other: &mut Screen) {
    for news in from.sends(core) {
        from.hear(news.clone());
        other.hear(news);
    }
}

struct Looking {
    me: Screen,
    core: Core,
    other: Screen,
}

impl Looking {
    fn at() -> Looking {
        let core = Core::of(&[SOURCE]);
        let me = Screen::of(&core, ME, &[PAGE]);
        let other = Screen::of(&core, YOU, &[]);
        Looking { me, core, other }
    }
    fn block(&self, text: &str) -> rules::BlockId {
        self.core.pages.get(PAGE).unwrap().blocks().find(|b| b.text().lines().next() == Some(text)).unwrap().id
    }
    /// Does it, and tells what is then seen.
    fn does(&mut self, how: Folding, to: &[&str]) -> String {
        let blocks: Vec<_> = to.iter().map(|text| self.block(text)).collect();
        if let Some(what) = self.me.near.folding(1, &blocks, how, false) {
            self.me.wishes(what);
            arrives(&mut self.core, &mut self.me, &mut self.other);
        }
        self.me.shows()
    }
}

#[test]
fn a_level_at_a_time() {
    let mut l = Looking::at();
    assert_eq!(l.does(Folding::ShutLevel, &["a"]), "- a\n\t- b\n\t\t+ c\n\t- e\n- f\n\t- g\n- h\n");
    assert_eq!(l.does(Folding::ShutLevel, &["a"]), "- a\n\t+ b\n\t- e\n- f\n\t- g\n- h\n");
    assert_eq!(l.does(Folding::ShutLevel, &["a"]), "+ a\n- f\n\t- g\n- h\n");
    assert_eq!(l.does(Folding::OpenLevel, &["a"]), "- a\n\t+ b\n\t- e\n- f\n\t- g\n- h\n");
    assert_eq!(l.does(Folding::OpenLevel, &["a"]), "- a\n\t- b\n\t\t+ c\n\t- e\n- f\n\t- g\n- h\n");
}

#[test]
fn to_a_depth_and_the_whole_page() {
    let mut l = Looking::at();
    assert_eq!(l.does(Folding::Depth(Some(1)), &["a"]), "- a\n\t+ b\n\t- e\n- f\n\t- g\n- h\n");
    assert_eq!(l.does(Folding::Depth(Some(1)), &[]), "+ a\n+ f\n- h\n");
    assert_eq!(l.does(Folding::Depth(Some(2)), &[]), "- a\n\t+ b\n\t- e\n- f\n\t- g\n- h\n");
    assert_eq!(l.does(Folding::Depth(None), &[]), "- a\n\t- b\n\t\t- c\n\t\t\t- d\n\t- e\n- f\n\t- g\n- h\n");
    assert_eq!(l.does(Folding::ShutAll, &[]), "+ a\n+ f\n- h\n");
}

#[test]
fn as_by_the_guide_line() {
    let mut l = Looking::at();
    assert_eq!(l.does(Folding::Under, &["a"]), "- a\n\t+ b\n\t- e\n- f\n\t- g\n- h\n");
    assert_eq!(l.does(Folding::Under, &["a"]), "- a\n\t- b\n\t\t- c\n\t\t\t- d\n\t- e\n- f\n\t- g\n- h\n");
    assert_eq!(l.does(Folding::Shut, &["a", "f", "h"]), "+ a\n+ f\n- h\n");
    assert_eq!(l.does(Folding::Open, &["a", "f"]), "- a\n\t- b\n\t\t- c\n\t\t\t- d\n\t- e\n- f\n\t- g\n- h\n");
    assert!(l.me.near.folding(1, &[l.block("h")], Folding::Shut, false).is_none());
}

/// Of the whole page also the top blocks, or a page of two levels could not be closed by it.
#[test]
fn as_by_the_guide_line_for_the_whole_page() {
    let mut l = Looking::at();
    assert_eq!(l.does(Folding::Under, &[]), "+ a\n+ f\n- h\n");
    assert_eq!(l.does(Folding::Under, &[]), SOURCE);
}

/// One block shown with what is under it: it stays open, but where it is an entry of a list.
#[test]
fn the_root_of_a_section() {
    let core = Core::of(&["- R\n  collapsed:: true\n\t- a\n\t\t- b\n"]);
    let me = Screen::of_block(&core, ME, PAGE, "R", &[]);
    let (root, a) = (me.block("R"), me.block("a"));
    let shut = |how, is_entry| match me.near.folding(1, &[root], how, is_entry) {
        Some(What::Fold(Fold { shut, open, .. })) if open.is_empty() => shut,
        None => vec![],
        other => panic!("{other:?}"),
    };
    assert_eq!(shut(Folding::Under, false), [a]);
    assert_eq!((shut(Folding::Shut, false), shut(Folding::Shut, true)), (vec![], vec![root]));
    assert_eq!((shut(Folding::ShutAll, false), shut(Folding::ShutAll, true)), (vec![a], vec![root, a]));
}

/// With the graph's setting a folded block is its first line, and all of it again where one writes. The first line of code is
/// nothing alone.
#[test]
fn only_the_first_line() {
    let core = Core::of(&["- a\n  more\n  collapsed:: true\n\t- b\n- collapsed:: true\n  ```\n  x\n  ```\n\t- c\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    assert_eq!(me.shows(), "+ a/more\n+ ```/x/```\n");
    let mut settings = core.hello(ME).settings;
    settings.title_collapse = true;
    me.hear(acts::News::Settings(settings.into()));
    assert_eq!(me.shows(), "+ a\n+ ```/x/```\n");
    me.goes(Some(me.at("a|")));
    assert_eq!(me.shows(), "+ a|/more\n+ ```/x/```\n");
}

/// Of a page that is shown elsewhere some blocks have nothing to say there (06).
#[test]
fn some_are_left_out_with_all_under_them() {
    let mut l = Looking::at();
    let all = l.me.shows();
    let (b, f) = (l.block("b"), l.block("f"));
    l.me.near.leave_out(1, &[b, f]);
    let left: Vec<String> = l.me.near.rows(1).iter().map(|row| row.text.to_string()).collect();
    assert_eq!(left, ["a", "e", "h"]);
    l.me.near.leave_out(1, &[]);
    assert_eq!(l.me.near.rows(1).len(), 8, "{all}");
}

/// Each row that says how many blocks are folded away under it, and how many.
fn hidden(screen: &Screen) -> Vec<(&str, u32)> {
    screen.rows[&1].iter().filter(|r| r.hidden > 0).map(|r| (&*r.text, r.hidden)).collect()
}

#[test]
fn a_folded_block_says_how_many_are_under_it() {
    let mut l = Looking::at();
    assert_eq!(hidden(&l.me), []);
    l.does(Folding::Shut, &["b"]);
    assert_eq!(hidden(&l.me), [("b", 2)], "all levels");
    l.does(Folding::Shut, &["a", "f", "h"]);
    assert_eq!(hidden(&l.me), [("a", 4), ("f", 1)], "also what was folded under it; and none under h");
    l.does(Folding::Open, &["a"]);
    assert_eq!(hidden(&l.me), [("b", 2), ("f", 1)]);
}

/// Folded here only, while another window writes in the open outline.
#[test]
fn the_number_follows_what_others_do_under_the_fold() {
    let mut l = Looking::at();
    let mut other = Screen::of(&l.core, YOU, &[PAGE]);
    let (a, e, f) = (l.block("a"), l.block("e"), l.block("f"));
    let shown = l.me.near.fold_here(1, &[a, f], &[], now()).shown;
    l.me.draw(shown);
    assert_eq!(hidden(&l.me), [("a", 4), ("f", 1)]);
    let mut does = |l: &mut Looking, what: What| {
        other.wishes(what);
        arrives(&mut l.core, &mut other, &mut l.me);
        hidden(&l.me).into_iter().map(|(_, n)| n).collect::<Vec<_>>()
    };
    let to = rules::Place { page: PAGE, under: Some(f), after: None };
    assert_eq!(does(&mut l, What::Move(acts::Move { page: PAGE, blocks: vec![e], to })), [3, 2]);
    let g = l.block("g");
    assert_eq!(
        does(&mut l, What::Indent(acts::Indent { page: PAGE, blocks: vec![g] })),
        [3, 2],
        "one deeper is still under it"
    );
    let h = l.block("h");
    assert_eq!(does(&mut l, What::Indent(acts::Indent { page: PAGE, blocks: vec![h] })), [3, 3]);
    let b = l.block("b");
    assert_eq!(does(&mut l, What::Outdent(acts::Outdent { page: PAGE, blocks: vec![b] })), [3], "none is left under a");
}

use super::small::*;
use acts::*;
use page::Priority;

fn set(line: &'static str, priority: Option<Priority>) -> impl Fn(&Graph) -> What {
    move |g| What::SetPriority(SetPriority { page: PAGE, blocks: vec![g.id(line)], priority })
}

#[test]
fn a_priority_is_set_changed_and_taken_off() {
    makes("- TODO a\n  b:: 1\n", set("TODO a", Some(Priority::A)), "- TODO [#A] a\n  b:: 1\n");
    makes("- TODO [#A] a\n", set("TODO [#A] a", Some(Priority::C)), "- TODO [#C] a\n");
    makes("- TODO [#A] a\n", set("TODO [#A] a", None), "- TODO a\n");
    makes("- a\n", set("a", Some(Priority::B)), "- [#B] a\n");
}

#[test]
fn for_several_blocks_those_that_are_there() {
    let mut g = Graph::of("- TODO a\n- [#B] b\n- c\n");
    let blocks = vec![g.id("TODO a"), g.id("[#B] b"), g.id("c")];
    g.does(What::Delete(Delete { page: PAGE, blocks: g.seen(&["c"]), unseen: false }));
    g.does(What::SetPriority(SetPriority { page: PAGE, blocks, priority: Some(Priority::A) }));
    assert_eq!(g.text(), "- TODO [#A] a\n- [#A] b\n");
}

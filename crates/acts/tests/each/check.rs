use super::small::*;
use acts::*;

/// The `nth` text that reads so in the block that begins with `a` is pressed.
fn pressed(before: &str, signs: &str, nth: usize) -> String {
    let mut g = Graph::of(before);
    let (page, block) = g.found("a");
    let from = block.text().match_indices(signs).nth(nth).unwrap().0;
    let letters = rules::Letters { page, block: block.id, runs: block.letters(from..from + signs.len()) };
    g.does(What::Check(Check { letters }));
    g.text()
}

/// Of boxes that read alike only the one that is meant (S153).
#[test]
fn a_box_of_a_list_is_ticked() {
    let list = |one, two| format!("- a\n  * [{one}] b\n  * [{two}] b\n    ```\n    * [ ] b\n    ```\n");
    assert_eq!(pressed(&list(" ", " "), "* [ ]", 1), list(" ", "x"));
    assert_eq!(pressed(&list("x", "X"), "* [X]", 0), list("x", " "));
}

use super::small::*;
use acts::*;

#[test]
fn a_click_on_the_word_goes_to_and_fro() {
    let click = |text| state_after(text, |block| What::Switch(Switch { page: PAGE, block }));
    assert_eq!(["TODO a", "DOING a", "LATER a", "NOW a"].map(click), ["DOING a", "TODO a", "NOW a", "LATER a"]);
    assert_eq!(["a", "DONE a", "WAITING a"].map(click), ["a", "DONE a", "WAITING a"]);
}

use super::small::*;
use acts::*;

fn written(before: &str, after: &str) -> Write {
    Write { before: Some(before.into()), after: Some(after.into()) }
}
/// Each of `states` was written over the one before; the page says `now`.
fn taken_back(states: &[&str], now: &str) -> (String, Vec<(String, WhyKept)>) {
    let mut g = Graph::of(now);
    let writes = states.windows(2).map(|two| written(two[0], two[1])).collect();
    let pages = vec![Written { page: PAGE, file: "pages/a.md".into(), writes }];
    g.does(What::TakeBack(TakeBack { pages }));
    let kept = g.told.clone().into_iter().filter_map(|told| match told {
        Told::NotTakenBack { text, why, .. } => Some((text, why)),
        _ => None,
    });
    (g.text(), kept.collect())
}
fn all_of_it(states: &[&str]) {
    let (text, kept) = taken_back(states, states.last().unwrap());
    assert_eq!((text.as_str(), kept), (states[0], vec![]), "{states:?}");
}

#[test]
fn what_nobody_touched_goes_as_if_it_had_not_been() {
    all_of_it(&["- mine\n", "- mine\n- one\n", "- mine\n- one\n- two\n"]); // added
    all_of_it(&["- a\n- b\n- c\n", "- a\n- B\n- c\n"]); // changed
    all_of_it(&["- a\n\t- b\n- c\n", "- c\n"]); // deleted
    all_of_it(&["- a\n- b\n- c\n", "- c\n- a\n- b\n"]); // moved
    all_of_it(&["- a\n", "- a\n- x\n", "- a\n- x y\n", "- a\n"]); // and away again
    all_of_it(&["- a\n", "type:: b\n\n- a\n"]); // properties of the page
    all_of_it(&["- a\n- a\n", "- a\n- a\n- a\n"]);
}

#[test]
fn what_was_corrected_since_stays_and_is_told() {
    let states = ["- mine\n", "- mine\n- one\n", "- mine\n- one\n- two\n"];
    let (text, kept) = taken_back(&states, "- mine\n- one, corrected\n- two\n");
    assert_eq!(text, "- mine\n- one, corrected\n");
    assert_eq!(kept, [("one, corrected".into(), WhyKept::Changed)]);
    let (text, kept) = taken_back(&["- a\n- b\n", "- a\n- B\n"], "- a\n- B!\n");
    assert_eq!((text.as_str(), kept), ("- a\n- B!\n", vec![("B!".into(), WhyKept::Changed)]));
}

#[test]
fn what_was_written_beside_it_stays() {
    let states = ["- mine\n", "- mine\n- one\n"];
    assert_eq!(taken_back(&states, "- new\n- mine\n- one\n- last\n").0, "- new\n- mine\n- last\n");
    let (text, kept) = taken_back(&states, "- mine\n- one\n\t- a note\n");
    assert_eq!(text, "- mine\n- one\n\t- a note\n");
    assert_eq!(kept, [("one".into(), WhyKept::HasOthersUnder)]);
}

#[test]
fn what_was_deleted_comes_back_to_its_place_or_is_told() {
    let states = ["- a\n- b\n- c\n", "- a\n- c\n"];
    assert_eq!(taken_back(&states, "- a\n\t- new\n- c\n- d\n"), ("- a\n\t- new\n- b\n- c\n- d\n".into(), vec![]));
    let (text, kept) = taken_back(&states, "- A\n- c\n"); // what stood over it is no more
    assert_eq!((text.as_str(), kept), ("- A\n- c\n", vec![("b".into(), WhyKept::NotKnown)]));
    let (text, kept) = taken_back(&states, "- a\n- c\n- b\n"); // somebody has put it back himself
    assert_eq!((text.as_str(), kept), ("- a\n- c\n- b\n", vec![("b".into(), WhyKept::NotKnown)]));
}

/// Also of another kind than new pages are, and in a folder of its own.
#[test]
fn a_page_that_was_deleted_comes_back_in_its_own_file() {
    let mut g = Graph::of("- there\n");
    g.does(What::DeletePage(DeletePage {
        page: PAGE,
        print: page::print_of_page(g.pages.get(PAGE).unwrap()),
        called: None,
    }));
    let writes = vec![Write { before: Some("* there\n".into()), after: None }];
    let pages = vec![Written { page: PAGE, file: "pages/sub/a.org".into(), writes }];
    g.does(What::TakeBack(TakeBack { pages }));
    assert_eq!(g.pages.get(PAGE).unwrap().file.as_deref(), Some("pages/sub/a.org"));
    assert_eq!(g.pages.get(PAGE).unwrap().blocks().next().unwrap().text(), "there");
}

#[test]
fn a_page_that_was_begun_goes_with_its_file() {
    let mut g = Graph::of("- one\n");
    let writes = vec![Write { before: None, after: Some("- one\n".into()) }];
    let pages = vec![Written { page: PAGE, file: "pages/a.md".into(), writes }];
    g.does(What::TakeBack(TakeBack { pages: pages.clone() }));
    assert_eq!(g.pages.get(PAGE).unwrap().file, None);
    let mut g = Graph::of("- one\n- mine\n");
    g.does(What::TakeBack(TakeBack { pages }));
    assert_eq!((g.pages.get(PAGE).unwrap().file.is_some(), g.text().as_str()), (true, "- mine\n"));
}

#[test]
fn a_reference_to_what_goes_is_told_of() {
    let told = |now: &str| {
        let mut g = Graph::of(&with_ids(now));
        let writes = vec![written("- mine\n", &with_ids("- mine\n- one\n  id:: A\n"))];
        g.does(What::TakeBack(TakeBack { pages: vec![Written { page: PAGE, file: "pages/a.md".into(), writes }] }));
        g.told.clone()
    };
    let ids = vec![A.into()];
    assert_eq!(told("- mine\n- one\n  id:: A\n- see ((A))\n"), [Told::LinksLeadNowhere { links: 1, ids }]);
    assert_eq!(told("- mine\n- one\n  id:: A\n"), []);
}

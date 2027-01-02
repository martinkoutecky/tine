//! A block that shows what is under it as a table (09): these are no rows of the outline.
mod small;
use acts::*;
use small::*;

const WORK: &str = "- work\n  tine.view:: table\n\t- a\n\t\t- deeper\n\t- b\n- after\n";

#[test]
fn its_rows_are_none_of_the_outline() {
    let core = Core::of(&[WORK]);
    let me = Screen::of(&core, ME, &[PAGE]);
    assert_eq!(me.shows(), "- work\n- after\n");
    let asked = me.near.queries(1);
    assert_eq!(asked.len(), 1);
    assert!(!asked[0].is_all && !asked[0].folded, "its words stay, and it is not folded: {asked:?}");
}

#[test]
fn as_a_table_and_back() {
    let core = Core::of(&["- work\n\t- a\n\t- b\n- after\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    me.goes(Some(me.at("work|")));
    let look = |s: &Screen, view| {
        let change = page::LookChange::View(view);
        What::SetAnswerLook(SetAnswerLook { page: PAGE, block: s.block("work"), of_pages: false, change })
    };
    me.wishes(look(&me, Some(page::View::Table)));
    assert_eq!(me.shows(), "- work|\n- after\n");
    me.wishes(look(&me, None));
    assert_eq!(me.shows(), "- work|\n\t- a\n\t- b\n- after\n");
    assert!(me.near.queries(1).is_empty());
}

#[test]
fn whoever_writes_in_a_row_goes_on_writing_in_it() {
    let core = Core::of(&["- work\n\t- a\n\t- b\n- after\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    me.goes(Some(me.at("a|")));
    let change = page::LookChange::View(Some(page::View::Table));
    me.wishes(What::SetAnswerLook(SetAnswerLook { page: PAGE, block: me.block("work"), of_pages: false, change }));
    assert_eq!(me.shows(), "- work\n\t- a|\n\t- b\n- after\n");
    me.writes("1");
    me.goes(Some(me.at("after|")));
    assert_eq!(me.shows(), "- work\n- after|\n");
}

/// A block that has a query looks as its answer is wanted, and what is under it stays.
#[test]
fn a_query_is_no_table_of_what_is_under_it() {
    let core = Core::of(&["- {{query (task TODO)}}\n  tine.view:: table\n\t- a\n"]);
    let me = Screen::of(&core, ME, &[PAGE]);
    assert!(me.shows().ends_with("\t- a\n"));
    assert_eq!(me.near.queries(1)[0].query.language, page::Language::Logseq);
}

#[test]
fn a_comment_on_it_stays_a_comment() {
    let core = Core::of(&[
        "- work\n  tine.view:: table\n\t- a\n\t- well done\n\t  tine.quote:: work\n\t\t- thanks\n\t- b\n\t\t- c\n- after\n",
    ]);
    let me = Screen::of(&core, ME, &[PAGE]);
    let shows = me.shows();
    assert!(shows.contains("well done") && shows.contains("- thanks"), "{shows}");
    assert!(!shows.contains("- a\n") && !shows.contains("- b\n") && !shows.contains("- c\n"), "{shows}");
}

/// Whoever wishes for a new row knows at once which block it is.
#[test]
fn a_new_row_is_known_at_once() {
    let mut core = Core::of(&["- work\n  tine.view:: table\n\t- a\n- after\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    me.wishes(What::NewBlock(NewBlock { page: PAGE, blocks: vec![me.block("work")], at: NewAt::Under }));
    let made = me.last.made.unwrap();
    me.sends(&mut core);
    let page = core.pages.get(PAGE).unwrap();
    assert_eq!(page.blocks().nth(2).unwrap().id, made, "the last under it");
}

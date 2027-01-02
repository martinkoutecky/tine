//! Find on the page, and replace (chapter 07, S075, S166).
mod small;
use acts::*;
use near::{Holding, Match, Matches};
use page::Sought;
use rules::BlockId;
use small::*;

fn seeks(screen: &mut Screen, text: &str) -> Matches {
    let sections: Vec<u32> = screen.rows.keys().copied().collect();
    screen.near.find(&sections, &Sought { text: text.into(), exactly: false }, None)
}
fn row_of(place: &Match) -> Holding {
    Holding { section: place.section, block: place.block }
}
fn shows(screen: &mut Screen, place: &Match) {
    let shown = screen.near.show_for_find(&[row_of(place)], false, false);
    screen.draw(shown);
}
fn ends(screen: &mut Screen, stopped: Option<&Match>) {
    let shown = screen.near.end_find(stopped.map(row_of));
    screen.draw(shown);
}
fn replaces(screen: &mut Screen, places: &[Match], text: &str) {
    let what = screen.near.replacing(places, text).unwrap();
    screen.wishes(what);
}

const FOLDED: &str = "- pier\n  collapsed:: true\n\t- b\n\t  collapsed:: true\n\t\t- the Pier\n\t- c\n- d\n  collapsed:: true\n\t- pier\n- e\n";

#[test]
fn what_is_folded_is_found_and_opens_until_the_end() {
    let core = Core::of(&[FOLDED]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let closed = "+ pier\n+ d\n- e\n";
    assert_eq!(me.shows(), closed);
    let found = seeks(&mut me, "pier");
    assert_eq!(found.places.iter().map(|p| (p.at, p.to)).collect::<Vec<_>>(), [(0, 4), (4, 8), (0, 4)]);
    assert_eq!(me.shows(), closed, "to seek opens nothing");
    shows(&mut me, &found.places[1]);
    assert_eq!(me.shows(), "- pier\n\t- b\n\t\t- the Pier\n\t- c\n+ d\n- e\n");
    shows(&mut me, &found.places[2]);
    assert_eq!(me.shows(), "- pier\n\t- b\n\t\t- the Pier\n\t- c\n- d\n\t- pier\n- e\n");
    ends(&mut me, Some(&found.places[2]));
    assert_eq!(me.shows(), "+ pier\n- d\n\t- pier\n- e\n", "around the match where one stopped it stays open");
    assert_eq!(me.out.len(), 0, "nothing is written");
    ends(&mut me, None);
    assert_eq!(me.shows(), closed);
}

/// What I have touched since stays open too; what I fold myself is folded.
#[test]
fn what_one_goes_into_stays_and_what_one_folds_shuts() {
    let core = Core::of(&[FOLDED]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let found = seeks(&mut me, "pier");
    shows(&mut me, &found.places[1]);
    shows(&mut me, &found.places[2]);
    me.goes(Some(me.at("the Pier|")));
    me.goes(Some(me.at("e|")));
    ends(&mut me, None);
    assert_eq!(me.shows(), "- pier\n\t- b\n\t\t- the Pier\n\t- c\n+ d\n- e|\n");
    let block = me.block("pier");
    let fold = me.near.folding(1, &[block], near::Folding::Shut, false).expect("it is seen open");
    assert_eq!(fold, What::Fold(Fold::one(PAGE, block, true)));
    me.wishes(fold);
    assert_eq!(me.shows(), "+ pier\n+ d\n- e|\n");
}

/// The first is the one in which the cursor stands, or the next after it.
#[test]
fn from_where_one_is() {
    let core = Core::of(&["- pier a pier\n- b\n- pier\n"]);
    let me = &mut Screen::of(&core, ME, &[PAGE]);
    let first = |me: &mut Screen, at: &str| {
        let from = Some(me.at(at));
        me.near.find(&[1], &Sought { text: "pier".into(), exactly: false }, from).first
    };
    let firsts = ["|pier a pier", "pie|r a pier", "pier| a pier", "b|", "pier|"].map(|at| first(me, at));
    assert_eq!(firsts, [0, 0, 1, 2, 3]);
}

/// Signs, addresses, hidden lines: what isn't seen isn't found, and a match across it stays as it is when all are replaced.
#[test]
fn only_what_one_sees() {
    let core =
        Core::of(&["- a [gray](https://gray.org) **gr**ay\n  id:: 11111111-1111-4111-8111-1111111gray\n- Ž `gray`\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let found = seeks(&mut me, "gray");
    let told: Vec<_> = found.places.iter().map(|p| (p.at, p.to, p.whole)).collect();
    assert_eq!(told, [(3, 7, true), (29, 35, false), (3, 7, true)]);
    replaces(&mut me, &found.places, "grey");
    assert_eq!(me.shows(), "- a [grey](https://gray.org) **gr**ay\n- Ž `grey`\n");
}

/// S075: each block of the page once, also where the page shows it twice; and one Undo.
#[test]
fn replacing_all_where_a_block_is_shown_twice() {
    let source = "- gray wall\n  id:: 11111111-1111-4111-8111-111111111111\n- {{embed ((11111111-1111-4111-8111-111111111111))}}\n";
    let mut core = Core::of(&[source]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let found = seeks(&mut me, "gray");
    assert_eq!((found.places.len(), found.embeds.len()), (1, 1), "what the second row embeds hasn't come yet");
    let id = me.near.sought().into_iter().next().unwrap();
    let page::Source::Block(id) = id else { panic!("a block") };
    let at = core.pages.get(PAGE).unwrap().blocks().next().map(|b| (PAGE, b.id));
    me.hear(News::BlockIs { id, at });
    let found = seeks(&mut me, "gray");
    assert_eq!((found.places.len(), found.embeds.len()), (2, 0));
    let mine: Vec<Match> = found.places.iter().filter(|p| p.section == 1).copied().collect();
    replaces(&mut me, &mine, "grey");
    assert_eq!(me.shows(), "- grey wall\n- grey wall\n");
    me.sends(&mut core);
    assert_eq!(core.visible(PAGE).lines().next(), Some("grey wall"));
}

/// Somebody changes the words while they are being replaced: they are left alone, and one is told.
#[test]
fn words_that_change_on_the_way() {
    let mut core = Core::of(&["- one gray\n- two gray\n"]);
    let (mut me, mut you) = (Screen::of(&core, ME, &[PAGE]), Screen::of(&core, YOU, &[PAGE]));
    you.goes(Some(you.at("one gr|ay")));
    you.writes("e");
    you.sends(&mut core);
    let places = seeks(&mut me, "gray").places;
    replaces(&mut me, &places, "grey");
    let news = me.sends(&mut core);
    assert_eq!(core.visible(PAGE), "one greay\ntwo grey\n");
    let News::Accepted(news) = &news[0] else { panic!("{news:?}") };
    assert_eq!(news.told, [Told::NotReplaced { places: 1 }]);
}

/// The cursor's row opens what is around it by itself, whether somebody seeks or not.
#[test]
fn the_cursor_keeps_its_own_open() {
    let core = Core::of(&[FOLDED]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let found = seeks(&mut me, "the");
    let block: BlockId = found.places[0].block;
    me.comes_to(block);
    ends(&mut me, None);
    assert_eq!(me.shows(), "- pier\n\t- b\n\t\t- |the Pier\n\t- c\n+ d\n- e\n");
}

/// Only what opens or shuts by it is made again: that has to be all that reads otherwise, whatever was found, shown and folded.
#[test]
fn nothing_stays_open_or_shut_that_should_not() {
    let there = "- x\n\t- under x\n\t  collapsed:: true\n\t\t- pier in it\n- z pier\n  collapsed:: true\n\t- pier y\n";
    let mut shown = 0;
    for seed in 1..60u64 {
        let here = format!("{FOLDED}- see {{{{embed [[p2]]}}}} pier\n  collapsed:: true\n\t- {{{{embed [[p2]]}}}}\n");
        let core = Core::of(&[&here, there]);
        let mut me = Screen::of(&core, ME, &[PAGE, OTHER]);
        for source in me.near.sought() {
            let page::Source::Page(name) = source else { unreachable!("no block is embedded") };
            me.hear(News::Named { name, page: OTHER });
        }
        let mut state = seed;
        let mut below = |n: usize| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 33) as usize % n
        };
        for _ in 0..30 {
            let found = seeks(&mut me, "pier").places;
            let one = &found[below(found.len())];
            match below(8) {
                0 => ends(&mut me, Some(one).filter(|_| below(2) == 0)),
                1 => {
                    let rows = me.near.rows(1);
                    let block = rows[below(rows.len())].block;
                    let (shut, open) = if below(2) == 0 { (vec![block], vec![]) } else { (vec![], vec![block]) };
                    let folded = me.near.fold_here(1, &shut, &open, now()).shown;
                    me.draw(folded);
                }
                2 => {
                    let rows = me.near.rows(1);
                    let row = &rows[below(rows.len())];
                    me.goes(Some(near::Caret { section: row.section, block: row.block, at: 0 }));
                }
                3 => me.goes(None),
                n => {
                    let is_new = me.near.show_for_find(&[row_of(one)], n == 4, n > 5);
                    shown += usize::from(!is_new.rows.is_empty());
                    me.draw(is_new);
                }
            }
            assert_eq!(me.near.wrongly_kept(), [], "seed {seed}");
        }
    }
    assert!(shown > 100, "{shown} times something was opened or shut");
}

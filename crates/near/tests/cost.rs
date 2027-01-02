//! How many rows the window makes for one thing that is done or comes, and how often it goes through a page (12, C18); the
//! frame is `sim/costs`. In the larger graph there is also a list of twenty entries from other pages under the page, in the
//! smaller one none.
mod small;
use acts::*;
use near::Caret;
use rules::looked;
use sim_costs::{By, Count, Tried, cost_what_they_change};
use small::*;

type Does = fn(&mut Screen, &mut Core, &mut Screen);
type Reasons = &'static [(By, &'static str)];

const ENTRIES: usize = 20;
/// The number of the section with the first block of the other page.
const ENTRY: u32 = 2;
/// For each entry its root may be looked for so often: it is near the beginning of its page mostly, and that is cheap.
const SEARCHES: usize = 4;
const ROWS_COME: Reasons =
    &[(By::Page, "other rows stand there: `other_words` compares words only, all else is made from nothing")];

fn middle(screen: &Screen) -> Caret {
    let rows = &screen.rows[&1];
    let row = &rows[rows.len() / 2];
    Caret { section: 1, block: row.block, at: 2 }
}
fn writes(screen: &mut Screen) {
    let at = middle(screen);
    let done = screen.near.typed(at, at.at, "x", None, 0, now());
    screen.out.extend(done.submit);
}
fn wishes(screen: &mut Screen, what: What) {
    let done = screen.near.wish(what, Expects::Nothing, Some(1), &[], now());
    screen.out.extend(done.submit);
}
fn cycles(screen: &mut Screen) {
    let blocks = vec![middle(screen).block];
    wishes(screen, What::Cycle(Cycle { page: PAGE, blocks }));
}
fn enters(screen: &mut Screen) {
    let spot = screen.near.spot(middle(screen)).unwrap();
    wishes(screen, What::Enter(Enter { spot }));
}
/// What the other window did, or this one before, comes from the core.
fn comes(from: &mut Screen, core: &mut Core) -> Vec<News> {
    from.sends(core)
}
fn hears(screen: &mut Screen, news: Vec<News>) {
    for one in news {
        screen.near.hear(one);
    }
}

/// What is done before it is counted, what is counted, and why it costs more than it changes.
const EACH: [(&str, Option<Does>, Does, Reasons); 14] = [
    ("a letter", None, |me, _, _| writes(me), &[]),
    (
        "the answer to a letter",
        Some(|me, _, _| writes(me)),
        |me, core, _| {
            let news = comes(me, core);
            hears(me, news)
        },
        &[],
    ),
    ("a letter of another window", Some(|_, _, you| writes(you)), |me, core, you| hears(me, comes(you, core)), &[]),
    ("a task", None, |me, _, _| cycles(me), &[]),
    ("a task of another window", Some(|_, _, you| cycles(you)), |me, core, you| hears(me, comes(you, core)), &[]),
    (
        "the cursor goes to another row",
        None,
        |me, _, _| {
            me.near.go(Some(middle(me)), now());
        },
        &[],
    ),
    (
        "the cursor goes away",
        None,
        |me, _, _| {
            me.near.go(None, now());
        },
        &[],
    ),
    ("Enter", None, |me, _, _| enters(me), ROWS_COME),
    (
        "another entry of a list",
        None,
        |me, core, _| {
            let block = core.pages.get(OTHER).unwrap().blocks().next().unwrap().id;
            let section = me.near.show_block(OTHER, block);
            me.near.open_levels(section, Some(1));
        },
        &[],
    ),
    ("the next match, where all is open", Some(|me, _, _| finds(me, 0)), |me, _, _| finds(me, 1), &[]),
    ("the end of the search", Some(|me, _, _| finds(me, 0)), |me, _, _| drop(me.near.end_find(None)), &[]),
    ("a query comes into sight", None, |me, _, _| puts(me, true), ROWS_COME),
    ("what was put under a row is put there again", Some(|me, _, _| puts(me, true)), |me, _, _| puts(me, true), &[]),
    ("nothing is put under a row where nothing was", None, |me, _, _| puts(me, false), &[]),
];

/// The match with this number is brought to the eye.
fn finds(screen: &mut Screen, nth: usize) {
    let sought = page::Sought { text: "block".into(), exactly: false };
    let near::Match { section, block, .. } = screen.near.find(&[1], &sought, None).places[nth];
    screen.near.show_for_find(&[near::Holding { section, block }], false, true);
}
/// The entry of the other page stands under a row in the middle, or none does.
fn puts(screen: &mut Screen, is_there: bool) {
    let block = middle(screen).block;
    screen.near.put_under(1, block, is_there.then_some(&[ENTRY]));
}

#[test]
fn what_is_done_makes_the_rows_it_changes() {
    cost_what_they_change(EACH.iter().map(|e| e.0), |name, round, size| {
        if round > 1 {
            return None;
        }
        let (_, before, does, reasons) = EACH.iter().find(|e| e.0 == name)?;
        let page: String = (0..size.blocks).map(|i| format!("- block {i}\n")).collect();
        let entries = if size.pages > 100 { ENTRIES } else { 0 };
        let others: Vec<String> = (0..=entries).map(|i| format!("- refers {i}\n\t- under it\n")).collect();
        let sources: Vec<&str> = std::iter::once(&*page).chain(others.iter().map(|o| &**o)).collect();
        let mut core = Core::of(&sources);
        let (mut me, mut you) = (Screen::of(&core, ME, &[PAGE]), Screen::of(&core, YOU, &[PAGE]));
        for page in core.pages.iter().map(|p| p.id).filter(|p| *p != PAGE).collect::<Vec<_>>() {
            let block = core.pages.get(page).unwrap().blocks().next().unwrap().id;
            let section = me.near.show_block(page, block);
            assert_eq!(section == ENTRY, page == OTHER);
            me.near.hear(core.page(page));
        }
        let start = Caret { at: 1, ..me.at("block 1|") };
        me.goes(Some(start));
        if let Some(before) = before {
            before(&mut me, &mut core, &mut you);
        }
        let (made, before) = (me.near.rows_made(), looked());
        does(&mut me, &mut core, &mut you);
        let looked = looked().since(before);
        println!("{name}, {} blocks, {} pages: {looked:?}", size.blocks, size.pages);
        let counts = vec![
            Count { of: "rows made", is: me.near.rows_made() - made, slack: 0 },
            Count { of: "times through a page", is: looked.searches, slack: SEARCHES * ENTRIES },
        ];
        Some(Tried { counts, reasons })
    });
}

/// The window asks again after the key and again after the answer, even when no row has to be drawn.
#[test]
fn a_letter_only_revisits_the_queries() {
    fn visits(size: usize) -> [usize; 2] {
        let page = format!("- first\n{}- last\n- {{{{query (task TODO)}}}}\n", "- ordinary\n".repeat(size));
        let mut core = Core::of(&[&page]);
        let mut me = Screen::of(&core, ME, &[PAGE]);
        me.goes(Some(me.at("last|")));
        let count = |screen: &Screen| {
            let before = looked();
            assert_eq!(screen.near.queries(1).len(), 1);
            looked().since(before).blocks
        };
        me.writes("x");
        let typed = count(&me);
        let news = me.sends(&mut core);
        hears(&mut me, news);
        [typed, count(&me)]
    }
    assert_eq!(visits(200), visits(2_000));
}

fn journal(text: &str) -> (Core, Screen) {
    let mut core = Core::of(&[text]);
    let mut day = core.pages.get(PAGE).unwrap().clone();
    std::sync::Arc::make_mut(&mut day).name = now().day.name(&core.settings);
    core.directory.read(&day, page::card_of(&day));
    core.pages.put(day);
    let me = Screen::of(&core, ME, &[PAGE]);
    let before = looked();
    assert!(me.near.page(1).unwrap().day.is_some());
    assert!(looked().since(before).blocks > 0, "the first walk was counted");
    (core, me)
}

#[test]
fn a_letter_does_not_count_the_days_tasks_again() {
    fn visits(size: usize) -> [usize; 2] {
        let (mut core, mut me) = journal(&format!("{}- last\n", "- ordinary\n".repeat(size)));
        me.goes(Some(me.at("last|")));
        let count = |screen: &Screen| {
            let before = looked();
            assert!(!screen.near.page(1).unwrap().has_open_tasks);
            looked().since(before).blocks
        };
        count(&me);
        // Screen::draw deliberately rebuilds everything every third draw.
        writes(&mut me);
        let typed = count(&me);
        let news = me.sends(&mut core);
        hears(&mut me, news);
        [typed, count(&me)]
    }
    assert_eq!(visits(200), visits(2_000));
}

#[test]
fn tasks_to_carry_change_when_a_task_or_its_template_changes() {
    let (_, mut me) = journal("- parent\n\t- job\n");
    let offers = |me: &Screen| me.near.page(1).unwrap().has_open_tasks;
    assert!(!offers(&me));
    me.goes(Some(me.at("|job")));
    me.writes("TODO ");
    assert!(offers(&me));
    me.goes(Some(me.at("parent|")));
    assert!(offers(&me));
    me.writes("\ntemplate:: weekly");
    assert!(!offers(&me));
}

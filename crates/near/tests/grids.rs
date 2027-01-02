//! A block that shows what is under it as a grid (09): the blocks under it are rows, those under a row its cells.
mod small;
use acts::*;
use near::{Caret, Shape};
use page::GridRow;
use small::*;

const GRID: &str =
    "- plan\n  tine.view:: grid\n\t- Monday\n\t\t- bread\n\t\t\t- rye\n\t\t- milk\n\t-\n\t\t- tea\n- after\n";

fn look(s: &Screen, block: &str, view: Option<page::View>) -> What {
    let change = page::LookChange::View(view);
    What::SetAnswerLook(SetAnswerLook { page: PAGE, block: s.block(block), of_pages: false, change })
}
/// Each row: its own words, then its cells.
fn cells(core: &Core, rows: &[GridRow]) -> Vec<Vec<String>> {
    let page = core.pages.get(PAGE).unwrap();
    let words = |b: &rules::BlockId| page.block(*b).unwrap().text().lines().next().unwrap_or("").to_owned();
    rows.iter().map(|row| std::iter::once(&row.block).chain(&row.cells).map(words).collect()).collect()
}

#[test]
fn its_rows_and_cells_in_order() {
    let core = Core::of(&[GRID]);
    let me = Screen::of(&core, ME, &[PAGE]);
    assert_eq!(me.shows(), "- plan\n- after\n");
    let [grid] = &me.near.grids(1)[..] else { panic!("one grid") };
    assert_eq!(cells(&core, &grid.rows), [vec!["Monday", "bread", "milk"], vec!["", "tea"]]);
    assert!(me.near.queries(1).is_empty(), "nothing is asked for it");
}

#[test]
fn as_a_grid_and_back() {
    let core = Core::of(&["- plan\n\t- Monday\n\t\t- bread\n- after\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    me.goes(Some(me.at("plan|")));
    let plan = me.block("plan");
    me.wishes(look(&me, "plan", Some(page::View::Grid)));
    assert_eq!(me.shows(), "- plan|\n- after\n");
    assert_eq!(me.near.shape(plan), Some(Shape::Grid));
    me.wishes(look(&me, "plan", None));
    assert_eq!(me.shows(), "- plan|\n\t- Monday\n\t\t- bread\n- after\n");
    assert!(me.near.grids(1).is_empty());
}

/// A grid shows what is under the block, also if that has a query; its text stays as it is, for the way back.
#[test]
fn a_block_with_a_query_keeps_its_text() {
    const ASKS: &str = "{{query (task TODO)}}";
    let mut core = Core::of(&[&format!("- {ASKS}\n\t- Monday\n\t\t- bread\n- after\n")]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let block = me.block(ASKS);
    assert_eq!(me.near.queries(1).len(), 1);
    me.goes(Some(me.at("after|")));
    me.wishes(look(&me, ASKS, Some(page::View::Grid)));
    assert_eq!(me.shows(), format!("- {ASKS}\n- after|\n"));
    assert_eq!((me.near.grids(1).len(), me.near.queries(1).len()), (1, 0));
    me.sends(&mut core);
    let in_file = |core: &Core| page::in_file(core.pages.get(PAGE).unwrap());
    let text = |core: &Core| in_file(core).iter().find(|b| b.id == block).unwrap().text().to_owned();
    assert_eq!(text(&core), format!("{ASKS}\ntine.view:: grid"));
    me.wishes(look(&me, ASKS, None));
    me.sends(&mut core);
    assert_eq!(text(&core), ASKS);
    assert_eq!((me.near.grids(1).len(), me.near.queries(1).len()), (0, 1));
}

/// It is on the block that shows the grid, a row or a cell: it is none of them, and stays an outline.
#[test]
fn a_comment_is_no_row_and_no_cell() {
    let core = Core::of(&[
        "- plan\n  tine.view:: grid\n\t- good\n\t  tine.quote:: plan\n\t\t- yes\n\t- Monday\n\t\t- why\n\t\t  tine.quote:: Monday\n\t\t- bread\n- after\n",
    ]);
    let me = Screen::of(&core, ME, &[PAGE]);
    let [grid] = &me.near.grids(1)[..] else { panic!("one grid") };
    assert_eq!(cells(&core, &grid.rows), [["Monday", "bread"]]);
    assert!(me.shows().contains("good"), "{}", me.shows());
}

/// He stays where he writes, till he leaves it.
#[test]
fn whoever_writes_in_a_cell_goes_on_writing_in_it() {
    let core = Core::of(&["- plan\n\t- Monday\n\t\t- bread\n- after\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    me.goes(Some(me.at("bread|")));
    me.wishes(look(&me, "plan", Some(page::View::Grid)));
    me.writes("s");
    assert!(me.shows().contains("breads|"), "{}", me.shows());
    me.goes(Some(me.at("after|")));
    assert_eq!(me.shows(), "- plan\n- after|\n");
}

/// A line under the words of a cell stands in the cell, and the cursor in it.
#[test]
fn enter_in_a_cell() {
    let core = Core::of(&[GRID]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let cell = me.near.grids(1)[0].rows[0].cells[1];
    let section = me.shows_block(PAGE, cell);
    me.goes(Some(Caret { section, block: cell, at: 4 }));
    let spot = me.near.stamped(Caret { section, block: cell, at: 4 }, None).unwrap().spot;
    me.wishes(What::Enter(Enter { spot }));
    let Some(Caret { section: there, block, at: 0 }) = me.caret else { panic!("{:?}", me.caret) };
    assert_eq!((there, me.near.rows(section)[1].block), (section, block));
}

/// What is written in a cell leaves the grid as it is; a cell more is told.
#[test]
fn a_letter_changes_no_row_of_the_grid() {
    let core = Core::of(&[GRID]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let before = me.near.grids(1);
    let cell = before[0].rows[0].cells[1];
    let section = me.shows_block(PAGE, cell);
    me.goes(Some(Caret { section, block: cell, at: 4 }));
    me.writes("s");
    assert_eq!(me.near.grids(1), before);
    me.wishes(What::NewBlock(NewBlock { page: PAGE, blocks: vec![before[0].rows[0].block], at: NewAt::Under }));
    assert_eq!(me.near.grids(1)[0].rows[0].cells.len(), 3);
}

/// What is put under it then is all that it has, and the rows below are not its own.
#[test]
fn without_any_row_it_hides_nothing() {
    for view in ["grid", "table"] {
        let core = Core::of(&[&format!("- plan\n  tine.view:: {view}\n- after\n\t- more\n- end\n")]);
        let mut me = Screen::of(&core, ME, &[PAGE]);
        let plan = me.block("plan");
        let shown = me.near.put_under(1, plan, Some(&[]));
        me.draw(shown);
        assert_eq!(me.shows(), "- plan\n- after\n\t- more\n- end\n", "{view}");
    }
}

//! Cells of a table: all of them or none, each only if it says what it said.
use super::small::*;
use acts::*;
use page::{Field, PropertyName, written, written_of_page};
use rules::PageId;

fn property(name: &str) -> Field {
    Field::Property(PropertyName::of(name))
}
/// The cell of the block that begins with this line, as it is now.
fn cell(g: &Graph, line: &str, field: Field, to: &str) -> NewCell {
    let (page, block) = g.found(line);
    let kind = g.pages.get(page).unwrap().kind();
    let was = written(&block, kind, &field, &g.settings.properties).map_or(page::Print(0), |w| w.was);
    NewCell { page, block: Some(block.id), field, was, or: None, to: to.into() }
}
fn all(cells: Vec<NewCell>) -> What {
    What::SetCells(SetCells { cells, off: None })
}
fn becomes(text: &str, line: &str, field: Field, to: &str, wanted: &str) {
    let mut g = Graph::of(text);
    let what = all(vec![cell(&g, line, field, to)]);
    g.does(what);
    assert_eq!(g.text(), wanted);
}
fn why(g: &mut Graph, cells: Vec<NewCell>) -> WhyNotInCell {
    let before = g.text();
    let Reason::NotInCell(cell) = g.refuses(all(cells)) else { panic!("another reason") };
    assert_eq!(g.text(), before);
    cell.why
}

const ROW: &str = "- TODO [#A] paint\n  SCHEDULED: <2026-03-02 Mon>\n  owner:: Ivo\n- b\n";

#[test]
fn each_kind_of_field() {
    let first = "TODO [#A] paint";
    let is = |field, to, wanted: &str| becomes(ROW, first, field, to, &format!("{wanted}- b\n"));
    is(property("owner"), "[[Ada]]", "- TODO [#A] paint\n  SCHEDULED: <2026-03-02 Mon>\n  owner:: [[Ada]]\n");
    is(property("owner"), "  ", "- TODO [#A] paint\n  SCHEDULED: <2026-03-02 Mon>\n");
    is(property("cost"), "3", "- TODO [#A] paint\n  SCHEDULED: <2026-03-02 Mon>\n  owner:: Ivo\n  cost:: 3\n");
    is(Field::Title, "wall", "- TODO [#A] wall\n  SCHEDULED: <2026-03-02 Mon>\n  owner:: Ivo\n");
    is(Field::Priority, "", "- TODO paint\n  SCHEDULED: <2026-03-02 Mon>\n  owner:: Ivo\n");
    is(Field::State, "", "- [#A] paint\n  SCHEDULED: <2026-03-02 Mon>\n  owner:: Ivo\n");
    is(Field::Scheduled, "", "- TODO [#A] paint\n  owner:: Ivo\n");
    is(Field::Tags, "wood", "- TODO [#A] paint #wood\n  SCHEDULED: <2026-03-02 Mon>\n  owner:: Ivo\n");
}

#[test]
fn several_as_one_or_none() {
    let mut g = Graph::of(ROW);
    let cells = vec![
        cell(&g, "TODO [#A] paint", Field::State, "DONE"),
        cell(&g, "TODO [#A] paint", property("owner"), "Ada"),
        cell(&g, "b", Field::Title, "c"),
        cell(&g, "b", property("owner"), "Eva"),
        cell(&g, "b", property("owner"), "Eva"),
    ];
    let mut wrong = cells.clone();
    wrong.push(cell(&g, "b", Field::Deadline, "soon"));
    assert_eq!(why(&mut g, wrong), WhyNotInCell::NoDate);
    let mut two = cells.clone();
    two.push(cell(&g, "b", property("owner"), "Ivo"));
    assert_eq!(why(&mut g, two), WhyNotInCell::TwoValues);
    g.does(all(cells));
    assert_eq!(g.text(), "- DONE [#A] paint\n  SCHEDULED: <2026-03-02 Mon>\n  owner:: Ada\n- c\n  owner:: Eva\n");
}

#[test]
fn refused_if_somebody_was_there() {
    let text = "- a\n  Due-Date:: private\n  due_date:: Fri\n- b\n";
    let mut g = Graph::of(text);
    let mine = cell(&g, "a", property("due-date"), "Mon");
    let elsewhere = cell(&g, "a", Field::Title, "a new name");
    g.does(all(vec![elsewhere]));
    // a line of the same name that isn't shown was another one when it was opened
    let then = Graph::of(&text.replace("private", "urgent"));
    let was = cell(&then, "a", property("due-date"), "Mon").was;
    assert_eq!(why(&mut g, vec![NewCell { was, ..mine.clone() }]), WhyNotInCell::Changed);
    g.does(all(vec![mine.clone()]));
    assert_eq!(why(&mut g, vec![mine.clone()]), WhyNotInCell::Changed);
    let again = NewCell { or: Some("Mon".into()), to: "Tue".into(), ..mine };
    g.does(all(vec![again]));
    assert!(g.text().contains("due_date:: Tue"));
}

#[test]
fn what_nobody_can_write() {
    let mut g = Graph::of(&with_ids("- a\n  id:: A\n  ask #urgent cases\n- b\n"));
    for field in [Field::Page, property("id"), property("tine.view"), Field::Formula("x".into())] {
        let one = cell(&g, "a", field, "x");
        assert_eq!(why(&mut g, vec![one]), WhyNotInCell::OnlyShown);
    }
    let tag = cell(&g, "a", Field::Tags, "");
    assert_eq!(why(&mut g, vec![tag]), WhyNotInCell::InSentence);
    let words = cell(&g, "b", Field::Title, "x:: 1");
    assert_eq!(why(&mut g, vec![words]), WhyNotInCell::ReadsOtherwise);
    let state = cell(&g, "b", Field::State, "ready");
    assert_eq!(why(&mut g, vec![state]), WhyNotInCell::NoState);
}

#[test]
fn of_a_page_and_over_two_files() {
    let mut g = Graph::of("status:: open\n\n- a\n");
    g.and(OTHER, "pages/b.md", "- there\n");
    let of_page = |g: &Graph, page: PageId, to: &str| {
        let field = property("status");
        let was = written_of_page(g.pages.get(page).unwrap(), &field).unwrap().was;
        NewCell { page, block: None, field, was, or: None, to: to.into() }
    };
    let both = vec![of_page(&g, PAGE, "shut"), of_page(&g, OTHER, "new")];
    g.does(all(both));
    assert_eq!(g.text(), "status:: shut\n\n- a\n");
    assert!(g.text_of(OTHER).starts_with("status:: new"));
}

/// Its values go, also lines without one, and what the table says of it; a formula stays.
#[test]
fn a_whole_column_goes() {
    let text = "- work\n  tine.view:: table\n  tine.columns:: title; owner; cost\n  tine.group-by:: owner\n  tine.filter:: owner != 'x'\n\t- a\n\t  owner:: Ivo\n\t  cost:: 3\n\t- b\n\t  Owner::\n\t- c\n\t  owner:: Eva\n";
    let mut g = Graph::of(text);
    let cells = ["a", "b"].map(|line| cell(&g, line, property("owner"), ""));
    let (page, work) = g.found("work");
    let off = Some(ColumnOff { page, block: work.id, name: "owner".into() });
    let what = SetCells { cells: cells.into(), off };
    let mut late = what.clone();
    late.cells[0].was = page::Print(1);
    let Reason::NotInCell(why) = g.refuses(What::SetCells(late)) else { panic!() };
    assert_eq!(why.why, WhyNotInCell::Changed);
    g.does(What::SetCells(what));
    let wanted = "- work\n  tine.view:: table\n  tine.columns:: title; cost\n  tine.filter:: owner != 'x'\n\t- a\n\t  cost:: 3\n\t- b\n\t- c\n\t  owner:: Eva\n";
    assert_eq!(g.text(), wanted, "only the rows he was told of");
}

/// The first line may be a property's: a tag there would be part of its value.
#[test]
fn a_tag_goes_to_the_words_and_into_no_property() {
    let mut g = Graph::of("- start\n- owner:: Ada\n  details\n  more\n- cost:: 3\n");
    g.does(all(vec![cell(&g, "owner:: Ada", Field::Tags, "work")]));
    g.does(all(vec![cell(&g, "cost:: 3", Field::Tags, "work, home")]));
    assert_eq!(g.text(), "- start\n- owner:: Ada\n  details #work\n  more\n- cost:: 3\n  tags:: work, home\n");
}

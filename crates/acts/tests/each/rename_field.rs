//! A column of a table gets another name: in its rows and in what the table says of it, or nowhere.
use super::small::*;
use acts::*;
use rules::{PageId, apply};

const TABLE: &str = "- work\n  tine.view:: table\n  tine.sort:: owner desc; cost\n  tine.formula.who:: owner + '!'\n\t- a\n\t  Owner:: Ivo\n\t- b\n\t  cost:: 3\n\t- c\n\t  owner::\n";

fn row(g: &Graph, line: &str) -> FieldRow {
    let (page, block) = g.found(line);
    FieldRow { page, block: Some(block.id) }
}
fn rename(g: &Graph, rows: &[&str], new: &str) -> RenameField {
    let rows = rows.iter().map(|line| row(g, line)).collect();
    let (page, block) = g.found("work");
    RenameField { rows, old: "owner".into(), new: new.into(), page, block: block.id }
}
fn why(g: &mut Graph, what: RenameField) -> NoColumnName {
    let before = g.text();
    let Reason::NoColumnName(why) = g.refuses(What::RenameField(what)) else { panic!("another reason") };
    assert_eq!(g.text(), before);
    why
}

#[test]
fn the_rows_and_what_the_table_says() {
    let mut g = Graph::of(TABLE);
    let what = rename(&g, &["a", "b", "c", "a"], "Lead Person");
    g.does(What::RenameField(what));
    let wanted = TABLE
        .replace("owner desc", "lead-person desc")
        .replace("owner + ", "lead-person + ")
        .replace("Owner:: Ivo", "lead-person:: Ivo")
        .replace("  owner::\n", "  lead-person::\n");
    assert_eq!(g.text(), wanted);
    let rows = vec![row(&g, "a"), row(&g, "c")];
    assert_eq!(g.told, [Told::FieldRenamed { old: "owner".into(), new: "lead-person".into(), rows }]);
}

#[test]
fn a_query_finds_its_rows_again_on_all_pages() {
    let mut g = Graph::of("- work {{query (and (property owner) (not (property :owner Eva)))}}\n  tine.view:: table\n");
    g.and(OTHER, "pages/b.md", "owner:: Ada\n\n- there\n  owner:: Ivo\n- not told\n  owner:: Jan\n");
    let line = "work {{query (and (property owner) (not (property :owner Eva)))}}";
    let (page, block) = g.found(line);
    let rows = vec![FieldRow { page: OTHER, block: None }, row(&g, "there")];
    let what = RenameField { rows, old: "owner".into(), new: "lead".into(), page, block: block.id };
    g.does(What::RenameField(what));
    assert_eq!(g.text(), "- work {{query (and (property lead) (not (property :lead Eva)))}}\n  tine.view:: table\n");
    assert_eq!(g.text_of(OTHER), "lead:: Ada\n\n- there\n  lead:: Ivo\n- not told\n  owner:: Jan\n");
}

#[test]
fn a_page_that_says_it_in_its_first_bullet() {
    let mut g = Graph::of("- work\n  tine.view:: table\n");
    g.and(OTHER, "pages/b.md", "- owner:: Ada\n- x\n");
    let mut what = rename(&g, &[], "lead");
    what.rows = vec![FieldRow { page: OTHER, block: None }];
    g.does(What::RenameField(what));
    assert_eq!(g.text_of(OTHER), "lead:: Ada\n\n- x\n", "as it reads; the look of its file is the store's");
}

#[test]
fn between_the_lines_of_front_matter() {
    let mut g = Graph::of("- work\n  tine.view:: table\n");
    g.and(OTHER, "pages/b.md", "---\nowner: Ada\ncost: 3\n---\n\n- x\n");
    let mut what = rename(&g, &[], "lead");
    what.rows = vec![FieldRow { page: OTHER, block: None }];
    g.does(What::RenameField(what));
    assert!(g.text_of(OTHER).starts_with("---\nlead: Ada\ncost: 3\n---\n"), "{}", g.text_of(OTHER));
}

/// S077: whoever types beside it goes on in the same value.
#[test]
fn a_value_being_typed_stays() {
    let mut g = Graph::of(TABLE);
    let (page, block) = g.found("a");
    let at = block.text().find("Ivo").unwrap() + 2;
    let spot = rules::Spot { page, block: block.id, behind: block.behind(at) };
    let letter = g.wish(What::Type(Type { spot, text: "XY".into(), instead_of: None }));
    let Outcome::Edited(typed) = g.outcome(&letter) else { panic!() };
    let what = rename(&g, &["a"], "lead");
    g.does(What::RenameField(what));
    g.pages = apply(&g.pages, &typed.edit);
    assert!(g.text().contains("\t- a\n\t  lead:: IvXYo\n"), "{}", g.text());
}

#[test]
fn nothing_if_it_can_not_be_so_everywhere() {
    let mut g = Graph::of(&format!("{TABLE}\t- d\n\t  owner:: 1\n\t  lead:: 2\n"));
    let of = |g: &Graph, new| rename(g, &["a", "c"], new);
    let what = rename(&g, &["a", "d"], "lead");
    assert!(matches!(why(&mut g, what), NoColumnName::IsUsed(_)));
    for (new, wanted) in [
        ("cost", NoColumnName::IsNamed),
        ("who", NoColumnName::IsNamed),
        ("2nd", NoColumnName::NotInFormula),
        ("id", NoColumnName::OfPrograms),
        ("Scheduled", NoColumnName::OfPrograms),
        ("tine.view", NoColumnName::OfPrograms),
        ("a::b", NoColumnName::CannotBe),
    ] {
        let what = of(&g, new);
        assert_eq!(why(&mut g, what), wanted, "{new}");
    }
    let what = of(&g, " ");
    assert_eq!(g.refuses(What::RenameField(what)), Reason::NoName);
    let what = of(&g, "a\n- b");
    let before = g.text();
    g.refuses(What::RenameField(what));
    assert_eq!(g.text(), before);
}

/// So many as the largest page has: not once through the page for each letter.
#[test]
fn a_long_page_at_once() {
    let rows: String = (0..2000).map(|n| format!("\t- row {n}\n\t  owner:: {n}\n")).collect();
    let g = Graph::of(&format!("- work\n  tine.view:: table\n{rows}"));
    let all = g.pages.get(PAGE).unwrap().blocks().skip(1).map(|b| FieldRow { page: PAGE, block: Some(b.id) }).collect();
    let (page, block) = g.found("work");
    let what = RenameField { rows: all, old: "owner".into(), new: "lead".into(), page, block: block.id };
    let mut g = g;
    let wish = g.wish(What::RenameField(what));
    let start = std::time::Instant::now();
    let Outcome::Edited(done) = g.outcome(&wish) else { panic!() };
    println!("2000 rows: {:?}", start.elapsed());
    g.make(done);
    assert_eq!(g.text().matches("lead:: ").count(), 2000);
    let _: PageId = page;
}

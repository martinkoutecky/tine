//! A column of a table gets another name, or goes: what the rows say then, and the block that shows the table (09).
use page::{
    Field, Kind, LookChange, NoSuchColumn, PropertyName, rename_property, set_answer_look, table_of_children,
    with_other_column,
};
use rules::{Block, BlockId, Page, PageId, Stamp, Stamps};

fn page(path: &str, text: &str) -> Page {
    let row = page::read(text.as_bytes(), page::Kind::of(path).unwrap(), &mut Stamps::of(1)).row;
    Page::of(PageId(Stamp::new(0, 1)), "a".into(), path, row)
}
/// The text of this block once `owner` is called `lead`.
fn renamed(path: &str, text: &str, row: usize) -> Option<String> {
    let page = page(path, text);
    let mut said = page.row()[row].text().to_owned();
    for patch in rename_property(&page, row, &"owner".into(), &"Lead".into())?.into_iter().rev() {
        said.replace_range(patch.part, &patch.text);
    }
    Some(said)
}

#[test]
fn every_line_of_it_and_nothing_else() {
    let text = "- owner of it\n  Owner:: Ivo, owner:: 1\n  cost:: 3\n  owner::\n  ```\n  owner:: in code\n  ```\n";
    let wanted = "owner of it\nlead:: Ivo, owner:: 1\ncost:: 3\nlead::\n```\nowner:: in code\n```";
    assert_eq!(renamed("pages/a.md", text, 1).as_deref(), Some(wanted));
    let org = "#+OWNER: Ivo\n* a\n:PROPERTIES:\n:owner: Ada\n:cost: 3\n:END:\n";
    assert_eq!(renamed("pages/a.org", org, 0).as_deref(), Some("#+lead: Ivo"));
    assert_eq!(renamed("pages/a.org", org, 1).as_deref(), Some("a\n:PROPERTIES:\n:lead: Ada\n:cost: 3\n:END:"));
    assert_eq!(renamed("pages/a.md", "owner:: Ivo\ncost:: 3\n\n- a\n", 0).as_deref(), Some("lead:: Ivo\ncost:: 3"));
}

#[test]
fn not_if_it_has_the_other_one_too() {
    assert_eq!(renamed("pages/a.md", "- a\n  owner:: Ivo\n  lead:: Ada\n", 1), None);
    assert_eq!(renamed("pages/a.md", "- a\n  lead:: Ada\n", 1), None);
    assert_eq!(renamed("pages/a.md", "- a\n  cost:: 3\n", 1).as_deref(), Some("a\ncost:: 3"));
}

/// The lines that change, `-` for one that goes.
fn look(text: &str, new: Option<&str>) -> Result<Vec<String>, NoSuchColumn> {
    let block = Block::new(BlockId(Stamp::new(0, 1)), 0, format!("a\n{text}"), Stamp::new(1, 1));
    let new = new.map(PropertyName::of);
    let lines = with_other_column(&block, Kind::Markdown, &Field::Property("owner".into()), new.as_ref())?;
    Ok(lines.into_iter().map(|(name, value)| format!("{} {}", name.as_page(), value.unwrap_or("-".into()))).collect())
}

#[test]
fn what_the_table_says_of_it() {
    let table: &[(&str, &str, &str)] = &[
        ("tine.columns:: title; prop:owner;  ?? ;cost", "title; prop:page;  ?? ;cost", "title;  ?? ;cost"),
        ("tine.block-columns:: owner", "prop:page", ""),
        ("tine.sort:: Owner desc; cost", "prop:page desc; cost", "cost"),
        ("tine.group-by:: prop:owner", "prop:page", "-"),
        ("tine.fields:: state=state;owner=enum:owner,b", "state=state;prop:page=enum:owner,b", "state=state"),
        ("tine.col-aggregates:: owner=count; cost=sum", "prop:page=count; cost=sum", "cost=sum"),
        ("tine.table-widths:: title=300;prop%3Aowner=120", "title=300;prop%3Apage=120", "title=300"),
        ("query-properties:: [:block :owner :cost]", "[:block :page :cost]", "[:block :cost]"),
        ("query-sort-by:: owner", "page", "-"),
    ];
    for (line, _, gone) in table {
        let name = line.split_once("::").unwrap().0;
        assert_eq!(look(line, None), Ok(vec![format!("{name} {gone}")]), "{line}");
    }
    for (line, renamed, _) in &table[..7] {
        let name = line.split_once("::").unwrap().0;
        assert_eq!(look(line, Some("page")), Ok(vec![format!("{name} {renamed}")]), "{line}");
    }
    assert_eq!(
        look("query-properties:: [:block :owner]", Some("lead")),
        Ok(vec!["query-properties [:block :lead]".into()])
    );
    assert_eq!(look("tine.sort:: cost\nnote:: owner", Some("lead")), Ok(vec![]));
}

#[test]
fn formulas_and_the_filter_go_along() {
    let said = "tine.formula.pay:: ( (owner.length)) * 2\ntine.filter:: owner == \"owner\"";
    let wanted = vec!["tine.formula.pay ( (lead.length)) * 2".to_owned(), "tine.filter lead == \"owner\"".to_owned()];
    assert_eq!(look(said, Some("lead")), Ok(wanted));
    assert_eq!(look(said, None), Ok(vec![]));
    assert_eq!(look(said, Some("2nd")), Err(NoSuchColumn::NotInFormula));
    assert_eq!(look(said, Some("pay")), Err(NoSuchColumn::IsNamed));
    assert_eq!(look("tine.columns:: owner; lead", Some("Lead")), Err(NoSuchColumn::IsNamed));
}

/// Of a table of what is under a block: the order changes, the kinds stay, and what nobody here can read too.
#[test]
fn the_order_of_its_fields() {
    let said = |line: &str| {
        let text = format!("a\ntine.view:: table\n{line}");
        let block = Block::new(BlockId(Stamp::new(0, 1)), 0, text, Stamp::new(1, 1));
        let these = vec![Field::Title, Field::Property("cost".into()), Field::State, Field::Property("tags".into())];
        let read = table_of_children(&block, Kind::Markdown).unwrap().looks.blocks;
        assert_eq!(read.columns, None);
        let all = set_answer_look(&block, Kind::Markdown, false, &LookChange::Fields(these));
        (read.fields, all[0].1.clone().unwrap())
    };
    assert_eq!(said(""), (None, "title=title; cost; state=state; prop:tags".into()));
    let (read, now) = said("tine.fields:: owner=enum:a,b;cost=number; ??=");
    assert_eq!(now, "title=title; cost=number; state=state; prop:tags; owner=enum:a,b; ??=");
    assert_eq!(
        read.map(|all| all[..2].to_vec()),
        Some(vec![Field::Property("owner".into()), Field::Property("cost".into())])
    );
}

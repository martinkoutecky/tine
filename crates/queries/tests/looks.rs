//! How an answer is to look (chapter 08): the text of the query and the block that it stands in say it together, and where they
//! disagree the block's properties win.
use page::{AnswerLook, Day, Field, GroupBy, Language, Looks, Moment, Settings, SortBy, Total, TotalOf, View};
use queries::{Asked, Key, NotRun, Query, WhyLeftOut, WhyNotRun};

fn read(text: &str, looks: &Looks) -> Result<Query, NotRun> {
    let now = Moment { day: Day::new(2026, 12, 10).unwrap(), hour: 9, minute: 0, second: 0 };
    Query::read(text, Language::Logseq, looks, None, Asked { now, here: None, settings: &Settings::default() })
}
fn alone(text: &str) -> Query {
    read(text, &Looks::default()).unwrap_or_else(|why| panic!("{text}: {why:?}"))
}
fn field(name: &str) -> Field {
    Field::named(name).unwrap()
}
fn by(name: &str, descending: bool) -> SortBy {
    SortBy { field: field(name), descending }
}

#[test]
fn what_the_text_says() {
    let query = alone("(and (task TODO) (group-by page) (aggregate count) (aggregate sum cost) (aggregate avg cost))");
    assert_eq!(query.shown.group, Some(Field::Page));
    let of_cost = |how| TotalOf::Field(field("cost"), how);
    assert_eq!(query.shown.totals, [TotalOf::Count, of_cost(Total::Sum), of_cost(Total::Average)]);
    assert_eq!(query.left_out, []);
    for text in ["(task TODO) table", "(task TODO) {:table-view? true}", "{:query (task TODO) :table-view? true}"] {
        assert_eq!(alone(text).shown.view, View::Table, "{text}");
    }
    let shown = alone("{:query (task TODO) :breadcrumb-show? false :group-by-page? false}").shown;
    assert_eq!((shown.view, shown.ways, shown.by_page), (View::List, false, false));
    let refused = |text: &str| read(text, &Looks::default()).unwrap_err().why;
    assert_eq!(refused("(and a (aggregate most cost))"), WhyNotRun::NotKnown);
    assert_eq!(refused("(and a (aggregate sum))"), WhyNotRun::NotWhole);
}

#[test]
fn the_block_wins() {
    let text = "(and (task TODO) (sort-by page) (sample 3) (group-by page))";
    let sort = |blocks: AnswerLook| read(text, &Looks { blocks, ..Looks::default() }).unwrap();
    let query = sort(AnswerLook { sort: Some(vec![by("cost", false)]), sample: Some(5), ..AnswerLook::default() });
    assert_eq!((query.order[0].what.clone(), query.order[0].ascending), (Key::Property("cost".into()), true));
    assert_eq!((query.order.len(), query.sample), (1, Some(5)));
    let plain = &query.shown.plain;
    assert_eq!((plain.sort.clone(), plain.sample), (Some(vec![by("page", true)]), Some(3)), "what it would be without");
    let none =
        AnswerLook { sort: Some(vec![]), sample: Some(0), group: Some(GroupBy::Nothing), ..AnswerLook::default() };
    let query = sort(none);
    assert_eq!((query.order.len(), query.sample, query.shown.group), (0, None, None));
}

#[test]
fn the_order_of_logseqs_table_is_for_a_table() {
    let logseq = |view| Looks {
        logseq: AnswerLook { view, sort: Some(vec![by("cost", true)]), ..AnswerLook::default() },
        ..Looks::default()
    };
    assert_eq!(read("(task TODO)", &logseq(None)).unwrap().order.len(), 0);
    let table = read("(task TODO)", &logseq(Some(View::Table))).unwrap();
    assert_eq!((table.order.len(), table.shown.plain.view), (1, Some(View::Table)));
    assert_eq!(read("(task TODO) table", &logseq(None)).unwrap().order.len(), 1);
}

#[test]
fn what_cant_be_shown_yet_is_named() {
    let blocks = AnswerLook {
        view: Some(View::Board),
        sort: Some(vec![SortBy { field: Field::Formula("rest".into()), descending: false }]),
        ..AnswerLook::default()
    };
    let query = read("(task TODO)", &Looks { blocks, ..Looks::default() }).unwrap();
    let said: Vec<_> = query.left_out.iter().map(|part| (part.part.as_str(), part.why)).collect();
    assert_eq!(said, [("board", WhyLeftOut::NotBuilt)]);
}

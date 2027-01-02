//! How an answer stands (chapter 08): in its order, its groups, with totals and as a table, as the block says it.
use crate::small::Small;
use facts::{Answer, Arranged, AskedQuery, Cell, Found, Lists, Question, Totalled};
use page::Kind;
use queries::Half;
use rules::{Block, BlockId, Stamp};

const FILES: &[(&str, &str)] = &[
    ("journals/2026_12_09.md", "- TODO [#B] call [[Ada]] #phone\n  cost:: 3\n"),
    (
        "pages/Shed.md",
        "alias:: hut\n\n- TODO mend #wood #tools\n  cost:: 10\n  SCHEDULED: <2026-12-12 Sat>\n\t- TODO nail #wood\n- DOING [#A] paint\n  cost:: about 5\n",
    ),
    ("pages/Soil.md", "- TODO [#B] dig\n  cost:: 0.2\n  see:: [[hut]], [[Ada]]\n- TODO rest\n  see:: [[Shed]]\n"),
];

pub(crate) fn asked(block: &str) -> AskedQuery {
    let block = Block::new(BlockId(Stamp::new(9, 9)), 1, block.to_owned(), Stamp::new(9, 9));
    let written = page::queries(&block, Kind::Markdown).into_iter().next().unwrap();
    AskedQuery {
        text: written.text,
        language: written.language,
        looks: written.looks,
        here: None,
        within: None,
        draw: 1,
        half: None,
        seen: vec![],
        stays: vec![],
    }
}

fn answer(block: &str) -> (Small, Answer) {
    let graph = Small::of(FILES);
    let answer = graph.ask(&mut Lists::default(), &Question::Query(asked(block)));
    (graph, answer)
}

/// The first lines of the results, or their names.
fn rows((graph, answer): &(Small, Answer)) -> Vec<String> {
    match &answer.rows {
        Found::Blocks(sections) => {
            let first = |page, block| {
                let page = graph.graph.pages.get(page).unwrap();
                page.block(block).unwrap().text().lines().next().unwrap().to_owned()
            };
            sections.iter().flat_map(|s| s.blocks.iter().map(move |hit| first(s.page, hit.block))).collect()
        }
        Found::Names(names) => names.iter().map(|n| n.name.clone()).collect(),
        other => panic!("{other:?}"),
    }
}
fn arranged((_, answer): &(Small, Answer)) -> &Arranged {
    answer.arranged.as_ref().unwrap()
}
fn words(cell: &Cell) -> String {
    cell.iter()
        .map(|piece| if piece.page.is_some() { format!("[{}]", piece.words) } else { piece.words.clone() })
        .collect()
}
fn said(totals: &[Totalled]) -> Vec<String> {
    totals.iter().map(|t| format!("{}: {} ({})", t.of.name(), t.value, t.left_out)).collect()
}
/// Each group with how many it has, and its totals.
fn groups(answer: &(Small, Answer)) -> Vec<String> {
    let one = |g: &facts::Group| format!("{} {} {}", words(&g.of), g.results, said(&g.totals).join(", "));
    arranged(answer).groups.iter().map(|g| one(g).trim().to_owned()).collect()
}

const MEND: &str = "TODO mend #wood #tools";
const CALL: &str = "TODO [#B] call [[Ada]] #phone";
const DIG: &str = "TODO [#B] dig";
const PAINT: &str = "DOING [#A] paint";
const REST: &str = "TODO rest";

#[test]
fn it_is_sorted_as_the_block_says_and_not_the_text() {
    let by_two = answer("{{query (and (task TODO DOING) (sort-by page))}}\ntine.sort:: priority desc; page");
    assert_eq!(rows(&by_two), [PAINT, CALL, DIG, MEND, REST]);
    let by_none = answer("{{query (and (task TODO DOING) (sort-by priority))}}\ntine.sort::");
    assert_eq!(rows(&by_none), [CALL, MEND, PAINT, DIG, REST]);
}

#[test]
fn a_result_stands_in_the_group_of_each_of_its_values() {
    let by_tag = answer("{{query (task TODO DOING)}}\ntine.group-field:: tags\ntine.col-aggregates:: count; cost=sum");
    let wanted = [
        "[phone] 1 count: 1 (0), cost=sum: 3 (0)",
        "[tools] 1 count: 1 (0), cost=sum: 10 (0)",
        "[wood] 1 count: 1 (0), cost=sum: 10 (0)",
    ];
    assert_eq!(groups(&by_tag)[..3], wanted);
    assert_eq!(
        groups(&by_tag)[3],
        "3 count: 3 (0), cost=sum: 0.2 (1)",
        "at last those without, of which one can't be added"
    );
    assert_eq!(rows(&by_tag), [CALL, MEND, MEND, PAINT, DIG, REST]);
    assert_eq!(arranged(&by_tag).results, 5, "each is counted once");
    assert_eq!(said(&arranged(&by_tag).totals), ["count: 5 (0)", "cost=sum: 13.2 (1)"]);
}

#[test]
fn groups_stand_in_an_order_of_their_own() {
    let heads = |field: &str| groups(&answer(&format!("{{{{query (task TODO DOING)}}}}\ntine.group-field:: {field}")));
    assert_eq!(heads("priority"), ["A 1", "B 2", "2"]);
    assert_eq!(heads("page"), ["[Dec 9th, 2026] 1", "[Shed] 2", "[Soil] 2"]);
    assert_eq!(heads("prop:see"), ["[Ada] 1", "[Shed] 2", "3"], "one page by any of its names");
    assert_eq!(heads(""), [""; 0]);
}

/// Those with most results first; what has no such field stays behind them, however many it is.
#[test]
fn groups_stand_by_how_many_they_hold() {
    let heads = |lines: &str| groups(&answer(&format!("{{{{query (task TODO DOING)}}}}\ntine.group-field:: {lines}")));
    assert_eq!(heads("priority\ntine.group-order:: count"), ["B 2", "A 1", "2"]);
    assert_eq!(heads("prop:see\ntine.group-order:: count"), ["[Shed] 2", "[Ada] 1", "3"]);
    assert_eq!(heads("page\ntine.group-order:: count"), ["[Shed] 2", "[Soil] 2", "[Dec 9th, 2026] 1"]);
    assert_eq!(heads("page\ntine.group-order::"), heads("page"));
}

/// `cost:: 10` and `cost:: [[10]]` look alike and are two: a number and a page.
#[test]
fn no_two_groups_have_the_same_key() {
    let graph = Small::of(&[(
        "pages/a.md",
        "- TODO a\n  cost:: 10\n- TODO b\n  cost:: [[10]]\n- TODO c\n- TODO d\n  cost:: 10.0\n",
    )]);
    let question = Question::Query(asked("{{query (task TODO)}}\ntine.group-field:: prop:cost"));
    let groups = graph.ask(&mut Lists::default(), &question).arranged.unwrap().groups;
    assert_eq!(
        groups.iter().map(|g| (words(&g.of), g.results)).collect::<Vec<_>>(),
        [("10".into(), 2), ("[10]".into(), 1), ("".into(), 1)]
    );
    assert_eq!(groups.iter().map(|g| &g.key).collect::<std::collections::BTreeSet<_>>().len(), 3);
}

/// Words come after the numbers, up or down, and last what has neither.
#[test]
fn what_is_no_number_comes_after_them_either_way() {
    let sorted = |way: &str| rows(&answer(&format!("{{{{query (task TODO DOING)}}}}\ntine.sort:: cost{way}")));
    assert_eq!(sorted(""), [DIG, CALL, MEND, PAINT, REST]);
    assert_eq!(sorted(" desc"), [MEND, CALL, DIG, PAINT, REST]);
}

/// One answer to what number a text means, for the order and for the sum (chapter 09: by size, everywhere).
#[test]
fn what_is_sorted_as_a_number_is_added_as_one() {
    let table = |costs: &[&str]| {
        let page: String = costs.iter().map(|c| format!("- TODO of {c}\n  cost:: {c}\n")).collect();
        let text = "{{query (task TODO)}}\ntine.view:: table\ntine.sort:: cost\ntine.columns:: cost\ntine.col-aggregates:: cost=sum";
        let it = Small::of(&[("pages/a.md", &page)]).ask(&mut Lists::default(), &Question::Query(asked(text)));
        let arranged = it.arranged.unwrap();
        (arranged.cells.iter().map(|row| words(&row[0])).collect::<Vec<_>>(), said(&arranged.totals))
    };
    let (order, sum) = table(&["+3", "10", ".5", "x"]);
    assert_eq!(
        (order, sum),
        (vec![".5".into(), "+3".into(), "10".into(), "x".into()], vec!["cost=sum: 13.5 (1)".into()])
    );
    let (order, sum) = table(&["10 h", "2 h", "3", "4 h", "1,000"]);
    let wanted = ["2 h", "3", "4 h", "10 h", "1,000"].map(String::from).to_vec();
    assert_eq!((order, sum), (wanted, vec!["cost=sum: 19 (1)".into()]));
}

#[test]
fn a_table_has_the_columns_that_its_results_have() {
    let table = answer("{{query (task TODO DOING)}}\ntine.view:: table");
    let names: Vec<String> = arranged(&table).columns.iter().map(page::Field::name).collect();
    assert_eq!(names, ["title", "state", "priority", "scheduled", "tags", "page", "cost", "see"]);
    let cells = |row: usize| arranged(&table).cells[row].iter().map(words).collect::<Vec<_>>();
    assert_eq!(cells(1), ["mend #wood #tools", "TODO", "", "Dec 12th, 2026", "[wood], [tools]", "[Shed]", "10", ""]);
    assert_eq!(cells(3)[7], "[hut], [Ada]");
    let chosen = answer("{{query (task TODO)}}\ntine.view:: table\ntine.columns:: page; nobody has it");
    assert_eq!(arranged(&chosen).columns.len(), 2, "also one that no result has");
    assert_eq!(arranged(&chosen).cells[0].iter().map(words).collect::<Vec<_>>(), ["[Dec 9th, 2026]", ""]);
}

#[test]
fn the_words_of_a_block_in_org_are_without_its_drawers() {
    let graph = Small::of(&[(
        "pages/Soil.org",
        "* TODO dig\nSCHEDULED: <2026-12-12 Sat>\n:PROPERTIES:\n:cost: 2\n:END:\n:LOGBOOK:\nCLOCK: [2026-12-09 Wed 10:00]\n:END:\ndeep\n",
    )]);
    let question = Question::Query(asked("{{query (task TODO)}}\ntine.view:: table\ntine.columns:: title; cost"));
    let answer = graph.ask(&mut Lists::default(), &question);
    assert_eq!(answer.arranged.unwrap().cells[0].iter().map(words).collect::<Vec<_>>(), ["dig\ndeep", "2"]);
}

#[test]
fn the_count_is_the_same_in_every_view() {
    for view in ["list", "table", "search", "board"] {
        let shown = answer(&format!("{{{{query (task TODO DOING)}}}}\ntine.view:: {view}"));
        assert_eq!((arranged(&shown).results, shown.1.left_out.len()), (5, usize::from(view == "board")), "{view}");
    }
}

#[test]
fn a_handful_says_of_how_many_it_is() {
    let some = answer("{{query (and (task TODO DOING) (sample 4))}}\ntine.sample:: 2");
    assert_eq!((rows(&some).len(), arranged(&some).results, arranged(&some).matches), (2, 2, 5));
    let all = answer("{{query (and (task TODO DOING) (sample 2))}}\ntine.sample::");
    assert_eq!((rows(&all).len(), arranged(&all).plain.sample), (5, Some(2)));
}

#[test]
fn more_is_said_of_groups_and_rows_that_are_not_shown() {
    let graph = Small::of(FILES);
    let question = Question::Query(asked("{{query (task TODO DOING)}}\ntine.group-field:: tags"));
    let mut one = [facts::Asked::new(question, 2)];
    let answer =
        crate::small::answers(&graph.graph, crate::small::clock(), &mut Lists::default(), &mut one).unwrap().remove(0);
    let shown: Vec<(usize, usize)> = answer.arranged.unwrap().groups.iter().map(|g| (g.shown, g.results)).collect();
    assert_eq!((shown, answer.more), (vec![(1, 1), (1, 1), (0, 1), (0, 3)], 4));
}

#[test]
fn it_is_copied_as_an_outline() {
    let graph = Small::of(FILES);
    let text = |block: &str| {
        let answer = graph.ask(&mut Lists::default(), &Question::QueryAsText(asked(block)));
        let Found::Text(text) = answer.rows else { panic!("{:?}", answer.rows) };
        text
    };
    let shed = "- [[Shed]]\n\t- TODO mend #wood #tools\n\t  cost:: 10\n\t  SCHEDULED: <2026-12-12 Sat>\n\t\t- TODO nail #wood\n";
    assert_eq!(text("{{query (property cost 10)}}"), shed);
    assert_eq!(text("{{query (task TODO)}}\ntine.filter:: cost == 10"), shed);
    let by_state = text("{{query (and (page Shed) (task TODO DOING))}}\ntine.group-field:: state");
    assert!(by_state.starts_with("- TODO\n\t- [[Shed]]\n\t\t- TODO mend"), "{by_state}");
    assert!(by_state.contains("\n- DOING\n\t- [[Shed]]\n\t\t- DOING [#A] paint\n"), "{by_state}");
}

#[test]
fn a_reference_in_a_table_shows_the_words_of_its_block() {
    let id = "60f5e0c1-1111-4222-8333-444455556666";
    let files =
        [("pages/a.md", format!("- TODO see (({id})) soon")), ("pages/b.md", format!("- **milk**\n  id:: {id}"))];
    let graph = Small::of(&files.each_ref().map(|(file, text)| (*file, text.as_str())));
    let asked = asked("{{query (task TODO)}}\ntine.view:: table");
    let answer = graph.ask(&mut Lists::default(), &Question::Query(asked));
    let cells = &answer.arranged.as_ref().unwrap().cells;
    assert!(cells[0].iter().any(|cell| words(cell) == "see milk soon"), "{cells:?}");
}

const TREES: &[(&str, &str)] = &[
    ("journals/2026_12_09.md", "- planted an oak\n- and a pine by [[Oak lane]]\n"),
    ("pages/Oak.md", "alias:: Eiche\n\n- hard wood\n\t- burns\n- TODO not a pine\n"),
    ("pages/Pine.md", "- soft wood\n"),
    ("pages/Wood.md", "- oak\n- TODO pine\n"),
];

/// Pages and blocks are found apart, and a page counts by its name, by its text as a whole, or by either (chapter 07).
#[test]
fn pages_beside_the_blocks() {
    let graph = Small::of(TREES);
    let found = |half, scope: &str, text: &str| {
        let block = format!("{{{{tine-query {text}}}}}\ntine.result-kinds:: pages-and-blocks\n{scope}");
        let question = Question::Query(AskedQuery { half: Some(half), ..asked(&block) });
        rows(&(Small::of(TREES), graph.ask(&mut Lists::default(), &question)))
    };
    let pages = |scope, text| found(Half::Pages, scope, text);
    let (text, either) = ("tine.page-match-scope:: content", "tine.page-match-scope:: both");
    let oak = "@block and content match 'oak'";
    assert_eq!(
        found(Half::Blocks, "", oak),
        ["- planted an oak", "- and a pine by [[Oak lane]]", "- oak"].map(|t| &t[2..])
    );
    assert_eq!(pages("", oak), ["Oak", "Oak lane"]);
    assert_eq!(pages(text, oak), ["Dec 9th, 2026", "Wood"]);
    assert_eq!(pages(either, oak), ["Dec 9th, 2026", "Oak", "Oak lane", "Wood"]);
    assert_eq!(pages("", "@block and content match 'eiche oak'"), ["Oak"], "by all its names");
    assert_eq!(pages(text, "@block and content match 'burns hard'"), ["Oak"], "in several blocks");
    assert_eq!(pages(text, "@block and content match 'oak -pine'"), Vec::<String>::new());
    assert_eq!(pages(text, "@block and content match 'wood OR planted'"), ["Dec 9th, 2026", "Oak", "Pine"]);
    assert_eq!(pages("", "@block and content match 'oak' and task = 'TODO'"), ["Oak"]);
    assert_eq!(pages("", "@block and content match 'oak' and not task = 'TODO'"), ["Oak lane"]);
    assert_eq!(pages("", "@page and name like 'p%'"), ["Pine"]);
    assert_eq!(found(Half::Blocks, "", "@page and name like 'p%'"), ["soft wood"]);
    assert_eq!(pages("", "@block and content match ''"), Vec::<String>::new());
}

/// The words of a query are no reason to find the page it stands on.
#[test]
fn a_query_does_not_find_its_own_page() {
    let block = "{{tine-query @block and content match 'oak'}}\ntine.result-kinds:: pages-and-blocks\ntine.page-match-scope:: content";
    let page = format!("- {}\n", block.replace('\n', "\n  "));
    let trees = |more: &str| Small::of(&[("pages/Trees.md", &format!("{page}{more}")), ("pages/Wood.md", "- oak\n")]);
    let pages = |graph: Small| {
        let on = |page: &&std::sync::Arc<rules::Page>| page.row().iter().any(|b| b.text().contains("tine-query"));
        let page = graph.graph.pages.iter().find(on).unwrap();
        let own = (page.id, page.row().iter().find(|b| b.text().contains("tine-query")).unwrap().id);
        let question = AskedQuery { half: Some(Half::Pages), within: Some(own), ..asked(block) };
        let answer = graph.ask(&mut Lists::default(), &Question::Query(question));
        rows(&(graph, answer))
    };
    assert_eq!(pages(trees("")), ["Wood"]);
    assert_eq!(pages(trees("- an oak\n")), ["Trees", "Wood"]);
}

/// Else each search that was saved would be found by every later one for the same word; the words beside it are found.
#[test]
fn the_text_of_another_query_is_not_found() {
    let saved = "- {{tine-query @block and content match 'oak'}}\n- my oak list {{query [[Oak]]}}\n- #+BEGIN_QUERY\n  {:query \"oak\"}\n  #+END_QUERY\n";
    let graph = Small::of(&[
        ("pages/Saved.md", saved),
        ("pages/Only.md", "- {{tine-query @block and content match 'oak'}}\n"),
        ("pages/Wood.md", "- oak\n"),
    ]);
    let found = |half| {
        let block = "{{tine-query @block and content match 'oak'}}\ntine.result-kinds:: pages-and-blocks\ntine.page-match-scope:: content";
        let question = Question::Query(AskedQuery { half: Some(half), ..asked(block) });
        let answer = graph.ask(&mut Lists::default(), &question);
        match answer.rows {
            Found::Names(names) => names.into_iter().map(|n| n.name).collect::<Vec<_>>(),
            Found::Blocks(all) => all.into_iter().flat_map(|s| s.blocks).map(|hit| hit.words).collect(),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(found(Half::Pages), ["Saved", "Wood"]);
    assert_eq!(found(Half::Blocks), ["my oak list {{query [[Oak]]}}", "oak"]);
}

/// What was sought is marked in what is found.
#[test]
fn the_words_are_marked() {
    let graph = Small::of(TREES);
    let marked = |text: &str| -> Vec<String> {
        let answer = graph.ask(&mut Lists::default(), &Question::Query(asked(&format!("{{{{tine-query {text}}}}}"))));
        let Found::Blocks(sections) = answer.rows else { panic!() };
        let hits = sections.into_iter().flat_map(|s| s.blocks);
        hits.map(|hit| hit.marks.iter().map(|(from, to)| &hit.words[*from..*to]).collect::<Vec<_>>().join(","))
            .collect()
    };
    assert_eq!(
        marked("@block and content match 'wood' and content match 'h OR s' and not content match 'z'"),
        ["h,wood", "s,wood"]
    );
}

/// Page results show their properties to be edited (chapter 08), wherever they stand: above the blocks, or in a first bullet
/// that says nothing else.
#[test]
fn what_a_page_says_of_itself_stands_under_its_name() {
    let graph = Small::of(&[
        ("pages/Above.md", "kind:: plot\n\n- x\n"),
        ("pages/Bullet.md", "- kind:: plot\n- x\n"),
        ("pages/None.md", "- x [[Above]]\n"),
    ]);
    let ask = |text: &str| graph.ask(&mut Lists::default(), &Question::Query(asked(text))).arranged.unwrap().heads;
    assert_eq!(ask("{{query (page-property kind plot)}}").iter().filter(|head| head.is_some()).count(), 2);
}

/// What stands under a block, as the table that it says it is (09).
fn under(page: &str, block: &str) -> (Small, Answer) {
    let graph = Small::of(&[("pages/Work.md", page), ("pages/Other.md", "- TODO elsewhere\n")]);
    let found = |p: &std::sync::Arc<rules::Page>| {
        Some((p.clone(), p.row().iter().find(|b| b.text().starts_with(block))?.clone()))
    };
    let (on, own) = graph.graph.pages.iter().find_map(found).unwrap();
    let written = page::table_of_children(&own, Kind::Markdown).unwrap();
    let question = AskedQuery {
        text: written.text,
        language: written.language,
        looks: written.looks,
        here: None,
        within: Some((on.id, own.id)),
        draw: 1,
        half: None,
        seen: vec![],
        stays: vec![],
    };
    let answer = graph.ask(&mut Lists::default(), &Question::Query(question));
    (graph, answer)
}

#[test]
fn a_table_has_the_fields_it_names_first_and_hides_none() {
    let answer = under(
        "- t\n  tine.view:: table\n  tine.fields:: cost=number;note;state=state\n\t- TODO [#A] a\n\t  who:: Ada\n\t  cost:: 3\n",
        "t",
    );
    let names: Vec<String> = arranged(&answer).columns.iter().map(page::Field::name).collect();
    assert_eq!(names, ["title", "cost", "note", "state", "priority", "who"]);
}

#[test]
fn a_table_has_the_blocks_directly_under_its_own() {
    let page = "- before\n\t- not this\n- work\n  tine.view:: table\n\t- TODO [#A] paint\n\t  owner:: Ivo\n\t\t- deeper\n\t\t  owner:: Eva\n\t- mend\n\t  owner:: [[Ada]]\n\t  cost:: 3\n\t- a comment\n\t  tine.quote::\n- after\n";
    let all = under(page, "work");
    assert_eq!(rows(&all), ["TODO [#A] paint", "mend"]);
    let table = arranged(&all);
    let columns: Vec<String> = table.columns.iter().map(page::Field::name).collect();
    assert_eq!(columns, ["title", "state", "priority", "cost", "owner"], "the page is that of all");
    let cells: Vec<Vec<String>> = table.cells.iter().map(|row| row.iter().map(words).collect()).collect();
    assert_eq!(cells, [["paint", "TODO", "A", "", "Ivo"], ["mend", "", "", "3", "[Ada]"]]);
    assert_eq!(table.plain.view, None, "without its line it is an outline");
}

#[test]
fn a_table_is_sorted_grouped_and_counted_as_an_answer() {
    let page = "- work\n  tine.view:: table\n  tine.sort:: cost\n  tine.col-aggregates:: cost=sum\n\t- a\n\t  cost:: 10\n\t- b\n\t  cost:: 2\n";
    let all = under(page, "work");
    assert_eq!(rows(&all), ["b", "a"]);
    assert_eq!(said(&arranged(&all).totals), ["cost=sum: 12 (0)"]);
    assert_eq!(rows(&under("- none\n  tine.view:: table\n- after\n", "none")), [] as [&str; 0]);
}

/// Of all that is found, whatever the filter or the sample leaves out: what has a line of it, each once; what stands within a result apart.
#[test]
fn what_has_the_property_of_a_column() {
    let in_column = |block: &str, name: &str| {
        let graph = Small::of(FILES);
        let answer = graph.ask(&mut Lists::default(), &Question::InColumn(asked(block), name.into()));
        let Found::InColumn(all) = answer.rows else { panic!("{:?}", answer.rows) };
        let first = |one: facts::InColumn| {
            let page = graph.graph.pages.get(one.page).unwrap();
            let block = one.block.map_or("the page", |id| page.block(id).unwrap().text().lines().next().unwrap());
            format!("{block}{}", if one.inside { " inside" } else { "" })
        };
        all.into_iter().map(first).collect::<Vec<_>>()
    };
    let grouped = "{{query (task TODO DOING)}}\ntine.view:: table\ntine.group-field:: tags";
    assert_eq!(
        in_column(grouped, "cost"),
        ["TODO [#B] call [[Ada]] #phone", "TODO mend #wood #tools", "DOING [#A] paint", "TODO [#B] dig"]
    );
    let all = in_column("{{query (task TODO)}}", "cost");
    assert_eq!(all.len(), 3);
    assert_eq!(in_column("{{query (task TODO)}}\ntine.filter:: cost == 10", "cost"), all);
    assert_eq!(in_column("{{query (task TODO)}}\ntine.sample:: 1", "cost"), all);
    assert_eq!(in_column(grouped, "see"), ["TODO [#B] dig", "TODO rest"]);
    assert_eq!(in_column(grouped, "none"), [] as [&str; 0]);
    assert_eq!(in_column("{{query (page-property alias)}}", "alias"), ["the page"]);
}

#[test]
fn unknown_vs_empty_across_pages() {
    let by = |name| answer(&format!("{{{{query (task TODO)}}}}\ntine.filter:: isEmpty({name})"));
    assert_eq!(rows(&by("see")), [CALL, MEND]);
    assert_eq!(rows(&by("typo")), [CALL, MEND, DIG, REST]);
}

#[test]
fn last_unshown_non_boolean_restores_all_totals() {
    let graph = Small::of(FILES);
    let query =
        asked("{{query (task TODO)}}\ntine.filter:: if(isEmpty(cost), 1, false)\ntine.col-aggregates:: cost=sum");
    let a = facts::ask(&graph.graph, crate::small::clock(), &mut Lists::default(), &Question::Query(query), 1);
    assert_eq!(a.more, 3);
    assert_eq!(a.arranged.as_ref().unwrap().filter_off, Some(facts::formula::Wrong::NotTrueOrFalse));
    assert_eq!(a.arranged.unwrap().totals[0].value, "13.2");
}

#[test]
fn cycle_spares_lazy_branch() {
    let a = answer(
        "{{query (task TODO)}}\ntine.view:: table\ntine.formula.a:: if(true, 7, formula.a)\ntine.filter:: formula.a == 7",
    );
    assert_eq!(words(arranged(&a).cells[0].last().unwrap()), "7");
}

#[test]
fn formula_sort_group_and_total_share_value() {
    let a = answer(
        "{{query (task TODO)}}\ntine.view:: table\ntine.formula.fee:: cost * 2\ntine.filter:: cost > 0\ntine.sort:: formula.fee\ntine.group-field:: formula:fee\ntine.col-aggregates:: formula.fee=sum\ntine.columns:: formula.fee",
    );
    assert_eq!(rows(&a), [DIG, CALL, MEND]);
    assert_eq!(words(&arranged(&a).cells[0][0]), "0.4");
    assert!(arranged(&a).written[0][0].is_none());
    assert_eq!(arranged(&a).totals[0].value, "26.4");
    assert_eq!(words(&arranged(&a).groups[2].of), "20");
}

#[test]
fn midnight_without_edit() {
    let graph = Small::of(FILES);
    let query = asked("{{query (task TODO)}}\ntine.filter:: today().day == 10");
    let mut one = [facts::Asked::new(Question::Query(query), 2)];
    let mut lists = Lists::default();
    let mut clock = crate::small::clock();
    for count in [4, 0] {
        let answers = crate::small::answers(&graph.graph, clock, &mut lists, &mut one).unwrap();
        assert_eq!(answers[0].arranged.as_ref().unwrap().matches, count);
        clock.now.day = clock.now.day.plus(1);
    }
}

#[test]
fn filter_before_sample_and_more() {
    let a = answer("{{query (task TODO)}}\ntine.filter:: cost > 2\ntine.sample:: 1");
    assert_eq!(arranged(&a).matches, 2);
    assert_eq!(arranged(&a).results, 1);
}

#[test]
fn filter_with_no_rows_and_formula_in_pages_and_children() {
    let bad = answer("{{query (task DONE)}}\ntine.filter:: 1 +");
    assert!(matches!(arranged(&bad).filter_off, Some(facts::formula::Wrong::Unread(_))));
    let graph = Small::of(&[("pages/A.md", "kind:: plot\nprice:: 2\n\n- a\n"), ("pages/B.md", "kind:: plot\n\n- b\n")]);
    let query = asked(
        "{{query (page-property kind plot)}}\ntine.view:: table\ntine.filter:: price > 0\ntine.formula.f:: price * 3",
    );
    let found = graph.ask(&mut Lists::default(), &Question::Query(query)).arranged.unwrap();
    assert_eq!(found.results, 1);
    assert_eq!(words(found.cells[0].last().unwrap()), "6");
    let a = under(
        "- work\n  tine.view:: table\n  tine.formula.loop:: formula.loop\n  tine.filter:: !tags.contains('skip')\n\t- a #skip\n\t- b\n",
        "work",
    );
    assert_eq!(rows(&a), ["b"]);
    assert!(matches!(arranged(&a).cells[0].last().unwrap()[0].wrong, Some(facts::formula::Wrong::Circle(_))));
}

#[test]
fn formula_errors_are_neither_empty_nor_in_the_sum() {
    let a = answer(
        "{{query (task TODO)}}\ntine.view:: table\ntine.formula.f:: cost * 2\ntine.group-field:: formula:f\ntine.col-aggregates:: formula.f=sum; formula.f=empty",
    );
    let table = arranged(&a);
    assert_eq!(table.totals[0].left_out, 1);
    assert_eq!(table.totals[1].value, "0");
    assert!(table.groups.last().unwrap().of[0].wrong.is_some());
}

#[test]
fn filter_knows_declared_columns_and_days_without_the_hour() {
    let a = under(
        "- work\n  tine.view:: table\n  tine.fields:: budget=number\n  tine.filter:: isEmpty(budget) && scheduled == today()\n\t- a\n\t  SCHEDULED: <2026-12-10 Thu 11:15>\n\t- b\n",
        "work",
    );
    assert_eq!(rows(&a), ["a"]);
    assert_eq!(arranged(&a).filter_off, None);
}

/// A formula that the lists name and nobody has written is a column that says so.
#[test]
fn a_computed_column_that_is_not_there() {
    for named in [
        "tine.fields:: formula:no=number",
        "tine.columns:: title; formula:no",
        "tine.sort:: formula:no",
        "tine.group-by:: formula:no",
        "tine.col-aggregates:: formula:no=sum",
    ] {
        let a = under(&format!("- work\n  tine.view:: table\n  {named}\n\t- a\n\t- b\n"), "work");
        assert_eq!(rows(&a), ["a", "b"], "{named}");
        let at = arranged(&a).columns.iter().position(|f| *f == page::Field::Formula("no".into()));
        assert_eq!(at.is_some(), named.contains("fields") || named.contains("columns"), "{named}");
        if let Some(at) = at {
            let why = &arranged(&a).cells[0][at][0].wrong;
            assert!(matches!(why, Some(facts::formula::Wrong::NoFormula(_))), "{named}");
        }
    }
}

/// The columns stay where a filter leaves nothing, and one that a row names and nobody has filled in can be asked for.
#[test]
fn a_filter_takes_rows_and_no_columns() {
    let of = |filter: &str| {
        under(
            &format!(
                "- work\n  tine.view:: table\n  tine.filter:: {filter}\n\t- a\n\t  cost:: 1\n\t- b\n\t  cost:: 2\n\t  due:: soon\n"
            ),
            "work",
        )
    };
    assert_eq!(arranged(&of("cost > 5")).columns, arranged(&of("true")).columns);
    assert_eq!(rows(&of("cost > 1")), ["b"]);
    assert_eq!([of("cost > 1"), of("cost")].map(|a| arranged(&a).unfiltered), [Some(2), None]);
}

/// Asked as before, but that these rows stay, with what was found for it before; and the same asked for the first time.
fn staying(graph: &Small, query: &AskedQuery, most: usize, stays: &[(&str, Option<&str>)]) -> (Answer, usize) {
    let at = |(path, text): &(&str, Option<&str>)| {
        let page = graph.page(path).unwrap();
        (page.id, text.map(|text| page.row().iter().find(|b| b.text().starts_with(text)).unwrap().id))
    };
    let now = Question::Query(AskedQuery { stays: stays.iter().map(at).collect(), ..query.clone() });
    let (mut lists, mut last) = (Lists::default(), None);
    let mut asked = facts::Asked::new(Question::Query(query.clone()), most);
    facts::answer(&graph.graph, crate::small::clock(), &mut lists, &mut [&mut asked], |_, _| {});
    assert!(asked.retarget(now.clone()));
    let before = rules::looked().pages;
    facts::answer(&graph.graph, crate::small::clock(), &mut lists, &mut [&mut asked], |_, a| last = Some(a));
    let pages = rules::looked().pages - before;
    let anew = facts::ask(&graph.graph, crate::small::clock(), &mut Lists::default(), &now, most);
    assert_eq!(last.as_ref(), Some(&anew));
    (anew, pages)
}

/// Who writes in a row keeps it, whatever no longer fits it: the query, the filter, the sample, or the number of rows.
#[test]
fn a_row_one_writes_in_stays() {
    let graph = Small::of(FILES);
    let said = |answer: Answer| rows(&(Small { graph: graph.graph.clone(), stamps: rules::Stamps::of(2) }, answer));
    let stays = |block: &str, most, these: &[(&str, Option<&str>)]| said(staying(&graph, &asked(block), most, these).0);
    let doing = ("pages/Shed.md", Some("DOING"));
    let query = "{{query (task TODO)}}\ntine.view:: table";
    assert_eq!(
        stays(query, 99, &[doing]),
        [&stays(query, 99, &[])[..2], &["DOING [#A] paint".into()], &stays(query, 99, &[])[2..]].concat()
    );
    assert_eq!(staying(&graph, &asked(query), 99, &[doing]).1, 1, "only its page is looked at");
    assert_eq!(stays(&format!("{query}\ntine.filter:: false"), 99, &[doing]), ["DOING [#A] paint"]);
    let sorted = format!("{query}\ntine.sort:: priority desc");
    let all = stays(&sorted, 99, &[]);
    let rest = ("pages/Soil.md", Some("TODO rest"));
    assert!(!stays(&sorted, 1, &[]).contains(&"TODO rest".to_owned()) && all.len() > 2);
    assert_eq!(stays(&sorted, 1, &[rest]).last().unwrap(), "TODO rest");
    assert_eq!(stays(&format!("{query}\ntine.group-field:: priority"), 1, &[rest]).last().unwrap(), "TODO rest");
    for n in 0..8 {
        let sample = AskedQuery { draw: n, ..asked(&format!("{query}\ntine.sample:: 1")) };
        assert!(said(staying(&graph, &sample, 99, &[rest]).0).contains(&"TODO rest".to_owned()));
    }
    // one under a result is a row of its own if one writes in it
    assert_eq!(
        stays(query, 99, &[("pages/Shed.md", Some("TODO nail"))]).iter().filter(|r| r.contains("nail")).count(),
        1
    );
    let pages = "{{query (page-property alias)}}\ntine.view:: table";
    assert_eq!(stays(pages, 99, &[("pages/Soil.md", None)]), ["Shed", "Soil"]);
}

/// Who makes a row and writes its words first is not left without it before he comes to what the filter asks for.
#[test]
fn a_row_that_was_made_here_stays() {
    let page = "- work\n  tine.view:: table\n  tine.filter:: cost > 5\n\t- a\n\t  cost:: 9\n\t- new\n\t- other\n";
    let graph = Small::of(&[("pages/Work.md", page)]);
    let on = graph.graph.pages.iter().find(|p| p.row().len() > 3).unwrap();
    let at = |words: &str| on.row().iter().find(|b| b.text().starts_with(words)).unwrap();
    let written = page::table_of_children(at("work"), Kind::Markdown).unwrap();
    let query = AskedQuery {
        text: written.text,
        language: written.language,
        looks: written.looks,
        here: None,
        within: Some((on.id, at("work").id)),
        draw: 0,
        half: None,
        seen: vec![],
        stays: vec![(on.id, Some(at("new").id))],
    };
    let answer = graph.ask(&mut Lists::default(), &Question::Query(query));
    assert_eq!(rows(&(graph, answer)), ["a", "new"]);
}

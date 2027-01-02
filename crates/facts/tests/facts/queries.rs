//! Queries in the three languages (chapter 08): what they find, and in which order.
use crate::small::{Small, answers, clock};
use ::queries::WhyLeftOut;
use conformance::abilities::{Subject, queries};
use facts::{Answer, Asked, AskedQuery, Clock, Found, Lists, Question};
use page::{Kind, Language, Settings};
use rules::{Block, BlockId, Stamp};
use std::collections::BTreeSet;
use std::path::Path;

fn query(text: &str) -> Question {
    Question::Query(AskedQuery {
        text: text.into(),
        language: Language::Logseq,
        here: None,
        within: None,
        draw: 1,
        half: None,
        seen: vec![],
        stays: vec![],
        looks: Default::default(),
    })
}

/// The first lines of the blocks that are found, those within another one behind it in brackets; or the names of the pages.
fn found(graph: &Small, question: &Question) -> Vec<String> {
    said(graph, &graph.ask(&mut Lists::default(), question))
}

fn said(graph: &Small, answer: &Answer) -> Vec<String> {
    match &answer.rows {
        Found::Names(names) => names.iter().map(|n| n.name.clone()).collect(),
        Found::Blocks(_) => results(graph, answer)
            .into_iter()
            .map(|r| if r.inside.is_empty() { r.block } else { format!("{} ({})", r.block, r.inside.join(", ")) })
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn results(graph: &Small, answer: &Answer) -> Vec<queries::Result> {
    let Found::Blocks(sections) = &answer.rows else { return vec![] };
    let mut all = Vec::new();
    for section in sections {
        let page = graph.graph.pages.get(section.page).unwrap();
        let first = |id| page.block(id).unwrap().text().lines().next().unwrap_or_default().to_owned();
        all.extend(section.blocks.iter().map(|hit| queries::Result {
            page: section.name.clone(),
            block: first(hit.block),
            inside: hit.inside.iter().map(|id| first(*id)).collect(),
        }));
    }
    all
}

fn finds(files: &[(&str, &str)], cases: &[(&str, &[&str])]) {
    let graph = Small::of(files);
    for (text, wanted) in cases {
        assert_eq!(found(&graph, &query(text)), *wanted, "{text}");
    }
}

pub(crate) struct Mine;
impl Subject for Mine {
    fn query(&mut self, graph: &Path, today: &str, here: Option<&str>, query: &str) -> Option<queries::Answer> {
        let block = Block::new(BlockId(Stamp::new(9, 9)), 1, query.to_owned(), Stamp::new(9, 9));
        let written = page::queries(&block, Kind::Markdown).into_iter().next()?;
        assert_eq!(today, "2026-12-10");
        let mut files = Vec::new();
        for folder in ["pages", "journals"] {
            for file in std::fs::read_dir(graph.join(folder)).unwrap() {
                let path = file.unwrap().path();
                let name = path.file_name().unwrap().to_str().unwrap();
                files.push((format!("{folder}/{name}"), std::fs::read_to_string(&path).unwrap()));
            }
        }
        let settings = Settings::read(&std::fs::read_to_string(graph.join("logseq/config.edn")).unwrap()).unwrap();
        let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
        let small = Small::with(settings, &files);
        let question = Question::Query(AskedQuery {
            text: written.text,
            language: written.language,
            here: here.map(Into::into),
            within: None,
            draw: 7,
            half: None,
            seen: vec![],
            stays: vec![],
            looks: Default::default(),
        });
        let answer = small.ask(&mut Lists::default(), &question);
        // the examples don't name what asks nothing
        let not_run = answer.left_out.iter().filter(|part| part.why != WhyLeftOut::AsksNothing);
        Some(queries::Answer {
            blocks: results(&small, &answer),
            pages: if let Found::Names(names) = &answer.rows {
                names.iter().map(|n| n.name.clone()).collect()
            } else {
                vec![]
            },
            refused: if let Found::NotRun(refused) = &answer.rows { Some(refused.part.clone()) } else { None },
            ignored: not_run.map(|part| part.part.clone()).collect(),
        })
    }
}

#[test]
fn the_examples() {
    let mut report = conformance::report::Report { verbose: true, ..Default::default() };
    queries::run(&mut Mine, &mut report);
    for (language, wanted) in [("queries/simple/", 40), ("queries/advanced/", 10), ("queries/tine/", 12)] {
        let passed = report.passed.iter().filter(|name| name.starts_with(language)).count();
        let all = queries::examples::all().iter().filter(|(name, _)| name.starts_with(language)).count();
        assert_eq!((passed, all), (wanted, wanted), "{language}");
    }
}

#[test]
fn a_page_by_any_of_its_names() {
    let files = [
        ("pages/Garden.md", "alias:: Yard\n\n- on it"),
        (
            "pages/a.md",
            "- [[yard]]\n\t- under it\n- #Garden/Beds\n- [[Dec 9th, 2026]]\n- [[2026-12-09]]\n- [[Gardener]]",
        ),
    ];
    let garden: &[&str] = &["alias:: Yard", "on it", "[[yard]] (under it)", "#Garden/Beds"];
    finds(
        &files,
        &[
            ("[[Garden]]", &["[[yard]] (under it)", "#Garden/Beds", "alias:: Yard", "on it"]),
            ("(and [[YARD]] (not (page yard)))", &["[[yard]] (under it)", "#Garden/Beds"]),
            ("<% yesterday %>", &["[[Dec 9th, 2026]]", "[[2026-12-09]]"]),
            ("[[2026-12-09]]", &["[[Dec 9th, 2026]]", "[[2026-12-09]]"]),
            ("(and (page yard) (page GARDEN))", &garden[..2]),
        ],
    );
}

#[test]
fn as_in_logseq_a_state_and_a_priority_are_names_too() {
    let files = [("pages/a.md", "- TODO one\n\t- under it\n- [#A] two\n- three")];
    finds(
        &files,
        &[("[[TODO]]", &["TODO one (under it)"]), ("(and [[a]] [[A]])", &["TODO one (under it)", "[#A] two", "three"])],
    );
    finds(&[("pages/b.md", "- [#A] two\n- three")], &[("[[A]]", &["[#A] two"])]);
}

#[test]
fn the_head_is_a_block_and_nothing_stands_under_it() {
    let files = [("pages/a.md", "about:: [[Soil]]\n\n- one\n- two [[Soil]]"), ("pages/b.md", "- of b")];
    let cases: [(&str, &[&str]); 3] = [
        ("[[Soil]]", &["about:: [[Soil]]", "two [[Soil]]"]),
        ("(property about)", &["about:: [[Soil]]"]),
        ("(not [[Soil]])", &["one", "of b"]),
    ];
    finds(&files, &cases);
}

#[test]
fn values() {
    let files = [
        (
            "pages/a.md",
            "- one\n  cost:: 5\n- two\n  cost:: 5.0\n- three\n  Cost:: \"5\"\n- four\n  cost:: 50\n- five\n  cost:: 7\n  cost:: 5",
        ),
        (
            "pages/b.md",
            "- six\n  who:: [[Ada]], and more\n- seven\n  who:: Ada, and more\n- eight\n  day:: [[Dec 9th, 2026]]\n- nine\n  long_name:: Two  Words",
        ),
        ("pages/Ada Lovelace.md", "alias:: Ada"),
    ];
    finds(
        &files,
        &[
            ("(property cost 5)", &["one", "two", "three", "five"]),
            ("(property who [[Ada Lovelace]])", &["six"]),
            ("(property who ada)", &["six"]),
            ("(property who \"ada, and more\")", &["seven"]),
            ("(property day 2026-12-09)", &["eight"]),
            ("(property :long-name \"two  words\")", &["nine"]),
            ("(property \"long name\")", &["nine"]),
        ],
    );
}

#[test]
fn of_pages() {
    let files = [
        ("pages/Books.md", "- tags:: [[Read it]], shelf\n  status:: open\n- a book [[Shed/Tools/Saw]]"),
        ("pages/Shed.md", "alias:: Hut\ntags:: shelf\n\n- TODO [[Shed/Tools]]"),
        ("journals/2026_12_09.md", "- a day"),
    ];
    finds(
        &files,
        &[
            ("(page-tags [shelf])", &["Books", "Shed"]),
            ("(page-tags \"read it\")", &["Books"]),
            ("(and (page-tags shelf) (not (page-property status OPEN)))", &["Shed"]),
            ("(namespace hut)", &["Shed/Tools"]),
            ("(all-page-tags)", &["Read it", "shelf"]),
            ("(journal)", &["Dec 9th, 2026"]),
            // with a condition about blocks, those of such pages
            ("(and (page-tags shelf) (task TODO))", &["TODO [[Shed/Tools]]"]),
            ("(and (journal) (not (task TODO)))", &["a day"]),
        ],
    );
}

#[test]
fn by_dates_and_times() {
    let hour = 3_600_000;
    let today = (clock().since_1970)(page::Moment { hour: 0, minute: 0, ..clock().now });
    let made = |n: i64| format!("- at {n}\n  created-at:: {}\n", today + n * hour);
    let times = [-25, -24, -1, 0, 9, 10].map(made).concat();
    let files = [
        ("pages/a.md", "- one\n  SCHEDULED: <2026-12-12 Sat 10:00 +1w>\n- two\n  DEADLINE: <2026-12-20 Sun>\n- three"),
        ("journals/2026_12_11.md", "- of the 11th"),
        ("pages/times.md", times.as_str()),
    ];
    finds(
        &files,
        &[
            ("(scheduled)", &["one"]),
            ("(deadline)", &["two"]),
            ("(between any today +7d)", &["of the 11th", "one"]),
            ("(between any +10d +1w)", &["two"]),
            ("(between journal 2026-12-11 2026-12-11)", &["of the 11th"]),
            ("(between created-at yesterday today)", &["at -24", "at -1"]),
            ("(between created_at today now)", &["at 0", "at 9"]),
            ("(between created-at -1h +10h)", &["at -1", "at 0", "at 9"]),
        ],
    );
}

#[test]
fn a_match_directly_under_a_match_is_no_result_of_its_own() {
    let files = [("pages/a.md", "- TODO 1\n\t- TODO 2\n\t\t- TODO 3\n\t- no\n\t\t- TODO 4\n\t- TODO 5\n- TODO 6")];
    finds(&files, &[("(task TODO)", &["TODO 1 (TODO 2, TODO 3, TODO 5)", "TODO 4", "TODO 6"])]);
}

#[test]
fn sorted() {
    let files = [
        ("pages/a.md", "- TODO b\n  cost:: 10\n- TODO [#B] c\n  cost:: 9\n- TODO [#A] d\n- TODO [#C] e\n  cost:: much"),
        ("pages/b.md", "- TODO f\n  cost:: 9\n  SCHEDULED: <2026-12-10 Thu>"),
        ("journals/2026_12_11.md", "- TODO g\n  SCHEDULED: <2026-12-10 Thu 09:00>"),
    ];
    let g: &str = "TODO g";
    finds(
        &files,
        &[
            (
                "(and (task TODO) (sort-by priority))",
                &["TODO [#A] d", "TODO [#B] c", "TODO [#C] e", g, "TODO b", "TODO f"],
            ),
            (
                "(and (task TODO) (sort-by priority asc))",
                &["TODO [#C] e", "TODO [#B] c", "TODO [#A] d", g, "TODO b", "TODO f"],
            ),
            (
                "(and (task TODO) (sort-by cost asc))",
                &["TODO [#B] c", "TODO f", "TODO b", "TODO [#C] e", g, "TODO [#A] d"],
            ),
            ("(and (scheduled) (sort-by scheduled desc))", &[g, "TODO f"]),
            // the last one decides, the one before it where that is equal
            ("(and (property cost 9) (sort-by priority) (sort-by page))", &["TODO f", "TODO [#B] c"]),
            ("(and (property cost 9) (sort-by page) (sort-by cost))", &["TODO f", "TODO [#B] c"]),
        ],
    );
    // a page comes again when others stand between
    let answer = Small::of(&files).ask(&mut Lists::default(), &query("(and (task TODO) (sort-by cost asc))"));
    let Found::Blocks(sections) = answer.rows else { panic!() };
    assert_eq!(sections.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["a", "b", "a", "Dec 11th, 2026", "a"]);
}

#[test]
fn a_sample_stays_until_another_is_asked_for() {
    let text: String = (0..40).map(|n| format!("- TODO {n:02}\n")).collect();
    let mut graph = Small::of(&[("pages/a.md", &text)]);
    let draws = |graph: &Small, draw| {
        let text = "(and (task TODO) (sample 5))".into();
        found(
            graph,
            &Question::Query(AskedQuery {
                text,
                language: Language::Logseq,
                here: None,
                within: None,
                draw,
                half: None,
                seen: vec![],
                stays: vec![],
                looks: Default::default(),
            }),
        )
    };
    let first = draws(&graph, 1);
    assert_eq!((first.len(), draws(&graph, 1)), (5, first.clone()));
    assert!((2..9).any(|draw| draws(&graph, draw) != first));
    // one that is not among them goes: they stay
    let goes = graph.page("pages/a.md").unwrap().blocks().find(|b| !first.contains(&b.text().to_owned())).unwrap().id;
    let page = graph.page("pages/a.md").unwrap().clone();
    let row = page.row().iter().filter(|b| b.id != goes).cloned().collect();
    graph.put(page.with_row(row));
    assert_eq!(draws(&graph, 1), first);
}

/// Whatever comes, and however the answer is to look now: only for one that is gone comes another (08).
#[test]
fn the_same_sample_stays_while_one_looks() {
    let text: String = (0..10).map(|n| format!("- TODO {n:02}\n")).collect();
    let mut graph = Small::of(&[("pages/a.md", &text)]);
    let mut lists = Lists::default();
    let mut draws = |graph: &Small, text: &str| {
        let Question::Query(asked) = query(&format!("(and (task TODO) (sample 5) {text})")) else { unreachable!() };
        let answer = graph.ask(&mut lists, &Question::Query(AskedQuery { draw: 3, ..asked }));
        let Found::Blocks(sections) = answer.rows else { panic!() };
        sections.iter().flat_map(|s| &s.blocks).map(|hit| hit.block).collect::<BTreeSet<_>>()
    };
    let first = draws(&graph, "");
    assert_eq!(first.len(), 5);
    for n in 0..5 {
        graph.write(&format!("pages/new{n}.md"), &"- TODO new\n".repeat(20));
        assert_eq!(draws(&graph, ""), first);
    }
    assert_eq!(draws(&graph, "(sort-by page)"), first);
    let page = graph.page("pages/a.md").unwrap().clone();
    let gone = *first.first().unwrap();
    let row = page.row().iter().filter(|b| b.id != gone).cloned().collect();
    graph.put(page.with_row(row));
    let then = draws(&graph, "");
    assert_eq!((then.len(), then.intersection(&first).count()), (5, 4));
}

#[test]
fn alternatives_are_offered_for_the_clause_that_did_not_run() {
    let graph = Small::of(&[]);
    for (text, count) in [
        ("(task)", 2),
        ("{:title \"(task)\" :query (task)}", 2),
        ("(priority)", 1),
        ("(and (task TODO) (between scheduled today tomorrow))", 1),
        ("{:query (task TODO) :result-transform (fn [r] (take 1 r))}", 1),
    ] {
        let answer = graph.ask(&mut Lists::default(), &query(text));
        assert_eq!(answer.alternatives.len(), count, "{text}");
        for (_, asks) in answer.alternatives {
            let (text, language) = asks.query();
            if text.starts_with("{:title") {
                assert!(text.starts_with("{:title \"(task)\" :query (task TODO"));
            }
            let mut next = query(&text);
            let Question::Query(q) = &mut next else { unreachable!() };
            q.language = language;
            let answer = graph.ask(&mut Lists::default(), &next);
            assert!(answer.left_out.is_empty() && matches!(answer.rows, Found::Blocks(_)), "{text}");
        }
    }
}

#[test]
fn values_of_another_kind_are_counted_even_without_hits() {
    let mut graph = Small::of(&[("pages/a.md", "- item\n  cost:: about 200\n- b\n  cost:: 5")]);
    let mut question = query("@block and prop('cost') > 100");
    let Question::Query(q) = &mut question else { unreachable!() };
    q.language = Language::Tine;
    let mut asked = [Asked::new(question, 10)];
    let mut lists = Lists::default();
    let mut count = |graph: &Small| answers(&graph.graph, clock(), &mut lists, &mut asked).unwrap()[0].mismatched;
    assert_eq!(count(&graph), 1);
    graph.types("pages/a.md", "item\ncost:: 50");
    assert_eq!(count(&graph), 0);
    graph.types("pages/a.md", "item\ncost:: unknown");
    assert_eq!(count(&graph), 1);
}

#[test]
fn siblings_and_children_by_input() {
    let graph = Small::of(&[
        ("pages/a.md", "- top\n\t- query\n\t\t- child\n\t- sibling\n- other"),
        ("pages/b.md", "- elsewhere"),
    ]);
    for (index, input, wanted) in [(1, "parent", "sibling"), (1, "current", "child"), (0, "parent", "other")] {
        let mut question = query(&format!(
            "{{:query [:find (pull ?b [*]) :in $ ?p ?me :where [?b :block/parent ?p] [(!= ?b ?me)]] :inputs [:{input}-block :current-block]}}"
        ));
        let Question::Query(q) = &mut question else { unreachable!() };
        let page = graph.page("pages/a.md").unwrap();
        q.within = page.blocks().nth(index).map(|b| (page.id, b.id));
        assert_eq!(found(&graph, &question), [wanted]);
    }
}

#[test]
fn configured_priority_and_date_defaults() {
    let settings = Settings::read(
        r#"{:query/result-transforms {:sort-by-priority (fn [r] (sort-by (fn [h] (get h :block/priority "Z")) r))}}"#,
    )
    .unwrap();
    let graph = Small::with(settings, &[("pages/a.md", "- TODO [#B] second\n- TODO none\n- TODO [#A] first")]);
    assert_eq!(
        found(&graph, &query("{:query (task TODO) :result-transform :sort-by-priority}")),
        ["TODO [#A] first", "TODO [#B] second", "TODO none"]
    );
    finds(
        &[("pages/a.md", "- TODO due\n  DEADLINE: <2026-01-01 Thu>\n- TODO none")],
        &[(
            "{:query (task TODO) :result-transform (fn [r] (sort-by (fn [h] (get h :block/deadline 0)) r))}",
            &["TODO none", "TODO due"],
        )],
    );
}

#[test]
fn never_the_block_it_stands_in() {
    let graph = Small::of(&[("pages/a.md", "- {{query \"clay\"}}\n\t- clay under it\n- clay")]);
    let page = graph.page("pages/a.md").unwrap();
    let within = page.blocks().next().map(|b| (page.id, b.id));
    let question = Question::Query(AskedQuery {
        text: "\"clay\"".into(),
        language: Language::Logseq,
        here: None,
        within,
        draw: 0,
        half: None,
        seen: vec![],
        stays: vec![],
        looks: Default::default(),
    });
    assert_eq!(found(&graph, &question), ["clay under it", "clay"]);
}

#[test]
fn an_expression() {
    let files = [("pages/a.md", "- order 66\n- order x")];
    finds(&files, &[("(content-regex \"order \\\\d+\")", &["order 66"])]);
    let answer = Small::of(&files).ask(&mut Lists::default(), &query("(and (page a) (content-regex \"(\"))"));
    assert!(matches!(answer.rows, Found::NotRun(refused) if refused.part == "("));
}

#[test]
fn asked_again_on_the_next_day_and_after_changes_elsewhere() {
    let mut graph = Small::of(&[
        ("journals/2026_12_10.md", "- of the 10th"),
        ("journals/2026_12_11.md", "- of the 11th"),
        ("pages/a.md", "- [[Yard]]"),
        ("pages/Garden.md", "- on it"),
    ]);
    let mut lists = Lists::default();
    let texts = ["(between today today)", "(all-page-tags)", "(and [[Garden]] (not (page Garden)))"];
    let mut asked = texts.map(|text| Asked::new(query(text), usize::MAX));
    let mut ask = |graph: &Small, clock: Clock| {
        let answers = answers(&graph.graph, clock, &mut lists, &mut asked).unwrap();
        answers.iter().map(|answer| said(graph, answer)).collect::<Vec<_>>()
    };
    let none: [&str; 0] = [];
    assert_eq!(ask(&graph, clock()), [&["of the 10th"][..], &none, &none]);
    let mut tomorrow = clock();
    tomorrow.now.day = tomorrow.now.day.plus(1);
    assert_eq!(ask(&graph, tomorrow), [&["of the 11th"][..], &none, &none]);
    // the page that links is as it was, but its name leads elsewhere now
    graph.write("pages/Garden.md", "alias:: Yard\ntags:: a\n\n- on it");
    assert_eq!(ask(&graph, tomorrow), [&["of the 11th"][..], &["a"], &["[[Yard]]"]]);
}

fn as_written(query: page::QueryText) -> Question {
    let page::QueryText { text, language, looks, .. } = query;
    Question::Query(AskedQuery {
        text,
        language,
        looks,
        here: None,
        within: None,
        draw: 1,
        half: None,
        seen: vec![],
        stays: vec![],
    })
}

/// What shows with today (chapter 06): every open block with a date that is past or near, and no other.
#[test]
fn what_is_due_with_today() {
    // today is the 10th of December
    let today = "- TODO dig\n  SCHEDULED: <2026-12-10 Thu>\n- DONE dug\n  SCHEDULED: <2026-12-10 Thu>\n\
                 - CANCELLED no\n  DEADLINE: <2026-12-10 Thu>\n- bins out\n  DEADLINE: <2026-12-09 Wed 08:00>\n";
    let old = "- TODO report\n  DEADLINE: <2026-12-13 Sun>\n\t- WAITING part\n\t  SCHEDULED: <2026-12-03 Thu>\n\
               - TODO tax\n  DEADLINE: <2026-11-10 Tue>\n- TODO far\n  SCHEDULED: <2026-12-18 Fri>\n\
               - TODO begun\n  SCHEDULED: <2026-11-01 Sun>\n  DEADLINE: <2026-12-17 Thu>\n";
    let form = "- form\n  template:: week\n\t- TODO review\n\t  SCHEDULED: <2026-12-10 Thu>\n";
    let graph = Small::of(&[("journals/2026_12_10.md", today), ("pages/Old.md", old), ("pages/Forms.md", form)]);
    let ask = |settings: &Settings| -> Vec<Vec<String>> {
        let all = page::sections_of_today(settings, "Due", "Overdue").into_iter();
        all.map(|section| found(&graph, &as_written(section.query))).collect()
    };
    let near = ["TODO begun", "WAITING part", "bins out", "TODO dig", "TODO report"];
    assert_eq!(ask(&Settings::default()), [&near[..], &["TODO tax"]], "the earliest first, each by itself");
    let today_only = Settings { days_ahead: 0, ..Settings::default() };
    assert_eq!(ask(&today_only), [vec!["WAITING part", "bins out", "TODO dig"], vec!["TODO begun", "TODO tax"]]);
}

#[test]
fn the_page_that_arranges_today_is_found() {
    let graph = Small::of(&[
        ("pages/B.md", "tine.journal-sections:: true\n\n- x\n"),
        ("pages/A.md", "tine/journal-sections:: true\n"),
        ("pages/C.md", "tine.journal-sections:: false\n"),
        ("pages/D.org", "#+tine.journal-sections: true\n* x\n"),
    ]);
    let question = as_written(page::QueryText::alone(page::ARRANGES_TODAY, Language::Tine));
    assert_eq!(found(&graph, &question), ["A", "B", "D"]);
}

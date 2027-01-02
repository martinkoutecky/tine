//! Logseq's simple language of queries, as it is read (chapter 08). What each condition finds is tried in `facts`.
use conformance::abilities::Subject;
use page::{DateKind, Day, Language, Moment, Settings, State};
use queries::Compared::Is as Same;
use queries::Condition::{All, Any, Is, Not};
use queries::Fact::{Dated, Has, Holds, IsDay, Links, Name, NameAbove, PageSays, Says, Since, State as Task, Tagged};
use queries::{Asked, Condition, Key, NotRun, Query, WhyLeftOut, WhyNotRun};

fn day(year: u16, month: u8, day: u8) -> Day {
    Day::new(year, month, day).unwrap()
}

fn read_on(today: Day, text: &str, here: Option<&str>) -> Result<Query, NotRun> {
    let now = Moment { day: today, hour: 9, minute: 30, second: 12 };
    Query::read(text, Language::Logseq, &Default::default(), None, Asked { now, here, settings: &Settings::default() })
}
fn read(text: &str) -> Result<Query, NotRun> {
    read_on(day(2026, 12, 10), text, None)
}
fn what(text: &str) -> Condition {
    read(text).unwrap().what.unwrap()
}
fn links(name: &str) -> Condition {
    Is(Links(name.into()))
}
fn holds(text: &str) -> Condition {
    Is(Holds(text.into()))
}

pub(crate) struct Mine;
impl Subject for Mine {
    fn relative_day(&mut self, today: &str, text: &str, input: bool) -> Option<String> {
        let today = Day::named(today, "yyyy-MM-dd").unwrap();
        let query = read_on(today, &format!("(between {text} {text})"), None).ok().filter(|_| !input)?;
        let Some(Is(IsDay(_, day))) = query.what else { return None };
        Some(day.as_said("yyyy-MM-dd"))
    }
}

#[test]
fn the_days_of_the_examples() {
    let data = conformance::fixtures::json("dates/relative-days.json");
    for (text, wanted) in data["in_between"].as_object().unwrap() {
        assert_eq!(Mine.relative_day("2026-12-10", text, false).as_deref(), wanted.as_str(), "{text}");
    }
}

#[test]
fn names_words_and_texts() {
    for text in ["[[a b]]", "#[[a b]]", "\"[[a b]]\"", "(page-ref \"a b\")", "(tag [[a b]])", " , [[ a b ]] "] {
        assert_eq!(what(text), links("a b"), "{text}");
    }
    assert_eq!(what("[[about [[a]] and b]]"), links("about [[a]] and b"));
    assert_eq!(what("#a/b"), links("a/b"));
    assert_eq!(what("word"), holds("word"));
    assert_eq!(what(r#""say \"a\" (b [[c]]""#), holds("say \"a\" (b [[c]]"));
    assert_eq!(what("(AND a (Or b #c) (not d))"), {
        All(vec![holds("a"), Any(vec![holds("b"), links("c")]), Not(Box::new(holds("d")))])
    });
    // `not` of several: not all of them at once
    assert_eq!(what("(not a b)"), Not(Box::new(All(vec![holds("a"), holds("b")]))));
    assert_eq!(what("(and (or a))"), holds("a"));
}

#[test]
fn conditions() {
    let cases = [
        ("(task todo Doing)", Task(vec![State::Todo, State::Doing])),
        ("(todo [TODO])", Task(vec![State::Todo])),
        ("(task #{todo})", Task(vec![State::Todo])),
        ("(property :Some_Key \"a b\")", Says("some-key".into(), Same("a b".into()))),
        ("(property key)", Has("key".into())),
        ("(page-property key [[a]])", PageSays("key".into(), Same("a".into()))),
        ("(page-tags [a #b [[c d]]])", Tagged(vec!["a".into(), "b".into(), "c d".into()])),
        ("(namespace [[a]])", NameAbove(Same("a".into()))),
        ("(page a)", Name(Same("a".into()))),
        ("(deadline)", Dated(DateKind::Deadline, Day::MIN, Day::MAX)),
        ("(between [[Jan 31st, 2026]] -1y)", IsDay(day(2025, 12, 10), day(2026, 1, 31))),
    ];
    for (text, wanted) in cases {
        assert_eq!(what(text), Is(wanted), "{text}");
    }
    let at = |day: Day, hour, minute| Moment { day, hour, minute, second: 0 };
    let today = day(2026, 12, 10);
    let since = |from, to| Is(Since("created-at".into(), Some(from), Some(to)));
    assert_eq!(what("(between created_at -2h now)"), since(at(day(2026, 12, 9), 22, 0), at(today, 9, 30)));
    assert_eq!(what("(between created-at +90n today)"), since(at(today, 0, 0), at(today, 1, 30)));
}

#[test]
fn the_end_of_a_short_month() {
    let query = read_on(day(2026, 3, 31), "(between -1m +1m)", None).unwrap();
    assert_eq!(query.what, Some(Is(IsDay(day(2026, 2, 28), day(2026, 4, 30)))));
}

#[test]
fn what_stands_for_a_name() {
    let here = |text: &str, here| read_on(day(2026, 12, 10), text, here).unwrap().what.unwrap();
    assert_eq!(here("<% current page %>", Some("a b")), links("a b"));
    assert_eq!(here("[[<% current page %>]]", Some("a b")), links("a b"));
    assert_eq!(here("(page <% Current Page %>)", Some("a b")), Is(Name(Same("a b".into()))));
    assert_eq!(here("(property for \"<% today %>\")", None), Is(Says("for".into(), Same("Dec 10th, 2026".into()))));
    assert_eq!(here("<% current page %>", None), links("Dec 10th, 2026"));
    let home = Settings { home: Some("Start".into()), ..Settings::default() };
    let now = Moment { day: day(2026, 12, 10), hour: 0, minute: 0, second: 0 };
    let at_home = Query::read(
        "<% current page %>",
        Language::Logseq,
        &Default::default(),
        None,
        Asked { now, here: None, settings: &home },
    )
    .unwrap();
    assert_eq!(at_home.what, Some(links("Start")));
}

#[test]
fn blocks_or_pages() {
    for text in ["(page-property a)", "(and (page-tags a) (not (namespace b)))", "(all-page-tags)", "(journal)"] {
        assert!(!read(text).unwrap().of_blocks, "{text}");
    }
    for text in ["a", "(and (page-tags a) (task))", "(and (journal) b)", "(between today today)"] {
        assert!(read(text).unwrap().of_blocks, "{text}");
    }
}

#[test]
fn sorted_and_a_sample() {
    let query = read("(and a (sort-by Some_Key asc) (sort-by :priority) (sort-by page desc) (sample 3))").unwrap();
    let order: Vec<_> = query.order.iter().map(|by| (by.what.clone(), by.ascending)).collect();
    assert_eq!(order, [(Key::Page, false), (Key::Priority, false), (Key::Property("some-key".into()), true)]);
    assert_eq!((query.sample, query.what), (Some(3), Some(holds("a"))));
    assert_eq!(read("(and (sample 3) (sort-by page))").unwrap().what, None);
}

#[test]
fn what_is_left_out_is_named() {
    let left_out = |text: &str| -> Vec<(String, WhyLeftOut)> {
        read(text).unwrap().left_out.into_iter().map(|part| (part.part, part.why)).collect()
    };
    use WhyLeftOut::{AsInLogseq, AsksNothing};
    let one = |part: &str, why| vec![(part.to_owned(), why)];
    assert_eq!(left_out("(and a (between deadline today +1d))"), one("(between deadline today +1d)", AsInLogseq));
    assert_eq!(left_out("(task)"), one("(task)", AsksNothing));
    assert_eq!(left_out("(or a (priority []))"), one("(priority [])", AsksNothing));
    assert_eq!(left_out("(and a (group-by))"), one("(group-by)", AsksNothing));
    assert_eq!(left_out("(task TODO) (priority A) b"), one("(priority A) b", AsInLogseq));
    // how it is to look is no condition
    for text in [
        "(task TODO) table",
        "a {:title \"b {c}\" :collapsed? true}",
        "a table {:title \"b\"}",
        "(and a (group-by page))",
        "",
    ] {
        assert_eq!(left_out(text), [], "{text}");
    }
}

#[test]
fn refused_as_a_whole() {
    use WhyNotRun::{DoesNotFit, NotKnown, NotWhole, TooDeep};
    let cases = [
        ("(and a (taks TODO))", "taks", NotKnown),
        ("(task TODO DOIN)", "DOIN", NotKnown),
        ("(priority A D)", "D", NotKnown),
        ("(between today soon)", "soon", DoesNotFit),
        ("(between 2026-02-30 today)", "2026-02-30", DoesNotFit),
        ("(between changed today today)", "changed", NotKnown),
        ("(between today)", "(between today)", DoesNotFit),
        ("(property)", "(property)", NotWhole),
        ("(property a b c)", "(property a b c)", DoesNotFit),
        ("(sample few)", "few", DoesNotFit),
        ("(and a (sort-by b up))", "up", NotKnown),
        ("(and a (b)", "(and a (b)", NotWhole),
        ("(and \"a)", "\"a)", NotWhole),
        ("(and [[a)", "[[a)", NotWhole),
        ("(and (task TODO])", "(task TODO])", NotWhole),
        ("(\"and\" a)", "(\"and\" a)", DoesNotFit),
        ("<% next week %>", "<% next week %>", NotKnown),
        ("[:find (pull ?b [*])]", ":where", NotWhole),
        ("a {:title \"b\"", "{:title \"b\"", NotWhole),
    ];
    for (text, part, why) in cases {
        assert_eq!(read(text), Err(NotRun { part: part.into(), why }), "{text}");
    }
    let deep = "(not ".repeat(100_000);
    assert_eq!(read(&deep).unwrap_err().why, TooDeep);
}

#[test]
fn nothing_breaks_it() {
    let pieces = [
        "(", ")", "[", "]", "[[", "]]", "#", "#{", "}", "\"", "\\", "and ", "task ", "é", "水", "<%", "%>", ":", "{",
        " ",
    ];
    let mut dice: u64 = 7;
    for _ in 0..20_000 {
        let mut text = String::new();
        for _ in 0..8 {
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            text.push_str(pieces[(dice >> 33) as usize % pieces.len()]);
        }
        drop(read(&text));
    }
}

#[test]
fn in_a_map() {
    let map = "{:title \"Open\" :query (and (task TODO) [[a]]) :collapsed? true}";
    assert_eq!(what(map), All(vec![Is(Task(vec![State::Todo])), links("a")]));
    let with_view = read("{:query a :view (fn [r] r)}").unwrap();
    assert_eq!((with_view.what, with_view.left_out[0].part.as_str()), (Some(holds("a")), ":view (fn [r] r)"));
    let not_run = |text: &str| read(text).unwrap_err();
    assert_eq!(not_run("{:query [:find ?b]}"), NotRun { part: "?b".into(), why: WhyNotRun::DoesNotFit });
    let sorts = not_run("{:query a :result-transform (fn [r] r)}");
    assert_eq!(sorts, NotRun { part: "(fn [r] r)".into(), why: WhyNotRun::NotBuilt });
    assert_eq!(not_run("{:query a").why, WhyNotRun::NotWhole);
    assert_eq!(read("{:title \"b\"}").unwrap().what, None);
}

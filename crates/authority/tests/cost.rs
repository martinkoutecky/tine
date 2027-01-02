//! What a change costs the core and those who answer (13, T19; 15, F4); the frame is `sim/costs`. Done over the real store in
//! the simulated world, with nothing asked and with every kind of question on the screen.
//! What grows with the page alone, and is not counted here: whoever answers goes through the whole page that changed.
use authority::{Cut, Cycle, Message, Move, News, PageId, Place, Seen, What};
use facts::{
    Answer, Asked, AskedQuery, Building, Clock, Lists, Question, Take, TakeFormat, TakeFrom, TakeIndent, TakeLabels,
    Whole, answer,
};
use page::{Day, Filters, GivenId, Language, Moment};
use rules::{Looked, looked};
use sim_costs::{Count, Size, Tried, cost_what_they_change};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

/// What may be done, and in how many windows the page is shown.
const CHANGES: [(&str, Done, usize); 4] = [
    ("a letter", letter, 1),
    ("a letter, and its echo in another window", letter, 2),
    ("a letter's Undo", |_| undo(), 1),
    ("a changed task", task, 1),
];

type Done = fn(&Tine) -> What;

fn letter(tine: &Tine) -> What {
    types(tine, "a", "x")
}
fn task(tine: &Tine) -> What {
    let page = page(tine, "a");
    let block = page.blocks().find(|b| b.text().contains("a task")).unwrap();
    What::Cycle(Cycle { page: page.id, blocks: vec![block.id] })
}

/// As they stand under pages and in them, and in the bars beside.
fn questions(page: PageId) -> Vec<Question> {
    let id = GivenId::of("65f0c0de-0000-4000-8000-00000000000e");
    let today = Day::new(2026, 12, 10).unwrap();
    let links = |page: &str| Question::LinksTo { page: page.into(), words: String::new(), filters: None };
    let asked = |text: &str, language| {
        let (text, here) = (text.into(), Some("a".into()));
        AskedQuery {
            text,
            language,
            looks: Default::default(),
            here,
            within: None,
            draw: 1,
            half: None,
            seen: vec![],
            stays: vec![],
        }
    };
    let query = |text: &str, language| Question::Query(asked(text, language));
    let mut all = vec![
        links("a"),
        links("b"),
        links("Garden"),
        links("nobody's"),
        links("more1"),
        Question::LinksTo {
            page: "Garden".into(),
            words: String::new(),
            filters: Some(Filters { with: vec!["b".into()], without: vec![] }),
        },
        Question::BesideLinksTo { page: "Garden".into(), words: String::new(), filters: None, typed: String::new() },
        Question::Mentions { page: "Garden".into(), words: String::new(), filters: None },
        Question::BesideMentions { page: "Garden".into(), words: String::new(), filters: None, typed: String::new() },
        Question::Words { typed: "words of".into(), on: None },
        Question::Words { typed: "task".into(), on: Some(page) },
        Question::ToLink { typed: "task".into(), but: rules::BlockId(rules::Stamp::new(9, 0)) },
        Question::RefersTo { id: id.clone() },
        Question::BlocksOf { ids: vec![id.clone()] },
        Question::TemplateNamed { name: "form".into() },
        Question::Quotes { ids: vec![id] },
        Question::Named { names: vec!["a".into(), "Garden".into()] },
        Question::Endings { names: vec!["a".into(), "Garden".into()] },
        Question::Names { typed: "mo".into() },
        Question::Pages { under: None },
        Question::Days { today, ahead: false },
        Question::Outline(facts::OutlineOf::Named("b".into())),
        Question::Around { page: "Garden".into() },
        Question::Properties { typed: String::new() },
        Question::Values { of: "status".into(), typed: String::new() },
        query("(task TODO)", Language::Logseq),
        query("@page and status = 'open'", Language::Tine),
        query("@block and task = 'TODO' sort by page", Language::Tine),
        query("@page and any(blocks, task = 'TODO')", Language::Tine),
        Question::QueryAsText(asked("(task TODO)", Language::Logseq)),
        Question::Kinds,
        // `Explain` goes through all pages: it is asked only while he looks why nothing is found
        Question::Building(asked("(task TODO)", Language::Logseq), Building::Rows),
        query(page::ARRANGES_TODAY, Language::Tine),
        Question::Take(Box::new(taken_along("b"))),
    ];
    all.extend(page::sections_of_today(&page::Settings::default(), "Due", "Long overdue").into_iter().map(|section| {
        Question::Query(AskedQuery { looks: section.query.looks, ..asked(&section.query.text, section.query.language) })
    }));
    for one in &all {
        // a new kind belongs into the list above
        match one {
            Question::LinksTo { .. } | Question::BesideLinksTo { .. } => {}
            Question::Words { .. } | Question::ToLink { .. } => {}
            Question::Mentions { .. } | Question::BesideMentions { .. } => {}
            Question::RefersTo { .. }
            | Question::BlocksOf { .. }
            | Question::Quotes { .. }
            | Question::TemplateNamed { .. } => {}
            Question::Outline(_) => {}
            Question::Print(_) => {} // not in it: asked once, when he prints, and no change is answered to it
            Question::Named { .. } | Question::Names { .. } | Question::Pages { .. } | Question::Days { .. } => {}
            Question::Properties { .. }
            | Question::Values { .. }
            | Question::Query(_)
            | Question::QueryAsText(_)
            | Question::InColumn(..)
            | Question::Take(_)
            | Question::Endings { .. }
            | Question::Kinds
            | Question::Building(..)
            | Question::Around { .. } => {}
        }
    }
    all
}

fn taken_along(page: &str) -> Take {
    let label = String::new;
    Take {
        from: TakeFrom::Page { name: page.into(), page: None },
        format: TakeFormat::Markdown,
        indent: TakeIndent::Tab,
        blank_lines: false,
        max_depth: None,
        drop_brackets: false,
        drop_emphasis: false,
        drop_tags: false,
        drop_properties: false,
        comments: false,
        labels: TakeLabels {
            comment: label(),
            cut_short: label(),
            missing: label(),
            cycle: label(),
            large_block: label(),
            not_read: label(),
            resolved: label(),
            answer: facts::AnswerLabels {
                not_run: label(),
                too_many: label(),
                sampled: "{n} of {of}, a sample".into(),
                not_counted: "not counted: {n}".into(),
                ..Default::default()
            },
        },
    }
}

#[derive(Clone, Copy, Debug)]
struct Cost {
    looked: Looked,
    news: usize,
    sent: usize,
}

/// By the name of the change, and how often it was done before.
type Costs = BTreeMap<(String, u64), Cost>;

const ROUNDS: usize = 3;

/// Each change some times in one life, with nothing asked and then with everything.
fn costs(size: Size) -> Costs {
    let filler = |n: usize| (0..n / 2).map(|i| format!("- filler {i}\n")).collect::<String>();
    let a = format!(
        "{}- TODO a task of [[Garden]]\n\t- under it [[b]]\n{}- the last\n",
        filler(size.blocks),
        filler(size.blocks)
    );
    let mut files = vec![
        ("pages/a.md".to_owned(), a),
        ("pages/b.md".to_owned(), "status:: open\n\n- there [[Garden]] [[a]]\n".to_owned()),
        ("journals/2026_08_01.md".to_owned(), "- a day\n".to_owned()),
    ];
    files.extend((0..size.pages).map(|i| (format!("pages/more{i}.md"), "- words\n".to_owned())));
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let all = Rc::new(RefCell::new(BTreeMap::new()));
    let found = all.clone();
    lives_with(
        &files,
        |_| {},
        move |tine| {
            let first = tine.authority.snapshot();
            let id = page(tine, "a").id;
            let (mut lists, mut shown): (Lists, Vec<Option<Answer>>) = (Lists::default(), vec![]);
            let mut asked: Vec<Asked> = vec![];
            let mut answers = |tine: &Tine, asked: &mut [Asked]| {
                let mut sent = 0;
                shown.resize(asked.len(), None);
                if !asked.is_empty() {
                    let graph = tine.authority.snapshot();
                    let mut asked = asked.iter_mut().collect::<Vec<_>>();
                    answer(&graph, clock(), &mut lists, &mut asked, |i, answer| {
                        assert_eq!(answer.whole, Whole::Yes);
                        shown[i] = Some(answer);
                        sent += 1;
                    });
                }
                sent
            };
            drop(first);
            for with in ["", ", with 23 lists"] {
                if !with.is_empty() {
                    asked = questions(id).into_iter().map(|q| Asked::new(q, 50)).collect();
                    let graph = tine.authority.snapshot();
                    // the first rows come early, and are none of these answers
                    let mut all = asked.iter_mut().collect::<Vec<_>>();
                    answer(&graph, clock(), &mut Lists::default(), &mut all, |_, _| {});
                    answers(tine, &mut asked);
                }
                for (name, done, windows) in CHANGES {
                    let mut row = Row::of(tine);
                    let others: Vec<Row> = (1..windows).map(|_| Row::of(tine)).collect();
                    for one in others.iter().chain([&row]) {
                        tine.takes(Message::Listen { sender: one.me, pages: vec![id] });
                    }
                    for round in 1..=ROUNDS as u64 {
                        let what = done(tine);
                        let (before, heard) = (looked(), tine.heard.len());
                        let wish = row.wishes(tine, what);
                        row.until_done(tine, wish);
                        let news = tine.heard.len() - heard;
                        let sent = answers(tine, &mut asked);
                        let after = looked();
                        let looked = after.since(before);
                        found.borrow_mut().insert((format!("{name}{with}"), round), Cost { looked, news, sent });
                    }
                    for one in others.iter().chain([&row]) {
                        tine.takes(Message::Gone { sender: one.me });
                    }
                }
            }
        },
    );
    all.take()
}

/// A move from page to page, while a page of so many blocks waits to be saved: whoever types meanwhile waits for the two alone.
fn moves_beside(blocks: usize) -> usize {
    let long: String = (0..blocks).map(|i| format!("- filler {i}\n")).collect();
    let files = [("pages/a.md", &*long), ("pages/b.md", "- one\n- two\n"), ("pages/c.md", "- three\n")];
    let looked = Rc::new(RefCell::new(0));
    let found = looked.clone();
    lives_with(
        &files,
        |_| {},
        move |tine| {
            let mut row = Row::of(tine);
            let wish = row.wishes(tine, types(tine, "a", "x"));
            row.until_done(tine, wish);
            let (from, to) = (page(tine, "b"), page(tine, "c").id);
            let blocks = vec![from.blocks().next().unwrap().id];
            let before = tine.in_queue.blocks;
            let to = Place { page: to, under: None, after: None };
            let wish = row.wishes(tine, What::Move(Move { page: from.id, blocks, to }));
            row.until_done(tine, wish);
            assert_eq!(row.answers(tine, wish), ["done"]);
            assert_eq!(tine.authority.standing().owed.len(), 3, "the letter goes with the move");
            *found.borrow_mut() = tine.in_queue.blocks - before;
        },
    );
    looked.take()
}

#[test]
fn an_act_over_files_writes_no_page_in_the_queue() {
    assert_eq!(moves_beside(40), moves_beside(1000));
}

/// Letters on a page, until they are saved: as it is, and when words went from it and an old text of it is open beside it.
fn letters_without_and_with_a_sign() -> (usize, usize) {
    const A: &str = "/graph/pages/a.md";
    let long: String = (0..1000).map(|i| format!("- filler {i}\n")).collect();
    let looked = Rc::new(RefCell::new((0, 0)));
    let found = looked.clone();
    lives_with(
        &[("pages/a.md", &*long)],
        |_| {},
        move |tine| {
            let mut row = Row::of(tine);
            let mut letters = |tine: &mut Tine, text: &str| {
                let before = tine.in_queue.blocks;
                let wish = row.wishes(tine, types(tine, "a", text));
                row.until_done(tine, wish);
                passes(tine, Duration::from_secs(20));
                tine.in_queue.blocks - before
            };
            let old = tine.env.text(A).unwrap();
            letters(tine, " roofer");
            let without = letters(tine, "x");
            passes(tine, Duration::from_secs(11 * 60));
            tine.env.put(A, &old);
            let has_sign = |t: &Tine| t.heard.iter().any(|(_, n)| matches!(n, News::WordsWent(all) if !all.is_empty()));
            tine.until(has_sign);
            letters(tine, "x"); // the first one after a text came in costs more, sign or none
            let of = Row::of(tine).me;
            let page_a = page(tine, "a").id;
            tine.takes(Message::OldTexts { sender: of, page: page_a });
            let newest = |t: &Tine| {
                t.heard.iter().find_map(|(_, news)| match news {
                    News::OldTexts { texts, .. } => Some(texts[0].from.clone()),
                    _ => None,
                })
            };
            tine.until(|t| newest(t).is_some());
            let from = newest(tine).unwrap();
            let told = |t: &Tine| t.heard.iter().filter(|(_, n)| matches!(n, News::OldText { .. })).count();
            tine.takes(Message::OldText { sender: of, page: page_a, from });
            tine.until(|t| told(t) == 1);
            let with = letters(tine, "x");
            assert_eq!(told(tine), 2, "beside the page as it is now");
            *found.borrow_mut() = (without, with);
        },
    );
    looked.take()
}

#[test]
fn a_sign_and_an_open_old_text_cost_nothing_in_the_queue() {
    let (without, with) = letters_without_and_with_a_sign();
    println!("{without} blocks looked at, {with} with the sign");
    assert_eq!(without, with);
}

/// What a page asks when it is opened: it doesn't go through all names, nor does a new link elsewhere make it do so.
fn opens(size: Size) -> Vec<(&'static str, Looked)> {
    let mut files = vec![
        ("pages/a.md".to_owned(), "- in [[Garden]]\n".to_owned()),
        ("pages/Garden.md".to_owned(), "- there\n".to_owned()),
        ("pages/Garden___Beds.md".to_owned(), "- there [[Garden/Trees]]\n".to_owned()),
        ("journals/2026_08_01.md".to_owned(), "- a day\n".to_owned()),
    ];
    files.extend((0..size.pages).map(|i| (format!("pages/more{i}.md"), format!("- words [[only linked {i}]]\n"))));
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let all = Rc::new(RefCell::new(vec![]));
    let found = all.clone();
    lives_with(
        &files,
        |_| {},
        move |tine| {
            let mut lists = Lists::default();
            let around = |page: &str| Question::Around { page: page.into() };
            let links = Question::LinksTo { page: "Garden".into(), words: String::new(), filters: None };
            let mut costs = |tine: &Tine, asked: &mut Vec<Asked>| {
                let before = looked();
                answer(
                    &tine.authority.snapshot(),
                    clock(),
                    &mut lists,
                    &mut asked.iter_mut().collect::<Vec<_>>(),
                    |_, _| {},
                );
                looked().since(before)
            };
            costs(tine, &mut vec![Asked::new(around("a"), 50)]);
            let mut row = Row::of(tine);
            let mut shown = vec![];
            for (name, question) in [
                ("what is round a page", around("Garden")),
                ("what is round a day", around("Aug 1st, 2026")),
                ("its linked references", links),
            ] {
                shown.push(Asked::new(question, 50));
                found.borrow_mut().push((name, costs(tine, &mut shown)));
            }
            let wish = row.wishes(tine, types(tine, "a", " [[new]]"));
            row.until_done(tine, wish);
            found.borrow_mut().push(("a new link elsewhere", costs(tine, &mut shown)));
        },
    );
    all.take()
}

#[test]
fn a_page_that_is_opened_does_not_go_through_all_names() {
    let [few, many] = [50, 500].map(|pages| opens(Size { blocks: 1, pages }));
    println!("{few:#?}");
    assert_eq!(few, many);
}

/// Opening a page that many pages link to: counting its references (folded, `most = 0`) and taking its first screenful
/// (`most = 20`) do not grow with the number of backlinks in the graph.
fn opens_much_used(backlinks: usize) -> Vec<(&'static str, Looked, usize, usize)> {
    let mut files =
        vec![("pages/a.md".to_owned(), "- a\n".to_owned()), ("pages/Popular.md".to_owned(), "- popular\n".to_owned())];
    files.extend((0..backlinks).map(|i| (format!("pages/p{i:04}.md"), format!("- see [[Popular]] in {i}\n"))));
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let all = Rc::new(RefCell::new(vec![]));
    let found = all.clone();
    lives_with(
        &files,
        |_| {},
        move |tine| {
            let mut lists = Lists::default();
            let graph = tine.authority.snapshot();
            // Warm lists as after startup.
            answer(&graph, clock(), &mut lists, &mut [], |_, _| {});
            for (name, most) in [("folded references (count only)", 0), ("first screenful of references", 20)] {
                let mut q =
                    Asked::new(Question::LinksTo { page: "Popular".into(), words: String::new(), filters: None }, most);
                let before = looked();
                let mut got = (0usize, 0usize);
                answer(&graph, clock(), &mut lists, &mut [&mut q], |_, a| {
                    if a.whole == Whole::Yes {
                        let shown = match &a.rows {
                            facts::Found::Blocks(s) => s.iter().map(|sec| sec.blocks.len()).sum(),
                            _ => 0,
                        };
                        got = (shown, a.more);
                    }
                });
                found.borrow_mut().push((name, looked().since(before), got.0, got.1));
            }
        },
    );
    all.take()
}

#[test]
fn opening_a_much_used_page_does_not_grow_with_the_graph() {
    let [few, many] = [60, 400].map(opens_much_used);
    println!("few={few:#?}\nmany={many:#?}");
    for ((name, fl, fshown, fmore), (_, ml, mshown, mmore)) in few.iter().zip(&many) {
        assert_eq!(fl, ml, "{name}: work grew with graph size");
        assert_eq!(fshown, mshown, "{name}: shown rows differ");
        assert_eq!(fshown + fmore, 60, "{name}: few total");
        assert_eq!(mshown + mmore, 400, "{name}: many total");
    }
}

/// The clipboard has it; nobody's list changes.
#[test]
fn a_cut_tells_nobody_of_the_kept_texts() {
    lives(|tine| {
        let mut row = Row::of(tine);
        tine.takes(Message::KeptTexts { sender: row.me });
        let first = page(tine, "a").blocks().next().unwrap().clone();
        let blocks = vec![Seen { block: first.id, print: page::print_of(&first, page::Kind::Markdown) }];
        let wish = row.wishes(tine, What::Cut(Cut { page: page(tine, "a").id, blocks, unseen: false }));
        row.until_done(tine, wish);
        tine.until(|t| t.env.text("/graph/pages/a.md").is_some_and(|text| text == "- two\n"));
        let told = tine.heard.iter().filter(|(_, news)| matches!(news, News::Kept(_))).count();
        assert_eq!(told, 1, "when he asked for them");
    });
}

/// Noon would do as well: nothing here rests on it.
fn clock() -> Clock {
    let now = Moment { day: Day::new(2026, 12, 10).unwrap(), hour: 9, minute: 30, second: 0 };
    Clock { now, since_1970: |_| 0 }
}

#[test]
fn a_change_costs_what_it_changes() {
    let known: RefCell<BTreeMap<(usize, usize), Costs>> = RefCell::default();
    let names: Vec<String> =
        ["", ", with 23 lists"].iter().flat_map(|with| CHANGES.map(|(name, ..)| format!("{name}{with}"))).collect();
    cost_what_they_change(names.iter().map(String::as_str), |name, round, size| {
        let mut known = known.borrow_mut();
        let all = known.entry((size.blocks, size.pages)).or_insert_with(|| costs(size));
        let Cost { looked, news, sent } = *all.get(&(name.to_owned(), round))?;
        println!("{name}, {} blocks, {} pages: {looked:?}, {news} told, {sent} answers sent", size.blocks, size.pages);
        // the page that changed is gone through for each of the lists (links, properties, heads), for the query for pages by
        // their blocks, and once for all questions;
        // only what is shown of it is said again
        assert!(looked.pages <= 5 && looked.answers <= 8 && sent <= looked.answers, "{name}: {looked:?}, {sent} sent");
        let counts = vec![
            Count { of: "pages looked at", is: looked.pages, slack: 0 },
            Count { of: "times through a page", is: looked.searches, slack: 0 },
            Count { of: "answers worked out", is: looked.answers, slack: 0 },
            Count { of: "answers sent", is: sent, slack: 0 },
            Count { of: "news sent", is: news, slack: 0 },
        ];
        Some(Tried { counts, reasons: &[] })
    });
}

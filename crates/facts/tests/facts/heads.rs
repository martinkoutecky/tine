//! One page whose head says the same in each of the forms of `fixtures/heads` (chapter 13): every question gets the same answer,
//! whichever form it is. A new kind of question does not compile here until it says what it asks of such a page.
use crate::small::Small;
use facts::{Asked, AskedQuery, Found, Lists, OutlineOf, PrintPage, Question, Take, TakeFormat, TakeFrom, TakeIndent};
use page::{Day, Language, Settings};
use std::path::Path;

const FORMS: [&str; 4] = ["block-lines.md", "front-matter.md", "org-lines.org", "org-drawer.org"];

/// The page `T` in this form, with these lines in place of others, beside one that names it.
fn graph(form: &str, instead: &[(&str, &str)]) -> Small {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/heads");
    let mut text = std::fs::read_to_string(folder.join(form)).unwrap();
    for (old, new) in instead {
        assert!(text.contains(old), "{form}: {old}");
        text = text.replace(old, new);
    }
    let path = format!("pages/F.{}", form.rsplit('.').next().unwrap());
    Small::with(Settings::default(), &[(&path, &text), ("pages/Other.md", "- of [[T]]")])
}

fn query(text: &str) -> AskedQuery {
    AskedQuery {
        text: text.into(),
        language: Language::Logseq,
        here: None,
        within: None,
        draw: 0,
        half: None,
        seen: vec![],
        stays: vec![],
        looks: Default::default(),
    }
}

fn take(from: TakeFrom, drops: bool) -> Question {
    let labels = crate::take::labels();
    Question::Take(Box::new(Take {
        from,
        format: TakeFormat::Markdown,
        indent: TakeIndent::Tab,
        blank_lines: false,
        max_depth: None,
        drop_brackets: false,
        drop_emphasis: false,
        drop_tags: false,
        drop_properties: drops,
        comments: false,
        labels,
    }))
}

fn whole_page() -> TakeFrom {
    TakeFrom::Page { name: "T".into(), page: None }
}

fn print() -> Question {
    let labels = crate::print::labels();
    Question::Print(Box::new(PrintPage {
        name: "T".into(),
        page: None,
        expand_folded: false,
        comments: false,
        short_names: false,
        shows_arrows: false,
        document_mode: false,
        labels,
    }))
}

fn words(typed: &str) -> Question {
    Question::Words { typed: typed.into(), on: None }
}

fn links_to(page: &str) -> Question {
    Question::LinksTo { page: page.into(), words: String::new(), filters: None }
}

/// Of each kind what touches the head of a page.
fn questions() -> Vec<Question> {
    let all = vec![
        Question::Names { typed: String::new() },
        Question::Named { names: vec!["T".into(), "F".into(), "G".into()] },
        Question::Endings { names: vec!["T".into(), "G".into()] },
        Question::BlocksOf { ids: vec![] },
        Question::TemplateNamed { name: "form".into() },
        Question::Quotes { ids: vec![] },
        Question::Outline(OutlineOf::Named("T".into())),
        Question::Pages { under: None },
        Question::Around { page: "G".into() },
        Question::Around { page: "T".into() },
        Question::Days { today: Day::new(2026, 12, 10).unwrap(), ahead: false },
        words("needle"),
        words("Intro"),
        words("Body"),
        links_to("G"),
        links_to("cost"),
        links_to("T"),
        Question::BesideLinksTo { page: "G".into(), words: String::new(), filters: None, typed: String::new() },
        Question::Mentions { page: "G".into(), words: String::new(), filters: None },
        Question::BesideMentions { page: "T".into(), words: String::new(), filters: None, typed: String::new() },
        Question::RefersTo { id: page::GivenId::of("65f0c0de-0000-4000-8000-00000000000e") },
        Question::Properties { typed: String::new() },
        Question::Values { of: "cost".into(), typed: String::new() },
        Question::Values { of: "tags".into(), typed: String::new() },
        Question::Query(query("(property title T)")),
        Question::Query(query("(page-property title T)")),
        Question::Query(query("(page-tags [[G]])")),
        Question::Query(query("[[G]]")),
        Question::Query(query("(and \"Intro\" (aggregate sum cost)) table")),
        Question::QueryAsText(query("\"Intro\"")),
        Question::InColumn(query("(page-property title T)"), "cost".into()),
        take(whole_page(), false),
        take(whole_page(), true),
        take(TakeFrom::Query(Box::new(query("\"Intro\""))), false),
        take(TakeFrom::Query(Box::new(query("\"Intro\""))), true),
        take(TakeFrom::LinksTo { page: "G".into(), words: String::new(), filters: None }, true),
        print(),
    ];
    for question in &all {
        // what says nothing of a page's words: the editor of queries
        match question {
            Question::Kinds | Question::Building(..) => unreachable!(),
            Question::Names { .. }
            | Question::Named { .. }
            | Question::Endings { .. }
            | Question::BlocksOf { .. }
            | Question::TemplateNamed { .. }
            | Question::Quotes { .. }
            | Question::Outline(_)
            | Question::Pages { .. }
            | Question::Around { .. }
            | Question::Days { .. }
            | Question::Words { .. }
            | Question::ToLink { .. }
            | Question::LinksTo { .. }
            | Question::BesideLinksTo { .. }
            | Question::Mentions { .. }
            | Question::BesideMentions { .. }
            | Question::RefersTo { .. }
            | Question::Properties { .. }
            | Question::Values { .. }
            | Question::Query(_)
            | Question::QueryAsText(_)
            | Question::InColumn(..)
            | Question::Take(_)
            | Question::Print(_) => {}
        }
    }
    all
}

/// In any order: what a head says in a form of its own stands behind the words when it goes along as a block.
fn lines(text: &str) -> String {
    let mut lines: Vec<&str> =
        text.lines().map(|l| l.trim_start_matches(['\t', ' ', '-'])).filter(|l| !l.is_empty()).collect();
    lines.sort_unstable();
    lines.join("\n")
}

/// Of blocks where they stand, as their lines are written otherwise; of all else everything, with the blocks by their place.
fn said(graph: &Small, question: &Question) -> String {
    let answer = graph.ask(&mut Lists::default(), question);
    let place = |page: rules::PageId, block| graph.graph.pages.get(page).unwrap().position(block).unwrap();
    let mut said = match &answer.rows {
        Found::Blocks(sections) => {
            let rows = sections.iter().flat_map(|s| s.blocks.iter().map(|b| (s.name.clone(), place(s.page, b.block))));
            let cells = answer.arranged.as_ref().map(|a| (&a.columns, &a.cells, &a.totals));
            format!("{:?} {cells:?}", rows.collect::<Vec<_>>())
        }
        Found::Text(text) => lines(text),
        Found::Taken(taken) => match &taken.state {
            facts::TakeState::Ready { text, notes, .. } => format!("{} {notes:?}", lines(text)),
            other => panic!("{other:?}"),
        },
        other => format!("{other:?}"),
    };
    for page in graph.graph.pages.iter() {
        for (at, block) in page.row().iter().enumerate() {
            said = said.replace(&format!("{:?}", block.id), &format!("{}#{at}", page.name));
        }
        said = said.replace(&format!("{:?}", page.id), &page.name);
    }
    said
}

#[test]
fn every_question_gets_the_same_answer() {
    let mut wrong = vec![];
    for question in questions() {
        let wanted = said(&graph(FORMS[0], &[]), &question);
        for form in &FORMS[1..] {
            let found = said(&graph(form, &[]), &question);
            if found != wanted {
                wrong.push(format!("{form}: {question:?}\n  {wanted}\n  {found}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn rows(graph: &Small, question: &Question) -> Vec<(String, usize)> {
    let Found::Blocks(sections) = graph.ask(&mut Lists::default(), question).rows else { panic!("{question:?}") };
    let on = |s: &facts::Section| {
        let page = graph.graph.pages.get(s.page).unwrap();
        s.blocks.iter().map(|b| (s.name.clone(), page.position(b.block).unwrap())).collect::<Vec<_>>()
    };
    sections.iter().flat_map(on).collect()
}

fn text(graph: &Small, question: &Question) -> String {
    match graph.ask(&mut Lists::default(), question).rows {
        Found::Text(text) => text,
        Found::Taken(taken) => match taken.state {
            facts::TakeState::Ready { text, .. } => text,
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn and_it_is_the_right_one() {
    for form in FORMS {
        let graph = graph(form, &[]);
        let head = || vec![("T".to_owned(), 0)];
        assert_eq!(rows(&graph, &words("needle")), [], "{form}: nobody sees it");
        assert_eq!(rows(&graph, &words("Intro")), head(), "{form}");
        assert_eq!(rows(&graph, &links_to("G")), head(), "{form}");
        assert_eq!(rows(&graph, &links_to("cost")), head(), "{form}");
        assert_eq!(rows(&graph, &Question::Query(query("(property title T)"))), head(), "{form}");
        let whole = text(&graph, &take(whole_page(), true));
        assert_eq!(whole.trim(), "- Intro\n- Body", "{form}");
        for question in [
            Question::QueryAsText(query("\"Intro\"")),
            take(TakeFrom::Query(Box::new(query("\"Intro\""))), false),
            take(TakeFrom::Query(Box::new(query("\"Intro\""))), true),
        ] {
            assert_eq!(text(&graph, &question).matches("Intro").count(), 1, "{form}: {question:?}");
        }
    }
}

/// A head without a property is text, and goes along as such.
#[test]
fn a_page_that_is_only_words_before_any_block() {
    for path in ["pages/F.md", "pages/F.org"] {
        let graph = Small::of(&[(path, "Intro")]);
        for question in
            [Question::QueryAsText(query("\"Intro\"")), take(TakeFrom::Query(Box::new(query("\"Intro\""))), false)]
        {
            assert_eq!(text(&graph, &question).matches("Intro").count(), 1, "{path}: {question:?}");
        }
    }
}

/// The lists follow a change of one line of the head as if they were made anew.
#[test]
fn a_changed_head_is_followed() {
    for form in FORMS {
        let mut graph = graph(form, &[]);
        let mut lists = Lists::default();
        let mut asked: Vec<Asked> = questions().into_iter().map(|q| Asked::new(q, usize::MAX)).collect();
        crate::small::answers(&graph.graph, crate::small::clock(), &mut lists, &mut asked).unwrap();
        let page = graph.graph.pages.iter().find(|p| p.name == "F").unwrap().clone();
        let text = page.head().text().replace(" G", " H").replace(" 2", " 3");
        graph.sets_head("F", &text);
        let followed = crate::small::answers(&graph.graph, crate::small::clock(), &mut lists, &mut asked).unwrap();
        for (question, now) in questions().iter().zip(followed) {
            let anew = graph.ask(&mut Lists::default(), question);
            assert_eq!(format!("{:?}", now.rows), format!("{:?}", anew.rows), "{form}: {question:?}");
        }
        assert_eq!(rows(&graph, &links_to("H")), [("T".to_owned(), 0)], "{form}");
    }
}

/// What only looks like front matter is text, in whole.
#[test]
fn lines_that_are_no_front_matter() {
    for source in ["---\nx\n---\nIntro", "---\n---\nIntro", "---\ntags: G\nIntro", "---\n- tags: G\n---"] {
        let graph = Small::of(&[("pages/F.md", source)]);
        assert_eq!(rows(&graph, &links_to("G")), [], "{source}");
    }
}

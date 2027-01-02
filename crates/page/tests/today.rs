//! What shows with today, as blocks that ask it (chapter 06).
use page::{Asks, Kind, Language, Settings, asks_alone, sections_of_today};
use rules::{Block, BlockId, Stamp};

fn block(text: &str) -> Block {
    Block::new(BlockId(Stamp::new(0, 1)), 0, text.to_owned(), Stamp::new(0, 2))
}

#[test]
fn each_is_a_query_that_a_block_could_say() {
    let map = "{:title \"NEXT\"\n :query (task TODO)\n :collapsed? true}";
    let settings = Settings { queries_with_today: vec![map.into(), "17".into()], ..Settings::default() };
    let all = sections_of_today(&settings, "Due \"now\"", "Overdue");
    let titles: Vec<_> = all.iter().map(|s| (s.query.title.as_deref(), s.folded, s.key.as_str())).collect();
    let own = [(Some("Due \"now\""), false, "due"), (Some("Overdue"), true, "overdue")];
    let users = [(Some("NEXT"), true, all[2].text.as_str()), (None, false, all[3].text.as_str())];
    assert_eq!(titles, [own, users].concat());
    assert!(!all[1].query.collapsed, "on a page the fold of its block says so, which can be opened for good");
    for section in &all {
        assert_eq!(
            asks_alone(&block(&section.text), Kind::Markdown),
            Some(Asks::Query(Box::new(section.query.clone())))
        );
    }
    assert_eq!((all[2].query.text.as_str(), all[2].query.language), (map, Language::Logseq));
    let none = Settings { dated_with_today: false, ..Settings::default() };
    assert_eq!(sections_of_today(&none, "", ""), []);
}

#[test]
fn what_a_block_asks_that_says_nothing_else() {
    let asks = |text: &str| asks_alone(&block(text), Kind::Markdown);
    assert_eq!(asks("{{upcoming}}"), Some(Asks::Upcoming));
    assert_eq!(asks("{{upcoming}}\ncollapsed:: true"), Some(Asks::Upcoming));
    assert!(matches!(asks("{{query (task TODO)}}\ntine.sort:: page"), Some(Asks::Query(_))));
    for text in ["", "Work", "see {{upcoming}}", "open: {{query (task TODO)}}", "`{{upcoming}}`", "{{upcoming x}}"] {
        assert_eq!(asks(text), None, "{text}");
    }
}

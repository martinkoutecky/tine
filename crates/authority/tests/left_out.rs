//! What Tine leaves out when it reads a graph, it gives to no page as its file (chapter 13).
use authority::{Message, News, What};
use page::ReadOnly;
use std::time::Duration;
use world::life::*;

mod world;

const HIDDEN: &str = "/graph/pages/Private.md";

/// What a window is told that comes to show the page `New`.
fn is_shut(tine: &mut world::Tine, row: &mut Row) -> Vec<Option<ReadOnly>> {
    let (before, page) = (tine.heard.len(), page(tine, "New").id);
    tine.takes(Message::Listen { sender: row.me, pages: vec![] });
    tine.takes(Message::Listen { sender: row.me, pages: vec![page] });
    let pages = tine.heard[before..].iter().filter_map(|(_, n)| if let News::Page(p) = n { Some(p) } else { None });
    pages.map(|p| p.read_only.clone()).collect()
}

#[test]
fn a_page_called_as_a_hidden_file_takes_no_letters() {
    let files = &[
        ("pages/a.md", "- [[Private]]\n"),
        ("logseq/config.edn", "{:hidden [\"/pages/Private\"]}\n"),
        ("pages/Private.md", "- HIDDEN\n"),
    ];
    lives_with(
        files,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            tine.takes(Message::PageOf { sender: row.me, name: "Private".into() });
            let page = page(tine, "Private");
            let types = || {
                let spot = rules::Spot { page: page.id, block: page.head().id, behind: None };
                What::Type(acts::Type { spot, text: "PUBLIC".into(), instead_of: None })
            };
            let wish = row.wishes(tine, types());
            row.until_done(tine, wish);
            assert_eq!(row.answers(tine, wish), [format!("ReadOnly({:?}, {:?})", page.id, ReadOnly::LeftOut)]);
            passes(tine, Duration::from_secs(10));
            assert_eq!(tine.env.text(HIDDEN).as_deref(), Some("- HIDDEN\n"));
            // nothing is hidden any more: the page has its file
            tine.env.put("/graph/logseq/config.edn", "{}\n");
            passes(tine, Duration::from_secs(10));
            assert_eq!(text(tine, "Private"), "- HIDDEN\n");
            // and now the other way round, for a page without one
            tine.env.put("/graph/logseq/config.edn", "{:hidden [\"/pages/New\"]}\n");
            passes(tine, Duration::from_secs(10));
            tine.takes(Message::PageOf { sender: row.me, name: "New".into() });
            assert_eq!(is_shut(tine, &mut row), [Some(ReadOnly::LeftOut)]);
            tine.env.put("/graph/logseq/config.edn", "{}\n");
            passes(tine, Duration::from_secs(10));
            assert_eq!(is_shut(tine, &mut row), [None]);
        },
    );
}

/// A page in which nothing is written yet follows the setting: what is then kept there is in the language of its file.
#[test]
fn a_page_without_a_file_will_be_what_the_settings_say_by_then() {
    lives_with(
        &[("pages/a.md", "- one\n")],
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            tine.takes(Message::PageOf { sender: row.me, name: "New".into() });
            tine.env.put("/graph/logseq/config.edn", "{:preferred-format \"Org\"}\n");
            passes(tine, Duration::from_secs(10));
            let keep = acts::Keep { page: page(tine, "New").id, kept: vec![page::Kept::Page("a".into())] };
            let wish = row.wishes(tine, What::Keep(keep));
            row.until_done(tine, wish);
            passes(tine, Duration::from_secs(10));
            let file = tine.env.text("/graph/pages/New.org");
            assert_eq!(file.as_deref(), Some("#+tine.favorites: true\n\n* [[a]]\n"));
        },
    );
}

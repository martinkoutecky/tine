use super::small::*;
use acts::*;
use rules::Page;
use std::sync::Arc;

/// A page that is only linked to.
pub(crate) fn without_a_file(g: &mut Graph, name: &str) {
    let empty = as_page(OTHER, "pages/x.md", "", &mut g.stamps);
    let page = Page::of(OTHER, name.into(), page::Kind::Markdown, empty.row().to_vec());
    g.directory.read(&page, page::card_of(&page));
    g.pages.put(Arc::new(page));
}
fn create(page: rules::PageId) -> What {
    What::CreatePage(CreatePage { page, was_free: true })
}

#[test]
fn it_gets_a_file_with_nothing_in_it() {
    for (name, file) in [("New/Deeper", "pages/New___Deeper.md"), ("Jul 8th, 2026", "journals/2026_07_08.md")] {
        let mut g = Graph::of("- see [[New/Deeper]]\n");
        without_a_file(&mut g, name);
        g.does(create(OTHER));
        assert_eq!(g.pages.get(OTHER).unwrap().file.as_deref(), Some(file));
        assert_eq!((g.text_of(OTHER).as_str(), g.text().as_str()), ("", "- see [[New/Deeper]]\n"));
        assert_eq!(g.refuses(create(OTHER)), Reason::NameIsTaken(OTHER));
    }
}

#[test]
fn the_file_of_another_is_left_alone() {
    let mut g = Graph::of("title:: Ideas\n\n- one\n"); // its file is pages/a.md
    without_a_file(&mut g, "A");
    assert_eq!(g.refuses(create(OTHER)), Reason::NameIsTaken(PAGE));
    assert_eq!(g.refuses(create(PAGE)), Reason::NameIsTaken(PAGE));
}

/// Its template came first, and with it the file.
#[test]
fn today_may_have_been_begun_meanwhile() {
    for (path, was_free, is_done) in [
        ("journals/2026_07_07.md", true, true),
        ("journals/2026_07_07.md", false, false),
        ("journals/2026_07_08.md", true, false),
    ] {
        let mut g = Graph::at(path, "- Morning\n");
        if is_done {
            g.does(What::CreatePage(CreatePage { page: PAGE, was_free }));
        } else {
            let refused = g.refuses(What::CreatePage(CreatePage { page: PAGE, was_free }));
            assert_eq!(refused, Reason::NameIsTaken(PAGE), "{path}");
        }
        assert_eq!(g.text(), "- Morning\n");
    }
}

/// After the next start it would be gone from sight.
#[test]
fn its_file_would_be_left_out() {
    let name = "Plan (conflicted copy 2026-03-02)";
    let mut g = Graph::of("- [[b]]\n");
    without_a_file(&mut g, name);
    assert_eq!(g.refuses(create(OTHER)), Reason::NameLeftOut);
    let rename = |page| {
        let (is_sure, into) = (true, vec![]);
        What::RenamePage(RenamePage { page, name: name.into(), is_sure, into, takes_alias: false, had: None })
    };
    assert_eq!(g.refuses(rename(PAGE)), Reason::NameLeftOut);
    let mut g = Graph::of("- [[b]]\n");
    without_a_file(&mut g, "b");
    assert_eq!(g.refuses(rename(OTHER)), Reason::NameLeftOut);
}

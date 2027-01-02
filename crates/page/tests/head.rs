//! The head of a page, and its form behind a bullet (chapter 13).
use page::{Kind, Look, Property, PropertyName, Read, head_to_be, properties_of_page, read, set_property, write};
use rules::{Block, Change, Edit, Fresh, Page, PageId, Place, Spot, Stamp, Stamps, apply};
use std::sync::Arc;

const PAGE: PageId = PageId(Stamp::new(0, 1));

fn page_of(source: &str, kind: Kind) -> (Page, Read) {
    let found = read(source.as_bytes(), kind, &mut Stamps::of(1));
    assert_eq!(found.read_only, None, "{source:?}");
    let file = if kind == Kind::Org { "pages/a.org" } else { "pages/a.md" };
    (Page::of(PAGE, "a".into(), file, found.row.clone()), found)
}
fn made(page: &Page, change: Change) -> Page {
    let mut pages = rules::Pages::default();
    pages.put(Arc::new(page.clone()));
    Page::clone(apply(&pages, &Edit(vec![change])).get(PAGE).unwrap())
}
fn source_of(page: &Page, look: &Look) -> String {
    let written = write(page, look, &mut Stamps::of(3)).unwrap();
    let again = read(&written.bytes, look.kind(), &mut Stamps::of(4));
    let says = |row: &[Arc<Block>]| row.iter().map(|b| (b.depth, b.text().to_owned())).collect::<Vec<_>>();
    assert_eq!(says(&again.row), says(&written.row));
    String::from_utf8(written.bytes).unwrap()
}
fn names(all: &[Property]) -> Vec<&str> {
    all.iter().map(|p| p.name.as_page()).collect()
}

/// The file, the properties, and the file after one of them has changed.
#[test]
fn a_first_bullet_of_properties_is_the_head() {
    for (kind, source, said, after) in [
        (Kind::Markdown, "- title:: A\n  tags:: x\n- b\n", vec!["title", "tags"], "title:: New\ntags:: x\n\n- b\n"),
        (Kind::Markdown, "- title:: A", vec!["title"], "title:: New"),
        (Kind::Markdown, "-\n  title:: A\n\n- b\n", vec!["title"], "title:: New\n\n- b\n"),
        (Kind::Markdown, "\n\n- title:: A\n- b\n\t- c\n", vec!["title"], "title:: New\n\n- b\n\t- c\n"),
        (
            Kind::Markdown,
            "- title:: A\r\n  x:: 1\r\n- b\r\n",
            vec!["title", "x"],
            "title:: New\r\nx:: 1\r\n\r\n- b\r\n",
        ),
        (Kind::Markdown, "  - title:: A\n  - b\n    - c\n", vec!["title"], "title:: New\n\n  - b\n    - c\n"),
        (
            Kind::Org,
            "* \n:PROPERTIES:\n:title: A\n:END:\n* b\n",
            vec!["title"],
            ":PROPERTIES:\n:title: New\n:END:\n\n* b\n",
        ),
    ] {
        let (page, found) = page_of(source, kind);
        assert_eq!(names(&properties_of_page(&page)), said, "{source:?}");
        assert_eq!(source_of(&page, &found.look), source, "nobody changed it");
        // a block more, wherever it comes, leaves the bullet where it is
        let place = Place { page: PAGE, under: None, after: None };
        let id = rules::BlockId(Stamp::new(9, 1));
        let fresh = Fresh { id, depth: 0, text: "new".into(), first: Stamp::new(9, 1) };
        let more = source_of(&made(&page, Change::Put { place, blocks: vec![fresh] }), &found.look);
        let own = source
            .trim_end()
            .find("\n- b")
            .or(source.find("\r\n- b"))
            .or(source.find("\n  - b"))
            .or(source.find("\n* b"));
        assert!(more.starts_with(&source[..own.unwrap_or(source.len())]) && more.contains("new"), "{more:?}");
        let mut now = page.clone();
        for patch in set_property(page.head(), kind, &PropertyName::TITLE, Some("New")) {
            let head = now.head().clone();
            let spot = Spot { page: PAGE, block: head.id, behind: head.behind(patch.part.start) };
            let letters = rules::Letters { page: PAGE, block: head.id, runs: head.letters(patch.part) };
            now = made(&now, Change::Type { spot, first: Stamp::new(9, 100), text: patch.text });
            now = made(&now, Change::Erase { letters });
        }
        assert_eq!(source_of(&now, &found.look), after, "{source:?}");
    }
}

#[test]
fn what_else_a_first_bullet_may_be_is_a_block() {
    for (kind, source) in [
        (Kind::Markdown, "- title:: A\n\t- under it\n"),
        (Kind::Markdown, "- title:: A\n  and words\n"),
        (Kind::Markdown, "- words\n  title:: A\n"),
        (Kind::Markdown, "x:: 1\n\n- title:: A\n"),
        (Kind::Markdown, "-\n- title:: A\n"),
        (Kind::Markdown, "- title:: A\n  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n"),
        (Kind::Markdown, "-\n  heading:: 1\n"),
        (Kind::Markdown, "-\n  background-color:: red\n"),
        (Kind::Markdown, "- ---\n  title: A\n  ---\n"),
        (Kind::Org, "* \n:PROPERTIES:\n:title: A\n:END:\n** under it\n"),
        (Kind::Org, "* words\n:PROPERTIES:\n:title: A\n:END:\n"),
    ] {
        let (page, found) = page_of(source, kind);
        assert!(!names(&properties_of_page(&page)).contains(&"title"), "{source:?}");
        assert_eq!(head_to_be(&page), None, "{source:?}");
        assert_eq!(source_of(&page, &found.look), source);
    }
}

/// While somebody writes it, it is a block, and the file says already what it will be.
#[test]
fn a_block_that_becomes_the_head_is_written_as_the_head() {
    let (page, found) = page_of("-\n- b\n", Kind::Markdown);
    let first = page.blocks().next().unwrap().id;
    let spot = Spot { page: PAGE, block: first, behind: None };
    let page = made(&page, Change::Type { spot, first: Stamp::new(9, 1), text: "alias:: B".into() });
    assert_eq!(head_to_be(&page), Some((first, 0..9)));
    assert_eq!(source_of(&page, &found.look), "alias:: B\n\n- b\n");
    let at = |at: usize| Spot { behind: page.block(first).unwrap().behind(at), ..spot };
    let page = made(&page, Change::Type { spot: at(9), first: Stamp::new(9, 20), text: "\n\n".into() });
    assert_eq!(source_of(&page, &found.look), "alias:: B\n\n- b\n", "a line begun behind it");
}

/// What is hidden in such a block changes nothing in whether the page may go out.
#[test]
fn a_block_that_becomes_the_head_says_whether_the_page_is_public() {
    for (said, public) in [("false", page::Public::No), ("true", page::Public::Yes)] {
        let (page, _) = page_of("-\n- b\n", Kind::Markdown);
        let first = page.blocks().next().unwrap().id;
        let spot = Spot { page: PAGE, block: first, behind: None };
        let text = format!("created-at:: 1767312000000\npublic:: {said}");
        let page = made(&page, Change::Type { spot, first: Stamp::new(9, 1), text });
        for (quiet, seen) in [(vec![], format!("public:: {said}")), (vec!["public".into()], String::new())] {
            let hides = page::closing(PAGE, page.block(first).unwrap(), Kind::Markdown, &page::Quiet(quiet), None);
            let page = made(&page, hides.unwrap());
            assert_eq!(page.block(first).unwrap().text(), seen);
            assert!(head_to_be(&page).is_some());
            assert_eq!(page::is_public(&page), public);
        }
    }
}

/// A name from the list is written as the lines round it are.
#[test]
fn a_name_chosen_between_the_lines_of_front_matter() {
    let chosen = |text: &str| {
        let block = Block::new(rules::BlockId(Stamp::new(9, 0)), 0, text.replace('|', ""), Stamp::new(9, 1)).as_head();
        let at = text.find('|').unwrap();
        let (before, behind) =
            page::chosen(&block, Kind::Markdown, &(at - 2..at), &page::Chosen::Property("cost".into()));
        format!("{before}|{behind}")
    };
    assert_eq!(chosen("---\ntags: G\n::|\n---"), "cost: |");
    assert_eq!(chosen("---\ntags: G\n---\n::|"), "cost:: |");
}

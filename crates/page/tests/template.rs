//! What a template gives (05).
use page::{Day, Filling, Kind, Moment, Settings, card_of, from_template, read};
use rules::{Page, PageId, Stamps};

fn page(file: &str, text: &str) -> Page {
    let mut stamps = Stamps::of(0);
    let id = PageId(stamps.one());
    let read = read(text.as_bytes(), page::Kind::of(file).unwrap(), &mut stamps);
    Page::of(id, "Templates".into(), file, read.row)
}

/// The template with this name, as it comes to the day Dec 10th, 2026, a Thursday, at 14:05.
fn given(page: &Page, name: &str, kind: Kind) -> Vec<(u16, String)> {
    let card = card_of(page);
    let root = card.templates.iter().find(|(n, _)| n == name).and_then(|(_, block)| page.position(*block)).unwrap();
    let now = Moment { day: Day::new(2026, 12, 10).unwrap(), hour: 14, minute: 5, second: 9 };
    from_template(page, root, &Filling { now, page: "Dec 10th, 2026", kind, settings: &Settings::default() })
}

fn filled(blank: &str) -> String {
    let page = page("pages/Templates.md", &format!("- {blank}\n  template:: x\n"));
    given(&page, "x", Kind::Markdown).remove(0).1
}

#[test]
fn it_comes_without_what_makes_it_a_template() {
    let text = "- Day\n  template:: Daily\n  id:: 64b8f3a1-0000-4000-8000-000000000001\n  mood::\n\t- one\n\t  id:: 64b8f3a1-0000-4000-8000-000000000002\n\t\t- TODO two\n- other\n";
    let all = given(&page("pages/Templates.md", text), "daily", Kind::Markdown);
    assert_eq!(all, [(0, "Day\nmood:: ".into()), (1, "one".into()), (2, "TODO two".into())]);
}

#[test]
fn the_parent_stays_behind_if_it_is_to() {
    let text = "- Day\n  template:: Daily\n  template-including-parent:: false\n\t- one\n\t\t- two\n\t- three\n";
    let all = given(&page("pages/Templates.md", text), "daily", Kind::Markdown);
    assert_eq!(all, [(0, "one".into()), (1, "two".into()), (0, "three".into())]);
}

#[test]
fn from_org_to_markdown_and_back() {
    let org = "* Day\n:PROPERTIES:\n:template: Daily\n:mood: good\n:END:\n** one\n";
    let all = given(&page("pages/Templates.org", org), "daily", Kind::Markdown);
    assert_eq!(all, [(0, "Day\nmood:: good".into()), (1, "one".into())]);
    let markdown = "- Day\n  template:: Daily\n  mood:: good\n\t- one\n";
    let all = given(&page("pages/Templates.md", markdown), "daily", Kind::Org);
    assert_eq!(all, [(0, "Day\n:PROPERTIES:\n:mood: good\n:END:".into()), (1, "one".into())]);
}

#[test]
fn blanks_are_filled() {
    assert_eq!(filled("## Today <% today %>, <%time%>"), "## Today [[Dec 10th, 2026]], 14:05");
    assert_eq!(
        filled("<% Current Page %>: <% yesterday %> <% tomorrow %>"),
        "[[Dec 10th, 2026]]: [[Dec 9th, 2026]] [[Dec 11th, 2026]]"
    );
    assert_eq!(filled("<% nonsense %> <% today"), "<% nonsense %> <% today", "it stays as it was typed");
    assert_eq!(filled("<%%> <% %> 5 <% 6"), "<%%> <% %> 5 <% 6");
}

/// As chrono-node 2.2.4 reads them, which Logseq uses.
#[test]
fn days_in_words() {
    for (words, day) in [
        ("in three days", "Dec 13th, 2026"),
        ("in 2 weeks", "Dec 24th, 2026"),
        ("a month ago", "Nov 10th, 2026"),
        ("5 days from now", "Dec 15th, 2026"),
        ("next Monday", "Dec 14th, 2026"),
        ("next Friday", "Dec 18th, 2026"),
        ("last friday", "Dec 4th, 2026"),
        ("this friday", "Dec 11th, 2026"),
        ("Monday", "Dec 7th, 2026"),
        ("sun", "Dec 13th, 2026"),
        ("next week", "Dec 17th, 2026"),
        ("last year", "Dec 10th, 2025"),
        ("date: 2027-02-03", "Feb 3rd, 2027"),
        ("date: tomorrow", "Dec 11th, 2026"),
        ("December 24th", "Dec 24th, 2026"),
        ("1 jan", "Jan 1st, 2027"),
        ("3 March 2028", "Mar 3rd, 2028"),
    ] {
        assert_eq!(filled(&format!("<% {words} %>")), format!("[[{day}]]"), "{words}");
    }
    for no in ["in many days", "next", "31 feb 2026", "monday night", "in 3 parsecs", "é", "dé 4"] {
        assert_eq!(filled(&format!("<% {no} %>")), format!("<% {no} %>"));
    }
}

/// One answer, for the list, for whoever inserts it, and for what is carried to another day.
#[test]
fn is_it_a_template_and_called_what() {
    use page::{Kind, template_name};
    let called = |text: &str, kind| {
        let id = rules::BlockId(rules::Stamp::new(1, 0));
        template_name(&rules::Block::new(id, 0, text.to_owned(), id.0), kind)
    };
    assert_eq!(called("a\nTEMPLATE:: Name", Kind::Markdown).as_deref(), Some("Name"));
    assert_eq!(called("a\n:PROPERTIES:\n:Template: Name\n:END:", Kind::Org).as_deref(), Some("Name"));
    for none in ["a\ntemplate::", "a\ntemplate:: ", "a template: b", "a\ntemplate:: A\ntemplate:: "] {
        assert_eq!(called(none, Kind::Markdown), None, "{none:?}");
    }
}

#[test]
fn what_stands_in_a_template() {
    let text = "- a\n\t- form\n\t  template:: A\n\t\t- TODO x\n\t\t\t- in\n\t\t\t  template:: B\n\t- TODO y\n- none\n  template::\n\t- TODO z\n";
    let page = page("pages/T.md", text);
    assert_eq!(page::templates_in(&page), vec![2..5]);
    assert!(page::has_open_tasks(&page));
    // the page's own template is all of the page, in either form of its head
    for text in ["template:: Card\n\n- TODO x\n\t- y\n", "- template:: Card\n- TODO x\n\t- y\n"] {
        let page = self::page("pages/T.md", text);
        assert_eq!(page::templates_in(&page), vec![0..3], "{text:?}");
        assert!(!page::has_open_tasks(&page), "{text:?}");
    }
}

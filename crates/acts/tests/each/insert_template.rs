use super::small::*;
use acts::*;
use rules::PageId;

const TEMPLATES: &str = "- Meeting on <% today %>, <% time %>\n  template:: Meeting\n  with::\n\t- ## Points\n\t  collapsed:: true\n\t\t- TODO <% current page %>\n\t- id\n\t  id:: A\n- only\n  template:: Under\n  template-including-parent:: false\n\t- one\n\t\t- two\n- none\n  template:: None\n  template-including-parent:: false\n";
const FILLED: &str =
    "Meeting on [[Jul 7th, 2026]], 14:30\n  with:: \n\t- ## Points\n\t  collapsed:: true\n\t\t- TODO [[a]]\n\t- id";

fn insert(g: &Graph, line: &str, name: &str) -> What {
    // the head of the other page is empty too
    let empty = || g.pages.get(PAGE).unwrap().blocks().rfind(|b| b.text().is_empty()).unwrap().id;
    let spot = if line == "|" { rules::Spot { page: PAGE, block: empty(), behind: None } } else { g.spot(line) };
    What::InsertTemplate(InsertTemplate { at: PasteAt::Spot(spot), name: name.into() })
}
fn graph(source: &str) -> Graph {
    let mut g = Graph::of(source);
    g.and(OTHER, "pages/t.md", &with_ids(TEMPLATES));
    g
}
/// `|` stands where the cursor is, before and after.
fn inserts(before: &str, name: &str, after: &str) {
    let mut g = graph(&before.replace('|', ""));
    let line = before.lines().find(|l| l.contains('|')).unwrap().trim_start().trim_start_matches("- ");
    g.does(insert(&g, line, name));
    assert_eq!(g.with_cursor(), after, "{before:?} {name:?}");
    assert_eq!(g.text_of(OTHER), with_ids(TEMPLATES), "the template stays as it was");
}

#[test]
fn a_whole_copy_where_pasted_blocks_go() {
    inserts("- a|b\n- c\n", "meeting", &format!("- ab\n- {FILLED}|\n- c\n"));
    inserts("- a\n- |\n- c\n", "Meeting", &format!("- a\n- {FILLED}|\n- c\n"));
    inserts("- a|\n\t- b\n", "under", "- a\n\t- one\n\t\t- two|\n\t- b\n");
    inserts("- |\n", "under", "- one\n\t- two|\n");
}

/// A point of a numbered list without a word gives its place too, but not its colour.
#[test]
fn an_empty_row_that_says_something_stays() {
    let to = |own: &str| {
        let mut g = graph(&format!("- a\n- \n{own}  logseq.order-list-type:: number\n"));
        let empty = g.pages.get(PAGE).unwrap().blocks().nth(1).unwrap().id;
        let at = PasteAt::Spot(rules::Spot { page: PAGE, block: empty, behind: None });
        g.does(What::InsertTemplate(InsertTemplate { at, name: "Under".into() }));
        g.text()
    };
    assert_eq!(to("").matches("\n- ").count(), 1, "{}", to(""));
    let coloured = to("  background-color:: red\n");
    assert!(coloured.contains("background-color:: red"), "{coloured}");
}

#[test]
fn a_name_that_leads_nowhere_changes_nothing() {
    let mut g = graph("- a\n");
    assert_eq!(g.refuses(insert(&g, "a|", "Gone")), Reason::NoTemplate("Gone".into()));
    assert_eq!(g.refuses(insert(&g, "a|", "None")), Reason::EmptyTemplate("None".into()));
}

#[test]
fn behind_selected_blocks() {
    let mut g = graph("- a\n\t- b\n- c\n");
    let at = PasteAt::Blocks { page: PAGE, blocks: vec![g.id("a"), g.id("b")] };
    g.does(What::InsertTemplate(InsertTemplate { at, name: "Under".into() }));
    assert_eq!(g.text(), "- a\n\t- b\n- one\n\t- two\n- c\n");
}

#[test]
fn below_all_that_stands_on_the_page() {
    for (before, after) in [("- a\n\t- b\n", "- a\n\t- b\n- one\n\t- two\n"), ("- a\n-\n", "- a\n- one\n\t- two\n")] {
        let mut g = graph(before);
        let at = PasteAt::Blocks { page: PAGE, blocks: vec![] };
        g.does(What::InsertTemplate(InsertTemplate { at, name: "Under".into() }));
        assert_eq!(g.text(), after);
    }
}

/// A block with the properties of the page, and never the properties of the page it comes to.
#[test]
fn of_the_properties_of_a_page() {
    let org = "#+TITLE: Form\n#+template: Card\n#+mood: good\n\n* x\n";
    for (path, source, name) in [
        ("pages/Card.md", "template:: Card\nmood:: good\n\n- x\n", "Card"),
        ("pages/Card.md", "- template:: Card\n  mood:: good\n- x\n", "Card"),
        ("pages/Form.org", org, "Card"),
    ] {
        let mut g = Graph::of("- a\n");
        g.and(OTHER, path, source);
        g.does(insert(&g, "a|", name));
        let title = if path.ends_with("org") { "title:: Form\n  " } else { "" };
        assert_eq!(g.text().to_lowercase(), format!("- a\n- {title}mood:: good\n").to_lowercase(), "{source:?}");
        let mut g = Graph::of("- \n");
        g.and(OTHER, path, source);
        g.does(insert(&g, "|", name));
        assert_eq!(g.with_cursor().to_lowercase(), "mood:: good|\n\n-\n", "{source:?}");
        let page = g.pages.get(PAGE).unwrap();
        assert_eq!(page::properties_of_page(page).len(), 1, "now, and when the file is read again");
        let told = if path.ends_with("org") {
            vec![Told::KeepsItsName { left_out: vec!["title:: Form".into()] }]
        } else {
            vec![]
        };
        assert_eq!(g.told, told);
    }
}

#[test]
fn between_markdown_and_org() {
    let mut g = Graph::at("pages/a.org", "* a\n");
    g.and(OTHER, "pages/t.md", "- # Day\n  template:: d\n  mood:: good\n\t- <% tomorrow %>\n");
    g.does(insert(&g, "a|", "d"));
    let after = "* a\n* Day\n:PROPERTIES:\n:mood: good\n:heading: 1\n:END:\n** [[Jul 8th, 2026]]\n";
    assert_eq!(g.text(), after);
}

#[test]
fn of_two_with_one_name_always_the_same() {
    let mut g = Graph::of("- a\n");
    g.and(OTHER, "pages/z.md", "- last\n  template:: t\n");
    g.and(PageId(rules::Stamp::new(0, 3)), "pages/b.md", "- first\n  template:: T\n- second\n  template:: t\n");
    g.does(insert(&g, "a|", "t"));
    assert_eq!(g.text(), "- a\n- first\n");
}

/// A template within a template is no second one of its name.
#[test]
fn a_copy_bears_no_name() {
    let mut g = Graph::of("- a\n  template:: outer\n\t- b\n\t  template:: inner\n- c\n");
    g.does(insert(&g, "c|", "outer"));
    assert!(g.text().ends_with("- c\n- a\n\t- b\n"), "{}", g.text());
}

/// In a window: what it does not have only the core knows.
#[test]
fn a_window_leaves_it_to_the_core() {
    let mut g = graph("- a\n");
    let wish = g.wish(insert(&g, "a|", "Under"));
    let world = World {
        pages: &g.pages,
        stamps: None,
        directory: None,
        settings: &g.settings,
        uses: None,
        gone: None,
        shut: &[],
        home: None,
    };
    assert_eq!(act(world, &wish), Outcome::NotHere);
}

/// An empty page says of itself what the template begins with, but keeps its name (Q-TEMPLATES, 4); a page with a word doesn't.
#[test]
fn an_empty_page_takes_the_properties_of_a_template() {
    let person = "- title:: Person\n  template:: person\n  type:: [[Person]]\n  Alias:: Human, Man\n\t- born\n";
    let begun = "type:: [[Person]]\n\n- born\n";
    for (before, after) in [
        ("", begun.to_owned()),
        ("- \n", begun.to_owned()),
        ("- \n- \n", "type:: [[Person]]\n\n- \n- born\n".to_owned()),
        ("- a\n- \n", "- a\n- title:: Person\n  type:: [[Person]]\n  Alias:: Human, Man\n\t- born\n".to_owned()),
    ] {
        let mut g = Graph::of(before);
        g.and(OTHER, "pages/t.md", person);
        let page = g.pages.get(PAGE).unwrap();
        let last = page.blocks().last().map_or(rules::BlockId(rules::Stamp::new(9, 0)), |b| b.id);
        let at = PasteAt::Spot(rules::Spot { page: PAGE, block: last, behind: None });
        g.does(What::InsertTemplate(InsertTemplate { at, name: "person".into() }));
        assert_eq!(g.text().replace("-\n", "- \n"), after, "{before:?}");
        let has_told = matches!(&g.told[..], [Told::KeepsItsName { left_out }] if left_out.len() == 2);
        assert_eq!(has_told, !before.contains('a'), "{before:?} {:?}", g.told);
    }
    // of a name and nothing else nothing is left: what follows begins the page
    let mut g = Graph::of("");
    let blocks = vec![(0, "title:: x".into()), (0, "alias:: y\nmood:: ".into()), (0, "tea".into())];
    g.does(What::BeginDay(BeginDay { page: PAGE, blocks }));
    assert_eq!((g.text().as_str(), &g.told[..]), ("mood:: \n\n- tea\n", &[][..]));
}

/// The next letter is a value, and the drawer stays one.
#[test]
fn on_an_org_page_the_cursor_stands_in_the_last_property() {
    let mut g = Graph::at("pages/a.org", "* one\n");
    g.and(OTHER, "pages/t.md", "- a\n  template:: Card\n  owner:: Ann\n  mood::\n");
    let at = PasteAt::Spot(g.spot("one|"));
    g.does(What::InsertTemplate(InsertTemplate { at, name: "card".into() }));
    assert_eq!(g.with_cursor(), "* one\n* a\n:PROPERTIES:\n:owner: Ann\n:mood: |\n:END:\n");
}

/// What stands under them are blocks like others, on a page and on a day; an empty row makes no difference.
#[test]
fn a_page_begun_by_a_template_goes_on_as_any() {
    let meeting = "- template:: Meeting\n  type:: meeting\n\t- one\n\t\t- two\n";
    let blocks = || vec![(0, "type:: meeting".into()), (1, "one".into()), (2, "two".into())];
    for (before, is_day) in [("", false), ("- \n", false), ("", true), ("- \n", true)] {
        let mut g = Graph::of(before);
        g.and(OTHER, "pages/t.md", meeting);
        let first = g.pages.get(PAGE).unwrap().blocks().next().map(|b| b.id);
        let block = first.unwrap_or(rules::BlockId(rules::Stamp::new(9, 0)));
        let at = PasteAt::Spot(rules::Spot { page: PAGE, block, behind: None });
        g.does(match is_day {
            true => What::BeginDay(BeginDay { page: PAGE, blocks: blocks() }),
            false => What::InsertTemplate(InsertTemplate { at, name: "meeting".into() }),
        });
        let row = if is_day && !before.is_empty() { "-\n" } else { "" };
        assert_eq!(g.text(), format!("type:: meeting\n\n{row}- one\n\t- two\n"), "{before:?} {is_day}");
        g.and(OTHER, "pages/t.md", "- the page is found by its own rows\n");
        let one = g.id("one");
        g.does(What::Enter(Enter { spot: g.spot("two|") }));
        g.does(What::Duplicate(Duplicate { page: PAGE, blocks: vec![one], below: true }));
        g.does(What::NewBlock(NewBlock { page: PAGE, blocks: vec![one], at: NewAt::Under }));
        let after = "- one\n\t- two\n\t-\n\t-\n- one\n\t- two\n\t-\n";
        assert_eq!(g.text(), format!("type:: meeting\n\n{row}{after}"), "{before:?} {is_day}");
    }
}

//! What acts do with the head of a page, in each of the forms of chapter 13. `takes` undoes each and looks for the same bytes.
use super::small::*;
use acts::*;
use page::{PropertyName, properties_of_page};
use rules::PageId;

const FORMS: [(&str, &str); 4] = [
    ("pages/a.md", "title:: T\ntags:: G\n\nIntro\n\n- b\n"),
    ("pages/a.md", "---\ntitle: T\ntags: G\n---\nIntro\n\n- b\n"),
    ("pages/a.org", "#+title: T\n#+tags: G\nIntro\n* b\n"),
    ("pages/a.org", ":PROPERTIES:\n:title: T\n:tags: G\n:END:\nIntro\n* b\n"),
];

fn sets(name: &str, value: Option<&str>) -> What {
    let (name, value) = (PropertyName::of(name), value.map(str::to_owned));
    What::SetProperty(SetProperty { page: PAGE, block: None, name, value, sent: None })
}
fn renames(page: PageId, name: &str, into: &[PageId]) -> What {
    let into = into.to_vec();
    What::RenamePage(RenamePage { page, name: name.into(), is_sure: true, into, takes_alias: false, had: None })
}
fn said(g: &Graph, page: PageId) -> Vec<(String, String)> {
    let all = properties_of_page(g.pages.get(page).unwrap()).into_iter();
    all.map(|p| (p.name.as_page().to_owned(), p.value.trim().to_owned())).collect()
}
fn text_of_head(g: &Graph) -> String {
    g.pages.get(PAGE).unwrap().head().text().to_owned()
}

/// Each line comes, changes and goes in the form that is there, and no other line is touched.
#[test]
fn a_property_of_the_page() {
    for (path, source) in FORMS {
        let before = Graph::at(path, source);
        let (head, intro) = (text_of_head(&before), text_of_head(&before).ends_with("Intro"));
        assert!(intro, "{source}");
        let line = head.lines().find(|l| l.contains("tags")).unwrap().to_owned();
        for (act, line_now) in [
            (sets("tags", Some("H")), vec![line.replace('G', "H")]),
            (sets("tags", None), vec![]),
            (sets("cost", Some("2")), vec![line.clone(), line.replace("tags", "cost").replace('G', "2")]),
        ] {
            let mut g = Graph::at(path, source);
            g.does(act);
            let wanted: Vec<String> =
                head.lines().flat_map(|l| if l == line { line_now.clone() } else { vec![l.to_owned()] }).collect();
            assert_eq!(text_of_head(&g), wanted.join("\n"), "{source}");
        }
    }
}

/// What stands between two lines `---` and is no front matter is somebody's text: what an act says of the page goes behind it
/// (questions/Q-FRONT-MATTER.md). Where the head begins with other words it goes above them.
#[test]
fn a_property_of_a_page_that_begins_with_something_else() {
    for (path, above, below, line) in [
        ("pages/a.md", "---\ntitle: L\nwords\n---", "", "cost:: 2"),
        ("pages/a.md", "---\ntitle: L\ntags:\n  - x\n  - y\n---", "", "cost:: 2"),
        ("pages/a.md", "---\nx:: 1\nwords\n---", "", "cost:: 2"),
        ("pages/a.md", "---\n---", "", "cost:: 2"),
        ("pages/a.md", "---\nwords\n---", "Intro\nx:: 1", "cost:: 2"),
        ("pages/a.md", "---\nwords\n---\ny:: 1", "Intro", "cost:: 2"),
        ("pages/a.md", "", "---\nIntro\nand more", "cost:: 2"),
        ("pages/a.md", "", "Intro\nand more", "cost:: 2"),
        ("pages/a.org", "", "Intro\nand more", "#+cost: 2"),
    ] {
        let text = |lines: &[&str]| -> String {
            let all = [&[above], lines, &[below]].concat();
            all.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n")
        };
        for block in ["", if path.ends_with("org") { "\n* b\n" } else { "\n- b\n" }] {
            let mut g = Graph::at(path, &format!("{}\n{block}", text(&[])));
            let others = |g: &Graph| g.pages.get(PAGE).unwrap().blocks().cloned().collect::<Vec<_>>();
            let was = others(&g);
            assert_eq!(text_of_head(&g), text(&[]));
            g.does(sets("cost", Some("2")));
            assert_eq!(text_of_head(&g), text(&[line]));
            g.does(sets("more", Some("3")));
            assert_eq!(text_of_head(&g), text(&[line, &line.replace("cost", "more").replace('2', "3")]));
            assert_eq!(others(&g), was);
        }
    }
}

/// The last one takes the signs round it along.
#[test]
fn the_last_property_of_the_page() {
    for (path, source) in [
        ("pages/a.md", "---\ntags: G\n---\nIntro\n"),
        ("pages/a.org", "#+tags: G\nIntro\n"),
        ("pages/a.md", "tags:: G\nIntro\n"),
    ] {
        let mut g = Graph::at(path, source);
        g.does(sets("tags", None));
        assert_eq!(text_of_head(&g), "Intro", "{source}");
    }
}

/// Of a name that stands there twice each line changes, in whatever form.
#[test]
fn a_property_that_stands_there_twice() {
    for (path, source, after) in [
        ("pages/a.md", "---\ncost: 1\nCost: 2\n---\n", "---\ncost: 3\nCost: 3\n---"),
        ("pages/a.md", "---\ncost: 1\n---\ncost:: 2\n", "---\ncost: 3\n---\ncost:: 3"),
        ("pages/a.org", "#+cost: 1\n#+COST: 2\n", "#+cost: 3\n#+COST: 3"),
    ] {
        let mut g = Graph::at(path, source);
        g.does(sets("cost", Some("3")));
        assert_eq!(text_of_head(&g), after);
    }
}

#[test]
fn the_name_of_a_page() {
    for (path, source) in FORMS {
        let mut g = Graph::at(path, source);
        g.and(OTHER, "pages/G.md", "- x\n");
        g.does(renames(PAGE, "New", &[]));
        g.does(renames(OTHER, "H", &[]));
        let wanted = [("title".to_owned(), "New".to_owned()), ("tags".to_owned(), "H".to_owned())];
        assert_eq!(said(&g, PAGE), wanted, "{source}");
    }
}

/// What it says of itself comes along, and its words in a block.
#[test]
fn a_page_goes_into_another() {
    for (path, source) in FORMS {
        let mut g = Graph::at(path, source);
        g.and(OTHER, &path.replace("a.", "o."), if path.ends_with("org") { "* x\n" } else { "- x\n" });
        g.does(renames(PAGE, "o", &[OTHER]));
        assert_eq!(said(&g, OTHER), [("tags".to_owned(), "G".to_owned())], "{source}");
        let blocks: Vec<_> = g.pages.get(OTHER).unwrap().blocks().map(|b| b.text().to_owned()).collect();
        assert_eq!(blocks, ["x", "Intro", "b"], "{source}");
    }
}

/// Lines become blocks, and those that say something of the page stay.
#[test]
fn the_lines_of_a_head() {
    for (path, source) in FORMS {
        let mut g = Graph::at(path, source);
        let head = g.pages.get(PAGE).unwrap().head().id;
        let own = text_of_head(&g).strip_suffix("Intro").unwrap().trim_end().to_owned();
        g.does(What::SplitLines(SplitLines { page: PAGE, block: head }));
        assert_eq!(text_of_head(&g).trim_end(), own, "{source}");
        let blocks: Vec<_> = g.pages.get(PAGE).unwrap().blocks().map(|b| b.text().to_owned()).collect();
        assert_eq!(blocks, ["Intro", "b"], "{source}");
    }
}

/// What was written into the box for captures goes along as a block says it.
#[test]
fn a_head_that_is_filed() {
    for (path, source) in FORMS {
        let mut g = Graph::at(path, source);
        g.and(OTHER, "pages/o.md", "- x\n");
        g.does(What::Capture(Capture { page: PAGE, to: "o".into() }));
        let text = g.text_of(OTHER);
        assert!(text.contains("tags:: G") && text.contains("Intro"), "{source}: {text}");
    }
}

#[test]
fn another_name_of_the_page() {
    for (path, source, after) in [
        ("pages/a.md", "---\nalias: B\n---\nIntro\n", "---\nalias: C\n---\nIntro"),
        ("pages/a.org", "#+alias: B\nIntro\n", "#+alias: C\nIntro"),
    ] {
        let mut g = Graph::at(path, source);
        g.does(What::RenameAlias(RenameAlias { page: PAGE, alias: "B".into(), name: "C".into(), is_sure: true }));
        assert_eq!(text_of_head(&g), after);
        // its own name needs no line, and the lines round it go too
        g.does(What::RenameAlias(RenameAlias { page: PAGE, alias: "C".into(), name: "a".into(), is_sure: true }));
        assert_eq!(text_of_head(&g), "Intro", "{source}");
    }
}

/// A page that is a template gives what it says and its words, in the form of a block.
#[test]
fn a_page_as_a_template() {
    for (path, source) in [
        ("pages/t.md", "template:: T\nmood:: good\n\nIntro\n\n- b\n"),
        ("pages/t.md", "---\ntemplate: T\nmood: good\n---\nIntro\n\n- b\n"),
        ("pages/t.org", "#+template: T\n#+mood: good\nIntro\n* b\n"),
    ] {
        let mut g = Graph::of("- a\n");
        g.and(OTHER, path, source);
        let (page, a) = g.found("a");
        let at = PasteAt::Spot(rules::Spot { page, block: a.id, behind: a.behind(1) });
        g.does(What::InsertTemplate(InsertTemplate { at, name: "T".into() }));
        let text = g.text();
        assert!(
            text.contains("mood:: good") && text.contains("Intro") && !text.contains("template"),
            "{source}: {text}"
        );
    }
}

/// Chapter 05: he leaves the properties with a line that is none, and is told once, in whatever form they stand.
#[test]
fn a_line_among_them_that_is_none() {
    for (path, was, now, told) in [
        ("pages/a.md", "---\ntags: G\n---", "---\ntags: G\nwords\n---", Some(true)),
        ("pages/a.org", ":PROPERTIES:\n:tags: G\n:END:", ":PROPERTIES:\n:tags: G\nwords\n:END:", Some(true)),
        ("pages/a.md", "tags:: G", "tags:: G\nwords", Some(false)),
        ("pages/a.md", "tags:: G\ncost:: 2", "tags:: G\nwords\ncost:: 2", Some(false)),
        ("pages/a.org", "#+tags: G", "#+tags: G\nwords", Some(false)),
        ("pages/a.md", "---\ntags: G\n---", "---\ntags: G\ncost: 2\n---", None),
        ("pages/a.md", "tags:: G", "tags:: G\ncost:: 2", None),
        ("pages/a.md", "tags:: G", "tags:: G\n\nwords", None),
        ("pages/a.md", "tags:: G\nwords", "tags:: G\nwords\nand more", None),
        ("pages/a.md", "words", "words and more", None),
    ] {
        let astray = |g: &Graph| {
            let page = g.pages.get(PAGE).unwrap();
            page::astray(page.head(), page.kind()).places
        };
        let leaves = |astray| {
            let mut g = Graph::at(path, &format!("{now}\n"));
            let block = g.pages.get(PAGE).unwrap().head().id;
            let wish = g.wish(What::Leave(Leave { page: PAGE, block, state: None, astray }));
            let Outcome::Edited(done) = g.outcome(&wish) else { panic!("{now:?}") };
            done.told.into_iter().map(|told| match told {
                Told::NoProperty { all } => all,
                other => panic!("{other:?}"),
            })
        };
        assert_eq!(leaves(astray(&Graph::at(path, &format!("{was}\n")))).next(), told, "{now:?}");
        assert_eq!(leaves(astray(&Graph::at(path, &format!("{now}\n")))).next(), None, "he knows it: {now:?}");
    }
}

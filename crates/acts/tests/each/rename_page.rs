use super::small::*;
use acts::*;
use rules::{PageId, Stamp};

const THIRD: PageId = PageId(Stamp::new(0, 3));

fn rename(name: &str) -> What {
    What::RenamePage(RenamePage {
        page: PAGE,
        name: name.into(),
        is_sure: false,
        into: vec![],
        takes_alias: false,
        had: None,
    })
}
fn would_merge(name: &str, into: PageId, is_called: &str) -> Reason {
    Reason::WouldMerge { again: Box::new(wish(name, false, &[into])), names: vec![is_called.into()] }
}
fn merges(name: &str, into: &[PageId]) -> What {
    What::RenamePage(wish(name, false, into))
}
fn wish(name: &str, is_sure: bool, into: &[PageId]) -> RenamePage {
    RenamePage { page: PAGE, name: name.into(), is_sure, into: into.into(), takes_alias: false, had: None }
}
fn files(g: &Graph) -> Vec<(String, String)> {
    g.pages.iter().map(|p| (g.directory.name_of(p.id).unwrap().into(), p.file.clone().unwrap_or_default())).collect()
}

#[test]
fn everything_that_carries_the_name() {
    let mut g = Graph::at("pages/Work.md", "- see [[Work]] and #work\n");
    g.and(OTHER, "pages/sub/Work___Plans.org", "#+TITLE: Work/Plans\n* of [[Work][it]]\n");
    g.and(THIRD, "pages/b.md", "tags:: Work\n\n- [[Work/Plans]] `[[Work]]`\n- [[Workshop]]\n");
    g.does(rename("Job"));
    let wanted = [("Job", "pages/Job.md"), ("Job/Plans", "pages/sub/Job___Plans.org"), ("b", "pages/b.md")];
    assert_eq!(files(&g), wanted.map(|(name, file)| (name.to_owned(), file.to_owned())));
    assert_eq!(g.text(), "- see [[Job]] and #Job\n");
    assert_eq!(g.text_of(OTHER), "#+TITLE: Job/Plans\n\n* of [[Job][it]]\n");
    assert_eq!(g.text_of(THIRD), "tags:: Job\n\n- [[Job/Plans]] `[[Work]]`\n- [[Workshop]]\n");
    assert_eq!(g.told, []);
}

#[test]
fn a_title_and_a_name_with_a_link_in_it() {
    let mut g = Graph::at("pages/x.md", "title:: Ada\nicon:: a\n\n- [[Ada]]\n");
    g.and(OTHER, "pages/Notes on [[Ada]].md", "- [[Notes on [[Ada]]]]\n");
    g.does(rename("Ada Berg"));
    assert_eq!(g.text(), "title:: Ada Berg\nicon:: a\n\n- [[Ada Berg]]\n");
    assert_eq!(g.text_of(OTHER), "- [[Notes on [[Ada Berg]]]]\n");
    let wanted = [("Ada Berg", "pages/Ada Berg.md"), ("Notes on [[Ada Berg]]", "pages/Notes on [[Ada Berg]].md")];
    assert_eq!(files(&g), wanted.map(|(name, file)| (name.to_owned(), file.to_owned())));
}

/// Nothing is merged unasked, and what would lead elsewhere is said first.
#[test]
fn a_name_that_somebody_has() {
    let mut g = Graph::at("pages/a.md", "- [[a]]\n");
    g.and(OTHER, "pages/b.md", "alias:: c\n\n- [[d]] [[D]] [[d/e]]\n");
    assert_eq!(g.refuses(rename("B")), would_merge("B", OTHER, "b"));
    assert_eq!(
        g.refuses(rename("c")),
        Reason::NameIsAlias {
            of: "b".into(),
            merge: Box::new(wish("c", false, &[OTHER])),
            take: Box::new(RenamePage { takes_alias: true, ..wish("c", false, &[]) }),
        }
    );
    assert_eq!(
        g.refuses(rename("d")),
        Reason::NameIsLinked {
            again: Box::new(What::RenamePage(wish("d", true, &[]))),
            name: "d".into(),
            links: 2,
            on: vec!["b".into()]
        }
    );
    assert_eq!(g.refuses(rename(" ")), Reason::NoName);
    assert_eq!(g.refuses(rename("Jul 7th, 2026")), Reason::DaysKeepTheirNames);
    g.does(What::RenamePage(RenamePage {
        page: PAGE,
        name: "d".into(),
        is_sure: true,
        into: vec![],
        takes_alias: false,
        had: None,
    }));
    assert_eq!(g.text(), "- [[d]]\n");
    // the page under it would get the name of another one
    let mut g = Graph::at("pages/Trips.md", "- a\n");
    g.and(OTHER, "pages/Trips___Rome.md", "- b\n");
    g.and(THIRD, "pages/Travel___Rome.md", "- c\n");
    assert_eq!(g.refuses(rename("Travel")), would_merge("Travel", THIRD, "Travel/Rome"));
}

#[test]
fn under_itself() {
    let mut g = Graph::at("pages/Work.md", "- [[Work/Plans]]\n");
    g.and(OTHER, "pages/Work___Plans.md", "- [[Work]]\n");
    assert_eq!(g.refuses(rename("Work/Plans")), Reason::NameIsTaken(OTHER));
    g.does(rename("Work/Old"));
    assert_eq!((g.text().as_str(), g.text_of(OTHER).as_str()), ("- [[Work/Old/Plans]]\n", "- [[Work/Old]]\n"));
}

#[test]
fn a_place_that_cannot_hold_the_name() {
    let mut g = Graph::at("pages/status.md", "- [[status]]\n");
    g.and(OTHER, "pages/b.md", "- x\n  status:: open\n");
    g.does(rename("id"));
    assert_eq!(g.text(), "- [[id]]\n");
    assert_eq!(g.told, [Told::OldNameStays { places: 1, pages: vec!["b".into()] }]);
}

/// S085.
#[test]
fn by_its_title() {
    let mut g = Graph::at("pages/Draft.md", "title:: Report\n\n- [[draft]]\n");
    g.and(OTHER, "pages/Draft___One.md", "- #Draft and [[Report]]\n");
    let retitle = |old: &str| What::Retitle(Retitle { page: PAGE, old: old.into() });
    g.does(retitle("Draft"));
    let wanted = [("Report", "pages/Report.md"), ("Report/One", "pages/Report___One.md")];
    assert_eq!(files(&g), wanted.map(|(name, file)| (name.to_owned(), file.to_owned())));
    assert_eq!(g.text(), "title:: Report\n\n- [[Report]]\n");
    assert_eq!(g.text_of(OTHER), "- #Report and [[Report]]\n", "those that led here already need no question");
    let mut g = Graph::at("pages/Draft.md", "title:: Re\n\n- [[Draft]]\n");
    g.and(OTHER, "pages/Re.md", "- its own\n");
    assert_eq!(
        g.refuses(retitle("Draft")),
        Reason::TitleIsTaken { page: PAGE, name: "Re".into(), old: "Draft".into() },
        "nothing is merged unasked"
    );
    g.does(retitle("Re"));
    assert_eq!(g.text(), "title:: Re\n\n- [[Draft]]\n", "another page's name is not followed");
    // the window has looked where the links with the old name lead meanwhile: nowhere
    let mut g = Graph::at("pages/Draft.md", "title:: Report\n\n- [[Draft]]\n");
    let nothing =
        rules::Page::new(OTHER, "Draft".into(), page::Kind::Markdown, rules::BlockId(rules::Stamp::new(7, 1)));
    g.directory.read(&nothing, page::card_of(&nothing));
    g.pages.put(std::sync::Arc::new(nothing));
    g.does(retitle("Draft"));
    assert_eq!(g.text(), "title:: Report\n\n- [[Report]]\n");
}

/// The title was typed already, and is another page's too: the links with the name before it go along, those with this one stay.
#[test]
fn one_page_after_the_title_was_typed() {
    for other in ["pages/Re.md", "pages/A.md"] {
        let mut g = Graph::at("pages/Draft.md", "title:: Re\n\n- [[Draft]] [[Re]]\n");
        g.and(OTHER, other, "title:: Re\n\n- its own\n");
        let one = |into: &[PageId]| RenamePage { had: Some("Draft".into()), ..wish("Re", false, into) };
        let Reason::WouldMerge { again, .. } = g.refuses(What::RenamePage(one(&[]))) else { panic!("{other}") };
        assert_eq!(*again, one(&[OTHER]));
        g.does(What::RenamePage(*again));
        assert_eq!(g.text_of(OTHER), "title:: Re\n\n- its own\n- [[Re]] [[Re]]\n");
    }
    // the links with the name before are another page's by now
    let mut g = Graph::at("pages/Draft.md", "title:: Re\n\n- a\n");
    g.and(OTHER, "pages/Re.md", "- b\n");
    g.and(THIRD, "pages/New.md", "title:: Draft\n\n- c\n");
    let wish = RenamePage { had: Some("Draft".into()), ..wish("Re", false, &[]) };
    assert_eq!(g.refuses(What::RenamePage(wish)), Reason::NameIsTaken(THIRD));
}

#[test]
fn the_old_title_comes_back_and_the_links_of_the_other_page_stay() {
    let mut g = Graph::at("pages/Draft.md", "title:: Re\n\n- [[Draft]] [[Re]]\n");
    g.and(OTHER, "pages/Re.md", "- its own\n");
    let back = |title: &str| What::PutTitleBack(PutTitleBack { page: PAGE, title: title.into() });
    g.does(back("Draft"));
    assert_eq!(g.text(), "title:: Draft\n\n- [[Draft]] [[Re]]\n");
    assert_eq!(g.refuses(back("Re")), Reason::NameIsTaken(OTHER));
}

#[test]
fn a_title_that_was_an_alias_says_whose_links_turn() {
    let mut g = Graph::at("pages/Draft.md", "title:: Hut\n\n- [[Hut]] [[Draft]]\n");
    g.and(OTHER, "pages/Shed.md", "alias:: Hut\n\n- its own\n");
    g.does(What::Retitle(Retitle { page: PAGE, old: "Draft".into() }));
    assert_eq!(g.text(), "title:: Hut\n\n- [[Hut]] [[Hut]]\n");
    assert_eq!(g.told, [Told::LinksTurn { name: "Hut".into(), from: "Shed".into(), links: 1 }]);
}

/// S046, chapter 04: the blocks follow, aliases and tags join, and what both say otherwise stands in a block.
#[test]
fn one_page_goes_into_another() {
    let mut g = Graph::at(
        "pages/A.md",
        "title:: A\nalias:: Aa, b, [[C, D]]\nstatus:: open\nicon:: x\n\n- one [[a]]\n\t- two\n",
    );
    g.and(OTHER, "pages/B.md", "alias:: aa\nstatus:: done\n\n- [[A]] three\n");
    g.and(THIRD, "pages/c.md", "- #A [a](A.md) [[B]]\n");
    assert_eq!(g.refuses(rename("b")), would_merge("b", OTHER, "B"));
    g.does(merges("b", &[OTHER]));
    let whole =
        "alias:: aa, [[C, D]]\nstatus:: done\nicon:: x\n\n- [[B]] three\n- status:: open\n- one [[B]]\n\t- two\n";
    assert_eq!(g.text_of(OTHER), whole);
    assert_eq!(g.text_of(THIRD), "- #B [a](B.md) [[B]]\n");
    assert_eq!((g.text().trim(), &g.pages.get(PAGE).unwrap().file), ("", &None));
    assert!(matches!(g.told[..], [Told::StandsApart { page: OTHER, .. }]), "{:?}", g.told);
}

#[test]
fn pages_under_it_are_merged_too() {
    let mut g = Graph::at("pages/Trips.md", "- a\n");
    g.and(OTHER, "pages/Trips___Rome.md", "- b [[Trips]]\n");
    g.and(THIRD, "pages/Travel___Rome.md", "- c\n");
    g.does(merges("Travel", &[THIRD]));
    assert_eq!(g.text_of(THIRD), "- c\n- b [[Travel]]\n");
    assert_eq!(g.pages.get(PAGE).unwrap().file.as_deref(), Some("pages/Travel.md"));
    // a page doesn't go into one under it
    let mut g = Graph::at("pages/Work.md", "- a\n");
    g.and(OTHER, "pages/Work___Old.md", "- b\n");
    assert_eq!(g.refuses(merges("Work/Old", &[OTHER])), Reason::NameIsTaken(OTHER));
    let mut g = Graph::at("pages/a.md", "- a\n");
    g.and(OTHER, "pages/b.org", "* b\n");
    assert_eq!(g.refuses(rename("b")), Reason::OtherSyntax(OTHER));
}

/// The name of a page that has it as an alias: into that page, or taken from it.
#[test]
fn an_alias_of_another() {
    let graph = || {
        let mut g = Graph::at("pages/a.md", "- one [[a]] [[c]]\n");
        g.and(OTHER, "pages/b.md", "alias:: c, d\n\n- two\n");
        g
    };
    let mut g = graph();
    g.does(merges("c", &[OTHER]));
    assert_eq!(g.text_of(OTHER), "alias:: c, d\n\n- two\n- one [[b]] [[c]]\n");
    let mut g = graph();
    let takes_alias = true;
    g.does(What::RenamePage(RenamePage {
        page: PAGE,
        name: "c".into(),
        is_sure: false,
        into: vec![],
        takes_alias,
        had: None,
    }));
    assert_eq!((g.text(), g.text_of(OTHER)), ("- one [[c]] [[c]]\n".into(), "alias:: d\n\n- two\n".into()));
}

/// Two files of one name (chapter 04): one goes into the other.
#[test]
fn two_files_of_one_name() {
    let mut g = Graph::at("pages/Ideas.md", "- one [[Ideas]]\n");
    g.and(OTHER, "pages/sub/ideas.md", "- two\n");
    g.does(merges("Ideas", &[OTHER]));
    assert_eq!(g.text_of(OTHER), "- two\n- one [[ideas]]\n");
}

/// The day stays the day, whichever of its two files goes.
#[test]
fn two_files_of_one_day() {
    for (one, other) in
        [("journals/2026_07_07.md", "pages/2026-07-07.md"), ("pages/2026-07-07.md", "journals/2026_07_07.md")]
    {
        let mut g = Graph::at(one, "- one [[Jul 7th, 2026]]\n");
        g.and(OTHER, other, "- two\n");
        assert_eq!(g.directory.own_name_of(PAGE), g.directory.own_name_of(OTHER));
        assert_eq!(g.refuses(rename("Jul 8th, 2026")), Reason::DaysKeepTheirNames);
        let before = g.text();
        g.does(merges("Jul 7th, 2026", &[OTHER]));
        assert_eq!(g.text_of(OTHER), "- two\n- one [[Jul 7th, 2026]]\n");
        assert_eq!(g.pages.get(PAGE).unwrap().file, None);
        assert_eq!(before, "- one [[Jul 7th, 2026]]\n");
    }
}

/// Of a property in two lines only one counts, but both are text.
#[test]
fn a_property_said_twice_is_not_lost() {
    let mut g = Graph::at("pages/A.md", "tags:: x\ntags:: y\nalias:: #tea, B\n\n- one\n");
    g.and(OTHER, "pages/B.md", "icon:: i\n\n- two\n");
    g.does(merges("B", &[OTHER]));
    assert_eq!(g.text_of(OTHER), "icon:: i\nalias:: #tea\n\n- two\n- tags:: x\n  tags:: y\n- one\n");
    let mut g = Graph::at("pages/A.md", "- tags:: z\n- one\n");
    g.and(OTHER, "pages/B.md", "- tags:: x\n  tags:: y\n- two\n");
    g.does(merges("B", &[OTHER]));
    assert_eq!(g.text_of(OTHER), "tags:: x\ntags:: y\n\n- two\n- tags:: z\n- one\n");
    // under words it is a block like others
    let mut g = Graph::at("pages/A.md", "words\n\n- tags:: z\n- one\n");
    g.and(OTHER, "pages/B.md", "- two\n");
    g.does(merges("B", &[OTHER]));
    assert_eq!(g.text_of(OTHER), "- two\n- words\n- tags:: z\n- one\n");
}

/// Most texts are not read, as the name can't stand there; however it is written, it is found.
#[test]
fn in_whatever_way_the_name_is_written() {
    for (text, now) in [
        ("[[CAFE\u{301} work]]", "[[Bar]]"),
        ("caf\u{e9}_Work:: x", "bar:: x"),
        ("[[caf\u{e9} wor\u{212a}]]", "[[Bar]]"),
        ("[a](Caf%C3%A9%20work.md)", "[a](Bar.md)"),
        ("[a](../pages/%43af\u{e9}%20work.md)", "[a](../pages/Bar.md)"),
        ("[[Notes on [[caf\u{e9} work]]]]", "[[Notes on [[Bar]]]]"),
    ] {
        let mut g = Graph::at("pages/Caf\u{e9} work.md", "- a\n");
        g.and(OTHER, "pages/b.md", &format!("- o\n- {text}\n"));
        g.does(rename("Bar"));
        assert_eq!(g.text_of(OTHER), format!("- o\n- {now}\n"), "{text}");
    }
}

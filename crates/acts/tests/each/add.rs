use super::small::*;
use acts::*;

#[test]
fn adding() {
    let mut g = Graph::of("- a\n\t- b\n");
    g.does(What::Add(Add { page: PAGE, place: None, text: "- x\n\t- y\n- z".into(), author: None, sent: None }));
    assert_eq!(g.text(), "- a\n\t- b\n- x\n\t- y\n- z\n");
    g.does(What::Add(Add {
        page: PAGE,
        place: Some(place(Some(g.id("a")), None)),
        text: "plain\nlines".into(),
        author: None,
        sent: None,
    }));
    assert_eq!(g.text(), "- a\n\t- plain\n\t  lines\n\t- b\n- x\n\t- y\n- z\n");
    let mut g = Graph::of(&with_ids("- a\n  id:: A\n"));
    g.does(What::Add(Add { page: PAGE, place: None, text: with_ids("- b\n  id:: A"), author: None, sent: None }));
    assert_eq!(g.text(), with_ids("- a\n  id:: A\n- b\n  id: A\n"));
    let mut g = Graph::of("- a\n");
    let text = "- x\n  more\n\t- TODO y\n".into();
    g.does(What::Add(Add { page: PAGE, place: None, text, author: Some("A\nClaude".into()), sent: None }));
    let by = "tine.author:: A Claude";
    assert_eq!(g.text(), format!("- a\n- x\n  {by}\n  more\n\t- TODO y\n\t  {by}\n"));
}

#[test]
fn a_command_says_what_it_means_or_nothing() {
    let add = |text: &str| What::Add(Add { page: PAGE, place: None, text: text.into(), author: None, sent: None });
    let mut g = Graph::of("- a\n");
    g.from = Who::Agent;
    assert_eq!(g.refuses(add("```\nopen")), Reason::DoesNotReadBack);
    g.does(add("```\nclosed\n```"));
    let block = g.id("a");
    let rewrite = |text: &str| What::Rewrite(Rewrite { page: PAGE, block, text: text.into(), author: None });
    assert_eq!(g.refuses(rewrite("title:: x")), Reason::WouldBeOfPage);
    g.does(rewrite("a\ntitle:: x"));
    let mut g = Graph::of("");
    g.from = Who::Agent;
    g.does(add("tags:: x\n\n- first"));
    assert_eq!(g.text(), "tags:: x\n\n- first\n");
    for text in ["title:: X", "- title:: X", "- title:: X\n- y", "\n- type:: x\n- y"] {
        let mut g = Graph::of("");
        g.from = Who::Agent;
        assert_eq!(g.refuses(add(text)), Reason::WouldBeOfPage, "{text}");
        g.from = Who::Me; // what is kept of a file begins the page again as it was
        g.does(add(text));
        assert_eq!(g.pages.get(PAGE).unwrap().blocks().count(), text.matches("- y").count(), "{text}");
        assert!(g.pages.get(PAGE).unwrap().head().text().contains(":: "), "{text}");
    }
    // under what stands there it is a block like any
    let mut g = Graph::of("- a\n");
    g.from = Who::Agent;
    g.does(add("- type:: x\n- y"));
    assert_eq!(g.text(), "- a\n- type:: x\n- y\n");
}

#[test]
fn some_hundred_blocks_and_a_name() {
    let text: String = (0..500).map(|i| format!("- NOW {i}\n")).collect();
    let name = "somebody whose name is long, as names of agents are";
    let mut g = Graph::of("- a\n");
    g.does(What::Add(Add { page: PAGE, place: None, text, author: Some(name.into()), sent: None }));
    assert_eq!((g.text().matches(name).count(), g.text().matches("CLOCK:").count()), (500, 500));
}

use super::small::*;
use acts::*;
use page::Chosen;

/// `[` and `]` stand round what was begun; here as `{` and `}`.
fn chosen(line: &str, into: Chosen) -> impl Fn(&Graph) -> What {
    move |g| {
        let plain = line.replace(['{', '}'], "");
        let (page, block) = g.found(plain.lines().next().unwrap());
        let part = line.find('{').unwrap()..line.find('}').unwrap() - 1;
        let at = rules::Spot { page, block: block.id, behind: block.behind(part.start) };
        let letters = rules::Letters { page, block: block.id, runs: block.letters(part) };
        What::Complete(Complete { at, letters, into: into.clone(), with_blank: false })
    }
}

/// The cursor too.
#[track_caller]
fn becomes(before: &str, line: &str, into: Chosen, after: &str) {
    let mut g = Graph::of(before);
    g.does(chosen(line, into)(&g));
    assert_eq!(g.with_cursor(), after);
}

/// Chapter 13: in an Org page what one does in a Markdown page.
#[test]
fn a_property_in_org() {
    let becomes = |before: &str, line: &str, into: Chosen, after: &str| {
        let mut g = Graph::at("pages/a.org", before);
        g.does(chosen(line, into)(&g));
        assert_eq!(g.with_cursor(), after);
    };
    // the row has no `:id:` but where the line that is begun makes it no drawer
    let (a, seen) = ("a\n:PROPERTIES:\n:id: 12\n", "a\n:PROPERTIES:\n");
    let status = || Chosen::Property("status".into());
    becomes(
        &format!("* {a}:st\n:END:\n"),
        &format!("{a}{{:st}}\n:END:"),
        status(),
        &format!("* {a}:status: |\n:END:\n"),
    );
    let open = || Chosen::Value("open".into());
    let line = format!("{seen}:status{{: o}}\n:END:");
    becomes(&format!("* {a}:status: o\n:END:\n"), &line, open(), &format!("* {a}:status: open|\n:END:\n"));
    let rust = || Chosen::Language("rust".into());
    becomes("* a\n```ru\n", "a\n{```ru}", rust(), "* a\n#+BEGIN_SRC rust\n|\n#+END_SRC\n");
    becomes("* a\n#+BEGIN_SRC ru\n", "a\n{#+BEGIN_SRC ru}", rust(), "* a\n#+BEGIN_SRC rust\n|\n#+END_SRC\n");
    let source = "* a\n#+BEGIN_SRC rust|\nx\n#+END_SRC\n";
    becomes("* a\n#+BEGIN_SRC ru\nx\n#+END_SRC\n", "a\n{#+BEGIN_SRC ru}\nx\n#+END_SRC", rust(), source);
    becomes("* a\n```ru\nx\n```\n", "a\n{```ru}\nx\n```", rust(), "* a\n```rust|\nx\n```\n");
    // from the menu at `/`
    let code = Chosen::Language(String::new());
    becomes("* a\n/co\n", "a\n{/co}", code, "* a\n#+BEGIN_SRC\n|\n#+END_SRC\n");
    let new = || Chosen::Signs(page::Signs::Property);
    becomes("* a /pr\nb\n", "a {/pr}\nb", new(), "* a \n:PROPERTIES:\n:|\n:END:\nb\n");
    becomes(&format!("* {a}:END:\nb /pr\n"), "a\nb {/pr}", new(), &format!("* {a}:|\n:END:\nb \n"));
}

#[test]
fn a_block_gets_its_id_with_the_link_to_it() {
    let link = |g: &Graph, line: &str| Chosen::Block { id: "new".into(), without: Some((PAGE, g.id(line))) };
    let mut g = Graph::of("- buy ((mi))\n- milk\n- salt\n  id:: old\n");
    let before = g.text();
    g.does(chosen("buy {((mi))}", link(&g, "milk"))(&g));
    assert_eq!(g.with_cursor(), "- buy ((new))|\n- milk\n  id:: new\n- salt\n  id:: old\n");
    // it has got one meanwhile
    let mut g = Graph::of(&before);
    g.does(chosen("buy {((mi))}", link(&g, "salt"))(&g));
    assert_eq!(g.with_cursor(), "- buy ((old))|\n- milk\n- salt\n  id:: old\n");
    let known = Chosen::Block { id: "old".into(), without: None };
    becomes("- buy ((sa\n", "buy {((sa}", known, "- buy ((old))|\n");
}

#[test]
fn a_code_block_is_closed_once() {
    let rust = || Chosen::Language("rust".into());
    becomes("- ```ru\n", "{```ru}", rust(), "- ```rust\n  |\n  ```\n");
    becomes("- a\n  ~~~\n", "a\n{~~~}", Chosen::Language(String::new()), "- a\n  ~~~\n  |\n  ~~~\n");
    becomes("- ```ru\n  let a\n  ```\n", "{```ru}\nlet a\n```", rust(), "- ```rust|\n  let a\n  ```\n");
}

#[test]
fn a_box_and_a_placeholder() {
    becomes("- <qu\n", "{<qu}", Chosen::Box(page::Boxed::Quote), "- #+BEGIN_QUOTE\n  |\n  #+END_QUOTE\n");
    let page = Chosen::Placeholder(page::Placeholder::CurrentPage);
    becomes("- see <%cur on\n", "see {<%cur} on", page, "- see <% current page %>| on\n");
}

#[test]
fn a_property_and_its_value() {
    becomes("- a\n  ::st\n", "a\n{::st}", Chosen::Property("status".into()), "- a\n  status:: |\n");
    let open = || Chosen::Value("open".into());
    becomes("- a\n  status::\n", "a\nstatus:{:}", open(), "- a\n  status:: open|\n");
    becomes("- a\n  tags:: x,op, y\n", "a\ntags:: x{,op}, y", open(), "- a\n  tags:: x, open|, y\n");
}

#[test]
fn a_page_and_a_tag() {
    let mut g = Graph::of("- see [[coo]] for dinner\n");
    g.does(chosen("see {[[coo]]} for dinner", Chosen::Page("Cooking".into()))(&g));
    assert_eq!(g.with_cursor(), "- see [[Cooking]]| for dinner\n");
    makes(
        "- see [[coo for dinner\n",
        chosen("see {[[coo} for dinner", Chosen::Page("Cooking".into())),
        "- see [[Cooking]] for dinner\n",
    );
    makes("- #tw\n", chosen("{#tw}", Chosen::Tag("two words".into())), "- #[[two words]]\n");
}

/// Undo of the link asks whether it is whole: somebody's Enter in its middle parts it, though its letters still follow
/// each other; a letter that is erased again does not.
#[test]
fn a_link_made_two_blocks_of_is_not_whole() {
    let mut g = Graph::of("- [[fe\n");
    let link = g.wish(chosen("{[[fe}", Chosen::Page("Ferry".into()))(&g));
    let Outcome::Edited(done) = g.outcome(&link) else { panic!("{link:?}") };
    let back = Back::of(&g.pages, &done.edit);
    g.make(done);
    assert!(back.stands(&g.pages));
    let whole = g.pages.clone();

    g.does(What::Enter(Enter { spot: g.spot("[[Fer|ry]]") }));
    assert_eq!(g.text(), "- [[Fer\n- ry]]\n");
    assert!(!back.stands(&g.pages));

    g.pages = whole;
    g.does(What::Type(Type { spot: g.spot("[[Fer|ry]]"), text: "x".into(), instead_of: None }));
    assert!(!back.stands(&g.pages));
    let (page, block) = g.found("[[Ferxry]]");
    let letters = rules::Letters { page, block: block.id, runs: block.letters(5..6) };
    g.does(What::Erase(Erase { letters }));
    assert!(back.stands(&g.pages));
}

#[test]
fn a_blank_comes_behind_a_link_if_there_is_none() {
    let picked = |before: &str, line: &str, into: Chosen| {
        let mut g = Graph::of(before);
        let What::Complete(complete) = chosen(line, into)(&g) else { panic!() };
        g.does(What::Complete(Complete { with_blank: true, ..complete }));
        g.with_cursor()
    };
    let ferry = || Chosen::Page("Ferry".into());
    assert_eq!(picked("- [[fe\n", "{[[fe}", ferry()), "- [[Ferry]] |\n");
    assert_eq!(picked("- [[fe\n  below\n", "{[[fe}\nbelow", ferry()), "- [[Ferry]] |\n  below\n");
    assert_eq!(picked("- [[fe now\n", "{[[fe} now", ferry()), "- [[Ferry]]| now\n");
    assert_eq!(picked("- a\n  ::st\n", "a\n{::st}", Chosen::Property("status".into())), "- a\n  status:: |\n");
}

/// `/code`, and then the language that is asked for.
#[test]
fn code_with_its_language() {
    let mut g = Graph::of("- /co\n");
    g.does(chosen("{/co}", Chosen::Signs(page::Signs::Code))(&g));
    assert_eq!(g.with_cursor(), "- ```|\n\n  ```\n");
    g.does(chosen("{```}\n\n```", Chosen::Language("rust".into()))(&g));
    assert_eq!(g.with_cursor(), "- ```rust\n  |\n  ```\n");
    // in code that has something in it already one stays where one is
    becomes("- ```ru\n  x\n  ```\n", "{```ru}\nx\n```", Chosen::Language("rust".into()), "- ```rust|\n  x\n  ```\n");
}

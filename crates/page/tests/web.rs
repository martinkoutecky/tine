//! What comes from a web page (chapter 02).
use WebForm::*;
use page::{Kind, Pasted, Web, WebForm, from_web, pasted};

fn part(form: WebForm, inside: Vec<Web>) -> Web {
    Web::Part { form, about: String::new(), inside }
}
fn to(form: WebForm, about: &str, words: &str) -> Web {
    Web::Part { form, about: about.into(), inside: vec![text(words)] }
}
fn text(words: &str) -> Web {
    Web::Text(words.into())
}
fn says(form: WebForm, words: &str) -> Web {
    part(form, vec![text(words)])
}
/// The blocks one gets, with their depths.
fn blocks(parts: &[Web], kind: Kind) -> Vec<(u16, String)> {
    match pasted(&from_web(parts, kind).expect("a form"), kind) {
        Pasted::Blocks(blocks) => blocks,
        Pasted::Words(words) => vec![(99, words)],
    }
}
fn are(wanted: &[(u16, &str)]) -> Vec<(u16, String)> {
    wanted.iter().map(|(depth, text)| (*depth, (*text).to_owned())).collect()
}

fn article() -> Vec<Web> {
    vec![
        says(Heading(1), "The\n  fence"),
        part(Paragraph, vec![text("Paint it "), says(Bold, "white "), text("or "), says(Italic, "blue"), text(".")]),
        says(Heading(2), "Tools"),
        part(
            List,
            vec![
                text("\n  "),
                part(
                    Point,
                    vec![
                        says(Paragraph, "brush"),
                        says(Paragraph, "a wide one"),
                        part(Numbered, vec![says(Point, "wet it")]),
                    ],
                ),
                part(Point, vec![to(Link, "https://a.org/x_(y)", "paint"), text(" here")]),
            ],
        ),
        says(Heading(2), "Then"),
        part(CodeBlock, vec![text("a\n  - b\n")]),
        part(Quote, vec![says(Paragraph, "one"), says(Paragraph, "two")]),
    ]
}

#[test]
fn an_article_keeps_its_structure() {
    let wanted = are(&[
        (0, "# The fence"),
        (1, "Paint it **white** or *blue*."),
        (1, "## Tools"),
        (2, "brush"),
        (3, "a wide one"),
        (3, "wet it\nlogseq.order-list-type:: number"),
        (2, "[paint](https://a.org/x_(y)) here"),
        (1, "## Then"),
        (2, "```\na\n  - b\n```"),
        (2, "> one\n>\n> two"),
    ]);
    assert_eq!(blocks(&article(), Kind::Markdown), wanted);
}

#[test]
fn on_an_org_page() {
    let wanted = are(&[
        (0, "The fence\n:PROPERTIES:\n:heading: 1\n:END:"),
        (1, "Paint it *white* or /blue/."),
        (1, "Tools\n:PROPERTIES:\n:heading: 2\n:END:"),
        (2, "brush"),
        (3, "a wide one"),
        (3, "wet it\n:PROPERTIES:\n:logseq.order-list-type: number\n:END:"),
        (2, "[[https://a.org/x_(y)][paint]] here"),
        (1, "Then\n:PROPERTIES:\n:heading: 2\n:END:"),
        (2, "#+BEGIN_SRC\na\n  - b\n#+END_SRC"),
        (2, "#+BEGIN_QUOTE\none\n\ntwo\n#+END_QUOTE"),
    ]);
    assert_eq!(blocks(&article(), Kind::Org), wanted);
}

#[test]
fn words_in_one_paragraph_go_in_at_the_cursor() {
    let words =
        [part(Paragraph, vec![text(" see "), to(Link, "https://a.org", "this"), text(" \n and "), says(Code, "x`y")])];
    assert_eq!(from_web(&words, Kind::Markdown).unwrap(), "see [this](https://a.org) and ``x`y``");
    assert_eq!(from_web(&[part(Paragraph, vec![text("no form")])], Kind::Markdown), None);
}

#[test]
fn nothing_that_runs_is_an_address() {
    for bad in [
        "javascript:alert(1)",
        "javascript://a%0aalert(1)",
        "data:text/html,x",
        "file:///etc/passwd",
        "/of/the/page",
        "vbscript:x",
    ] {
        assert_eq!(from_web(&[to(Link, bad, "word")], Kind::Markdown).unwrap(), "word", "{bad}");
        assert_eq!(from_web(&[to(Picture, bad, "word")], Kind::Org).unwrap(), "word", "{bad}");
    }
    assert_eq!(
        from_web(&[to(Picture, "https://a.org/b.png", "a fence")], Kind::Markdown).unwrap(),
        "![a fence](https://a.org/b.png)"
    );
}

#[test]
fn a_table_of_words_and_one_that_arranges_the_page() {
    let row = |cells: &[&str]| part(Row, cells.iter().map(|c| part(Cell, vec![says(Paragraph, c)])).collect());
    let table = part(Table, vec![part(Paragraph, vec![text("\n"), row(&["a", "b|c"]), row(&["1"])])]);
    assert_eq!(
        blocks(&[text("x"), table.clone()], Kind::Markdown),
        are(&[(0, "x"), (0, "| a | b\\|c |\n| --- | --- |\n| 1 |  |")])
    );
    assert_eq!(
        blocks(&[text("x"), table], Kind::Org),
        are(&[(0, "x"), (0, "| a | b\\vert{}c |\n|---+---|\n| 1 |  |")])
    );
    let cell = part(Cell, vec![part(List, vec![says(Point, "a"), says(Point, "b")])]);
    let arranges = part(Table, vec![part(Row, vec![cell, says(Cell, "side")])]);
    assert_eq!(blocks(&[arranges], Kind::Markdown), are(&[(0, "a"), (0, "b"), (0, "side")]));
}

#[test]
fn lists_as_word_processors_write_them() {
    let inner = part(List, vec![says(Point, "under")]);
    let beside = part(List, vec![says(Point, "above"), inner.clone(), part(Point, vec![inner])]);
    assert_eq!(blocks(&[beside], Kind::Markdown), are(&[(0, "above"), (1, "under"), (0, ""), (1, "under")]));
}

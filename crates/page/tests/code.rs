//! The parts of a code block, and the code in it letter for letter (chapter 03).
use page::{Kind, SlotKind, code_at, code_nested, codes, ends_code, slots};
use rules::{Block, BlockId, Stamp};

fn block(text: &str) -> Block {
    Block::new(BlockId(Stamp::new(1, 1)), 1, text.to_owned(), Stamp::new(1, 2))
}

/// The language and the code of each.
fn seen(text: &str, kind: Kind) -> Vec<(String, String)> {
    let all = codes(&block(text), kind);
    all.into_iter().map(|c| (text[c.language.clone()].to_owned(), c.code(text))).collect()
}

#[test]
fn the_code_is_what_is_written_between_the_fences() {
    for (text, language, code) in [
        ("```rust\nlet a;\n```", "rust", "let a;"),
        ("a\n```js title=x\n\ta  \n\n b\t\n```\nb", "js", "\ta  \n\n b\t"),
        ("~~~md\nx ```js\n~~ x\n~~~", "md", "x ```js\n~~ x"),
        ("```\n```", "", ""),
        ("```\n\n```", "", ""),
        ("```c\n\n\n```", "c", "\n"),
        ("```{r}\nx\n```", "", "x"),
        ("```js\nx\r\ny\r\n```", "js", "x\r\ny\r"),
        ("> ```js\n>   x\n>\n> ```", "js", "  x\n"),
        ("  ```js\n  x\n  ```", "js", "  x"),
    ] {
        assert_eq!(seen(text, Kind::Markdown), [(language.to_owned(), code.to_owned())], "{text:?}");
    }
    for (text, language, code) in [
        ("#+BEGIN_SRC python :results x\n  a\n#+END_SRC", "python", "  a"),
        ("#+begin_src\na\n#+end_src", "", "a"),
        ("#+BEGIN_EXAMPLE x\na\n#+END_EXAMPLE", "", "a"),
    ] {
        assert_eq!(seen(text, Kind::Org), [(language.to_owned(), code.to_owned())], "{text:?}");
    }
    for none in ["`a`", "```js\nopen", "words"] {
        assert!(seen(none, Kind::Markdown).is_empty(), "{none}");
    }
}

/// Where what can be done with it is drawn, and which of two is meant.
#[test]
fn of_two_the_one_at_the_place() {
    let text = "a\n```js\nx\n```\nb\n```\ny\n```";
    let own = block(text);
    let found: Vec<_> = slots(&own, Kind::Markdown).into_iter().map(|s| (s.from, s.to, s.what)).collect();
    let what = |asks_language| SlotKind::Code { asks_language };
    assert_eq!(found, [(7, 7, what(false)), (19, 19, what(true))]);
    let code = |at| code_at(&own, Kind::Markdown, at).map(|c| c.code(text));
    assert_eq!(
        [0, 2, 7, 9, 10, 16, 19, 21].map(code),
        [
            None,
            Some("x".to_owned()),
            Some("x".to_owned()),
            Some("x".to_owned()),
            Some("x".to_owned()),
            Some("y".to_owned()),
            Some("y".to_owned()),
            Some("y".to_owned())
        ]
    );
}

/// Chapter 03: Tab in code moves its lines, by what the lines around stand in.
#[test]
fn the_lines_of_code_go_in_and_out() {
    // «…» is selected, | is the cursor
    let moves = |marked: &str, kind: Kind, out: bool| {
        let text = marked.replace(['«', '»', '|'], "");
        let from = marked.find(['«', '|']).unwrap();
        let to = marked.find('»').map_or(from, |at| at - '«'.len_utf8());
        let patches = code_nested(&block(&text), kind, from..to, out)?;
        let mut new = text;
        for p in patches.into_iter().rev() {
            new.replace_range(p.part, &p.text);
        }
        Some(new)
    };
    for (marked, further, back) in [
        ("```\na|\n```", "```\n    a\n```", "```\na\n```"),
        ("```\n|\n```", "```\n    \n```", "```\n\n```"),
        ("```\na\n  b\nc|\n```", "```\na\n  b\n  c\n```", "```\na\n  b\nc\n```"),
        ("```\na\n\tb\nc|\n```", "```\na\n\tb\n\tc\n```", "```\na\n\tb\nc\n```"),
        ("```\na\n\tb|\nc\n```", "```\na\n\t\tb\nc\n```", "```\na\nb\nc\n```"),
        (
            "```\na\n    b\n      c\n    d\n        e\n f|\n```",
            "```\na\n    b\n      c\n    d\n        e\n     f\n```",
            "```\na\n    b\n      c\n    d\n        e\nf\n```",
        ),
        // blank lines among them stay, and one before whose first letter the selection ends
        ("```\n«a\n\n  b\n»c\n```", "```\n  a\n\n    b\nc\n```", "```\na\n\nb\nc\n```"),
        ("```\na«a\nb»b\n```", "```\n    aa\n    bb\n```", "```\naa\nbb\n```"),
        ("```make\na|\n```", "```make\n\ta\n```", "```make\na\n```"),
        ("> ```\n> a|\n> ```", "> ```\n>     a\n> ```", "> ```\n> a\n> ```"),
        ("  ```\n    a|\n  ```", "  ```\n      a\n  ```", "  ```\n  a\n  ```"),
    ] {
        assert_eq!(moves(marked, Kind::Markdown, false).as_deref(), Some(further), "{marked:?}");
        assert_eq!(moves(marked, Kind::Markdown, true).as_deref(), Some(back), "{marked:?} out");
    }
    assert_eq!(
        moves("#+BEGIN_SRC c\na|\n#+END_SRC", Kind::Org, false).as_deref(),
        Some("#+BEGIN_SRC c\n    a\n#+END_SRC")
    );
    for elsewhere in ["```j|s\na\n```", "a|\n```\nb\n```", "```\na\n``|`", "```\n«a\n``»`", "« a\n```\nb»\n```", "a|"]
    {
        assert_eq!(moves(elsewhere, Kind::Markdown, false), None, "{elsewhere:?}");
    }
}

/// What would end the code that one pastes into.
#[test]
fn a_text_with_a_fence_ends_the_code() {
    let ends = |text: &str, kind: Kind, by: &str| {
        let at = text.find('|').unwrap();
        ends_code(&block(&text.replace('|', "")), kind, at..at, by)
    };
    for by in ["a\n```\nb", "```js\nx\n```", "a\n  ```\n- b"] {
        assert!(ends("```\n|\n```", Kind::Markdown, by), "{by:?}");
        assert!(ends("~~~\nx\n|\n~~~", Kind::Markdown, by), "{by:?}");
        assert!(ends("````\n|\n````", Kind::Markdown, by), "Logseq reads four as three: {by:?}");
        assert!(!ends("one |\n```\nx\n```", Kind::Markdown, by), "it is in no code: {by:?}");
        assert!(!ends("#+BEGIN_SRC md\n|\n#+END_SRC", Kind::Org, by), "{by:?}");
    }
    assert!(ends("#+BEGIN_SRC org\n|\n#+END_SRC", Kind::Org, "a\n#+END_SRC\nb"));
    for by in ["a", "- b\n\t- c\n", "x ``` y", "a `b`\n\n\n# c", "id:: 1\n#+BEGIN_X"] {
        assert!(!ends("```\na|\n```", Kind::Markdown, by), "{by:?}");
    }
}

#[test]
fn code_in_a_quote_in_a_quote_loses_all_its_signs() {
    for (text, code) in [
        ("> x\n> > ```js\n> > a\n> >   b\n> > ```", "a\n  b"),
        ("> ```js\n> > a\n> ```", "> a"), // that sign is the code's
    ] {
        assert_eq!(seen(text, Kind::Markdown), [("js".to_owned(), code.to_owned())], "{text:?}");
    }
}

/// Each part of an Org quote is a line of its own, as in Markdown, and none is cut inside a letter.
#[test]
fn a_quoted_example_stays_whole_when_the_title_has_wide_letters() {
    let text = "TODO [#B] word16‰\n> ž\n:LOGBOOK:\n:END:";
    let (pieces, _) = page::pieces(&block(text), Kind::Org);
    let lines: Vec<_> = pieces.iter().map(|p| &text[p.text.clone()]).collect();
    assert_eq!(lines, ["TODO [#B] word16‰", "> ž", ":LOGBOOK:\n:END:"]);
}

/// What stands behind a code block in a list, a quote or a box is not in code, and what nothing closes goes to the end.
#[test]
fn code_within_something_else_ends_where_it_ends() {
    for (text, code) in [
        ("a\n* b\n  ```\n  x\n  ```\n  c", vec!["  ```\n  x\n  ```"]),
        ("a\n1. ```\n   x\n   ```\n   c", vec![]),
        ("> a\n> \n\n```\nx\n```\nc", vec!["```\nx\n```"]),
        ("> ```\nx\n```\nc", vec![]),
        ("#+BEGIN_NOTE\n```\nx\n```\n#+END_NOTE\nc", vec!["```\nx\n```"]),
        ("a\n* b\n  ```\n  x\n  ```\nc\n\n```\ny\n```\nd", vec!["  ```\n  x\n  ```", "```\ny\n```"]),
        ("a\n* b\n  ```\n  x\n  ```\nc\n```\ny", vec!["  ```\n  x\n  ```", "```\ny"]),
        ("#+BEGIN_EXAMPLE\n```\n#+END_EXAMPLE\nc", vec![]),
    ] {
        let said = page::meaning(&block(text), Kind::Markdown);
        let found: Vec<_> = said.code.iter().map(|c| &text[c.lines.clone()]).collect();
        assert_eq!(found, code, "{text:?}");
        assert_eq!(said.is_in_code(text.len()), text.ends_with("```\ny"), "{text:?}");
    }
}

/// Code below a quote that also holds a time record: lsdoc counted its place from the quote, and with a sign of several bytes
/// above it that place lay inside the sign, and the core fell.
#[test]
fn code_in_a_quote_with_a_record_stands_where_it_stands() {
    for above in ["> [#A] word\u{1f98a}", "> w", "x\n> w\u{2030}"] {
        for below in ["", "\n:LOGBOOK:\n:END:", "\n:LOGBOOK:\nCLOCK: x\n:END:"] {
            let text = format!("{above}\n```\ncode\u{2030}\n```{below}");
            let code = page::meaning(&block(&text), Kind::Org).code;
            let lines: Vec<_> = code.iter().map(|c| &text[c.lines.clone()]).collect();
            assert_eq!(lines, ["```\ncode\u{2030}\n```"], "{text:?}");
        }
    }
}

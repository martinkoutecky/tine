//! Enter where it adds a line, and where it leaves an empty last one (chapter 02, Typing).
use page::{Kind, OnEnter, on_enter};
use rules::{Block, BlockId, Stamp};

/// `|` is the cursor. A new line, and the cursor in it; or `out:` and what stays.
fn enter(kind: Kind, said: &str) -> String {
    let (mut text, at) = (said.replace('|', ""), said.find('|').unwrap());
    let block = Block::new(BlockId(Stamp::new(9, 0)), 0, text.clone(), Stamp::new(9, 1));
    match on_enter(&block, kind, at, page::Quiet::USUAL) {
        None => "splits".to_owned(),
        Some(OnEnter::Line(begins)) => {
            text.insert_str(at, &format!("\n{begins}|"));
            text
        }
        Some(OnEnter::Opens(end)) => {
            text.insert_str(at, &format!("\n|\n{end}"));
            text
        }
        Some(OnEnter::Leaves(part) | OnEnter::Trails(part)) => {
            text.replace_range(part, "");
            format!("out: {text}")
        }
    }
}
#[track_caller]
fn md(before: &str, after: &str) {
    assert_eq!(enter(Kind::Markdown, before), after, "{before:?}");
}

#[test]
fn enter_adds_a_line() {
    md("```js|\nx\n```", "```js\n|\nx\n```");
    md("```\nx|\n```", "```\nx\n|\n```");
    md("```\n|\n```", "```\n\n|\n```");
    md("```\nx\n|\ny\n```", "```\nx\n\n|\ny\n```");
    md("```calc\n1 + 1|", "```calc\n1 + 1\n|");
    md("#+BEGIN_QUOTE|\n#+END_QUOTE", "#+BEGIN_QUOTE\n|\n#+END_QUOTE");
    md("say\n#+BEGIN_NOTE\nx| y\n#+END_NOTE", "say\n#+BEGIN_NOTE\nx\n| y\n#+END_NOTE");
    md("#+begin_src js|", "#+begin_src js\n|");
    md("$$\na|\n$$", "$$\na\n|\n$$");
    md("$$|", "$$\n|\n$$");
    md("so\n$$|", "so\n$$\n|\n$$");
    md("$$\na|", "$$\na\n|");
    md("> said|", "> said\n> |");
    md(">said|", ">said\n>|");
    md("> |", "> \n> |");
    md("task\nstatus:: open|", "task\nstatus:: open\n|");
    md("status:: open|", "status:: open\n|");
    assert_eq!(enter(Kind::Org, "a\n:PROPERTIES:\n:b: c|\n:END:"), "a\n:PROPERTIES:\n:b: c\n|\n:END:");
}

#[test]
fn enter_leaves_an_empty_last_line() {
    md("```\nx\n|\n```", "out: ```\nx\n```");
    md("```\nx\n|", "out: ```\nx");
    md("#+BEGIN_QUOTE\nx\n|\n#+END_QUOTE", "out: #+BEGIN_QUOTE\nx\n#+END_QUOTE");
    md("#+BEGIN_QUOTE\nx\n|\n#+END_QUOTE\nand more", "out: #+BEGIN_QUOTE\nx\n#+END_QUOTE\nand more");
    md("$$\na\n|\n$$", "out: $$\na\n$$");
    md("$$\na\n|", "out: $$\na");
    md("> said\n> |", "out: > said");
    md("task\nstatus:: open\n|", "out: task\nstatus:: open");
    md("words\n|", "out: words");
    md("words\n|\nid:: x", "out: words\nid:: x");
    assert_eq!(enter(Kind::Org, "a\n:PROPERTIES:\n:b: c\n|\n:END:"), "out: a\n:PROPERTIES:\n:b: c\n:END:");
}

/// What the parser has in a quote or a list, and a `$$` in words, are not taken for more than they are.
#[test]
fn enter_in_what_lies_in_another() {
    md("> ```\n> a|\n> ```", "> ```\n> a\n> |\n> ```");
    md("```\n> a|\n```", "```\n> a\n|\n```");
    md("#+BEGIN_QUOTE\n```\n  a|\n```\n#+END_QUOTE", "#+BEGIN_QUOTE\n```\n  a\n  |\n```\n#+END_QUOTE");
    md("#+BEGIN_QUOTE\n```\n  a|", "#+BEGIN_QUOTE\n```\n  a\n  |");
    md("so $$a|b$$", "so $$a\n|b$$");
    md("#+BEGIN_QU|OTE", "splits");
    md("```\n$$|\n```", "```\n$$\n|\n```");
}

/// While one is in it, a block may hold a line that will begin another, and behind that the same holds.
#[test]
fn code_is_code_behind_a_line_that_begins_a_block() {
    let after = enter(Kind::Org, "\n* so\n#+BEGIN_SRC\n  a|\n#+END_SRC");
    assert_eq!(after, "\n* so\n#+BEGIN_SRC\n  a\n  |\n#+END_SRC");
}

#[test]
fn elsewhere_it_splits() {
    for said in [
        "words|",
        "wo|rds\nstatus:: open",
        "words\n|\nmore",
        "```\nx\n```|",
        "#+BEGIN_QUOTE\nx\n#+END_QUOTE|",
        "$$\na\n$$|",
        "so $$|",
        "|> said",
        "a > b|",
        "costs $$ and more|",
        "|",
    ] {
        md(said, "splits");
    }
}

/// An Org drawer with an empty line in it is none for the parser; what the program keeps there is not seen.
#[test]
fn an_empty_line_among_the_properties_in_org() {
    let org = |before: &str, after: &str| assert_eq!(enter(Kind::Org, before), after, "{before:?}");
    org(
        "a\n:PROPERTIES:\n:b: c\n|\n:id: x\n:collapsed: true\n:END:",
        "out: a\n:PROPERTIES:\n:b: c\n:id: x\n:collapsed: true\n:END:",
    );
    org("a\n:PROPERTIES:\n|\n:b: c\n:END:", "a\n:PROPERTIES:\n\n|\n:b: c\n:END:");
    org("a\n:PROPERTIES:|\n:b: c\n:END:", "a\n:PROPERTIES:\n|\n:b: c\n:END:");
    org("a\n:PROPERTIES:\n:b: c\n:END:|", "splits");
}

/// `id::` and the like stand behind what nothing closes yet, unseen.
#[test]
fn an_end_that_is_not_written_yet_before_hidden_lines() {
    for hidden in [
        "id:: x",
        "collapsed:: true",
        "logseq.order-list-type:: number",
        ":LOGBOOK:\nCLOCK: [2026-07-07 Tue 14:30:05]\n:END:",
    ] {
        md(&format!("$$|\n{hidden}"), &format!("$$\n|\n$$\n{hidden}"));
        for begins in ["```\nx", "#+BEGIN_QUOTE\nx", "$$\nx"] {
            md(&format!("{begins}\n|\n{hidden}"), &format!("out: {begins}\n{hidden}"));
        }
    }
    md("$$|\nmore", "$$\n|\nmore");
}

#[test]
fn enter_in_a_formula_with_a_name() {
    md("\\begin{align}|\nx\n\\end{align}", "\\begin{align}\n|\nx\n\\end{align}");
    md("so\n\\begin{align}\nx| y\n\\end{align}", "so\n\\begin{align}\nx\n| y\n\\end{align}");
    md("\\begin{align}\nx\n|\n\\end{align}", "out: \\begin{align}\nx\n\\end{align}");
    md("\\begin{align}\nx|", "\\begin{align}\nx\n|");
    md("\\begin{a}\n\\begin{b}\nx\n\\end{b}|\n\\end{a}", "\\begin{a}\n\\begin{b}\nx\n\\end{b}\n|\n\\end{a}");
    md("\\begin{align}\nx\n\\end{align}|", "splits");
    md("|\\begin{align}\nx\n\\end{align}", "splits");
}

/// The arrow at the end of these is turned into the real one while one types.
#[test]
fn arrows_are_turned_in_running_text_only() {
    let turned = |kind, text: &str| {
        let block = Block::new(BlockId(Stamp::new(9, 0)), 0, text.to_owned(), Stamp::new(9, 1));
        page::sign_typed(&block, kind, text.find("->").unwrap() + 2).is_some()
    };
    for text in [
        "a -> b",
        "a $x$ -> b",
        "`x` -> b",
        "$$x\ny$$ -> b",
        "[[Page]] -> b",
        r"5 \$ -> b",
        "$x\nb -> c",
        "[a](http://x.org) -> b",
        "a ~b -> c",
        "[[$x]] -> b",
        "a $$x\ny -> b",
        "costs $5 -> b",
        "```\nx\n```\na -> b",
        "#+BEGIN_EXAMPLE\nx\n#+END_EXAMPLE\na -> b",
    ] {
        assert!(turned(Kind::Markdown, text), "{text}");
    }
    for text in [
        "a $x -> b",
        "`x -> b",
        "a\n$$x\ny -> b",
        "[[Pa -> b",
        "[[A]] and [[B -> b",
        "```\na -> b",
        "~~~js\na\na -> b",
        "[a](x -> b",
        "\\(x -> y",
        "\\begin{align}\nx -> y",
        "#+BEGIN_SRC js\na -> b",
        "#+BEGIN_EXPORT latex\na -> b",
        "```\na -> b\n```",
    ] {
        assert!(!turned(Kind::Markdown, text), "{text}");
    }
    for text in ["~a -> b", "say =a -> b", "#+begin_src c\na -> b"] {
        assert!(!turned(Kind::Org, text), "{text}");
    }
    for text in ["~a~ -> b", "=a= -> b", "a = b -> c", "a~b -> c", "a (~x -> b"] {
        assert!(turned(Kind::Org, text), "{text}");
    }
}

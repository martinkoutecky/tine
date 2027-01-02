//! What the letters of a text are drawn as (P7).
use page::{Kind, Mark, MarkKind, paint};
use rules::{Block, BlockId, Stamp};

/// The marks that are no signs, with the words they are on.
fn marks(text: &str, kind: Kind) -> Vec<String> {
    let block = Block::new(BlockId(Stamp::new(1, 1)), 0, text.into(), Stamp::new(1, 2));
    let marks = paint(&block, kind);
    let shown = marks.iter().filter(|m| m.kind != MarkKind::Sign);
    shown.map(|m| format!("{:?} {}", m.kind, &text[m.from..m.to])).collect()
}

/// Chapter 06: behind the state or at the beginning. Elsewhere it is text, and never a tag.
#[test]
fn priorities() {
    let table: &[(&str, &[&str])] = &[
        ("[#A] call", &["Priority(A) [#A]"]),
        ("TODO [#B] call", &["State(Todo) TODO", "Priority(B) [#B]"]),
        ("call [#A] Ben", &[]),
        ("call\n[#C] Ben #A [#B", &["Tag(\"A\") #A", "Tag(\"B\") #B"]),
    ];
    for kind in [Kind::Markdown, Kind::Org] {
        for (text, wanted) in table {
            assert_eq!(marks(text, kind), *wanted, "{text}");
        }
    }
}

/// Chapter 02: in running text only.
#[test]
fn arrows_and_dashes() {
    let table: &[(&str, &[&str])] = &[
        ("a -> b <- c", &["Typed('→') ->", "Typed('←') <-"]),
        ("a=>b <-> c <=> d", &["Typed('⇒') =>", "Typed('⟷') <->", "Typed('⇔') <=>"]),
        ("a --> b <-- c <--> d", &["Typed('⟶') -->", "Typed('⟵') <--", "Typed('⟺') <-->"]),
        ("so -- or so --- 1914--18", &["Typed('–') --", "Typed('—') ---", "Typed('–') --"]),
        ("run it with --force, x-- and a <= b", &[]),
        ("a-b - c ----- d", &[]),
        ("- [ ] a -> b", &["Typed('→') ->"]),
        ("*a -> b*", &["Italic *a -> b*", "Typed('→') ->"]),
        ("`a -> b` [[a -> b]] #a->b", &["Code `a -> b`", "PageLink(\"a -> b\") [[a -> b]]", "Tag(\"a->b\") #a->b"]),
        ("[a -> b](https://x.org/a--b)", &["Address(\"https://x.org/a--b\") [a -> b](https://x.org/a--b)"]),
        ("$a -> b$ https://x.org/a--b", &["Address(\"https://x.org/a--b\") https://x.org/a--b"]),
        ("a\nway:: x -> y", &["Property way:: x -> y", "PropertyName way"]),
        ("```\na -> b\n```", &["CodeBlock ```\na -> b\n```", "Fence ```", "CodeText(\"\") a -> b", "Fence ```"]),
        ("a \\-> b", &[]),
    ];
    for (text, wanted) in table {
        assert_eq!(marks(text, Kind::Markdown), *wanted, "{text}");
    }
    assert_eq!(marks("a -> b =c -> d=", Kind::Org), ["Typed('→') ->", "Code =c -> d="]);
}

/// Chapter 03: a mail address becomes a link by itself.
#[test]
fn bare_mail_addresses() {
    for kind in [Kind::Markdown, Kind::Org] {
        for (text, wanted) in [
            ("to ada.l+x@mail.example.org.", "ada.l+x@mail.example.org"),
            ("(ada@example.org), or", "ada@example.org"),
            ("žofie@příklad.cz: yes", "žofie@příklad.cz"),
        ] {
            assert_eq!(marks(text, kind), [format!("Address(\"mailto:{wanted}\") {wanted}")], "{text}");
        }
        for none in ["git@example.org:a/b", "a @ b.org", "@ada", "ada@home", "ada@1.2", "x@y.org/z", "@@a@b", "a@.org"]
        {
            assert_eq!(marks(none, kind), [] as [String; 0], "{none}");
        }
    }
    assert_eq!(marks("`ada@example.org`", Kind::Markdown), ["Code `ada@example.org`"]);
}

/// Chapter 04: a nested name that is the only words of a link or tag, and never the user's own words.
#[test]
fn nested_names() {
    let paths =
        |text: &str, kind| -> Vec<String> { marks(text, kind).into_iter().filter(|m| m.starts_with("Path")).collect() };
    let is = |text: &str, kind, wanted: &[&str]| assert_eq!(paths(text, kind), wanted, "{text}");
    for kind in [Kind::Markdown, Kind::Org] {
        is("see [[a/b c]] and [[plain]]", kind, &["Path(\"a/b c\") a/b c"]);
        is("#a/b #[[a/b c]] #plain", kind, &["Path(\"a/b\") a/b", "Path(\"a/b c\") a/b c"]);
        is("[[https://x.org/a/b]] a/b", kind, &[]);
    }
    is("`[[a/b]]`", Kind::Markdown, &[]);
    is("[mine]([[a/b]]) [a/b]([[a/b]]) [see #x/y](a/b) [a/b](https://x.org/a/b)", Kind::Markdown, &[]);
    is("[[a/b][mine]] [[a/b][a/b]]", Kind::Org, &[]);
    is("[[on [[a/b]]]] **[[a/b]]**", Kind::Markdown, &["Path(\"a/b\") a/b"]);
}

/// Chapter 04: the inner words lead to the inner page, the rest to the outer one.
#[test]
fn names_in_names() {
    for kind in [Kind::Markdown, Kind::Org] {
        let found = marks("a [[on [[Žofie]] and [[b [[c]]]]]]", kind);
        let links: Vec<_> = found.iter().filter(|m| m.starts_with("PageLink")).collect();
        assert_eq!(
            links,
            [
                "PageLink(\"on [[Žofie]] and [[b [[c]]]]\") [[on [[Žofie]] and [[b [[c]]]]]]",
                "PageLink(\"Žofie\") [[Žofie]]",
                "PageLink(\"b [[c]]\") [[b [[c]]]]",
                "PageLink(\"c\") [[c]]",
            ]
        );
    }
}

/// All of a text as it is seen, away from the cursor: `{Kind …}` around the words, what stands for a sign in `<>`.
fn seen(text: &str, kind: Kind) -> String {
    let block = Block::new(BlockId(Stamp::new(1, 1)), 0, text.into(), Stamp::new(1, 2));
    let mut out = String::new();
    let mut open: Vec<(usize, String)> = Vec::new();
    let mut hidden = 0;
    let marks = paint(&block, kind);
    let mut marks = marks.iter().peekable();
    for (at, letter) in text.char_indices().chain([(text.len(), '\0')]) {
        while open.last().is_some_and(|(to, _)| *to <= at) {
            out += &open.pop().unwrap().1;
        }
        while let Some(mark) = marks.next_if(|m| m.from <= at) {
            let instead = match &mark.kind {
                MarkKind::Sign => Some(String::new()),
                MarkKind::Bullet(s) | MarkKind::Shown(s) | MarkKind::BoxName(s) => Some(format!("<{s}>")),
                MarkKind::Check(done) => Some(if *done { "<x>" } else { "<_>" }.to_owned()),
                _ => None,
            };
            match instead {
                Some(words) => {
                    out += &words;
                    hidden = hidden.max(mark.to);
                }
                None => {
                    out += &format!("{{{} ", format!("{:?}", mark.kind).replace('"', ""));
                    let at = open.partition_point(|(to, _)| *to >= mark.to);
                    open.insert(at, (mark.to, "}".to_owned()));
                }
            }
        }
        if at >= hidden && letter != '\0' {
            out.push(letter);
        }
    }
    out
}

/// The parser reads these tags on an Org page too, as Logseq does.
#[test]
fn coloured_words_on_an_org_page() {
    assert_eq!(seen("a <mark>*y* z</mark> b", Kind::Org), "a {Highlight {Bold y} z} b");
}

/// Chapter 03: a macro that produces headings, lists or paragraphs shows them as such.
#[test]
fn a_macro_of_several_lines() {
    let settings = "{:macros {\"day\" \"## $1\\n- *one*\\n  more\\n\\t- two\\n# Then\\nwords\\n\\n> so\"}}";
    let macros = page::Settings::read(settings).unwrap().macros;
    let block = Block::new(BlockId(Stamp::new(1, 1)), 0, "{{day X}}".into(), Stamp::new(1, 2));
    let Some(MarkKind::Becomes { text, marks }) =
        page::paint_with(&block, Kind::Markdown, &macros).into_iter().map(|m| m.kind).next()
    else {
        panic!()
    };
    let is: Vec<_> = marks.iter().map(|m| format!("{:?} {}", m.kind, &text[m.from..m.to])).collect();
    let wanted = [
        "Heading(2) ## X",
        "Sign ## ",
        "Item - *one*\n  more",
        "Bullet(\"•\") - ",
        "Italic *one*",
        "Sign *",
        "Sign *",
        "Item \t- two",
        "Item \t- two",
        "Sign \t",
        "Bullet(\"•\") - ",
        "Heading(1) # Then",
        "Sign # ",
        "Quote > so",
        "Sign > ",
    ];
    assert_eq!(is, wanted);
}

#[test]
fn own_macros() {
    let settings = "{:macros {\"poem\" \"Roses are **$1**, $2 $3\", :me \"{{me}}!\", \"two\" \"a\\n{{poem $1}}\"}}";
    let macros = page::Settings::read(settings).unwrap().macros;
    let block = |text: &str| Block::new(BlockId(Stamp::new(1, 1)), 0, text.into(), Stamp::new(1, 2));
    let made = |text: &str| page::paint_with(&block(text), Kind::Markdown, &macros).into_iter().map(|m| m.kind).next();
    let Some(MarkKind::Becomes { text, marks }) = made("{{poem red, \"blue\"}}") else { panic!() };
    assert_eq!((text.as_str(), &marks[0].kind), ("Roses are **red**, blue $3", &MarkKind::Bold));
    let Some(MarkKind::Becomes { text, marks }) = made("{{two x}}") else { panic!() };
    assert_eq!((text.as_str(), marks.len()), ("a\n{{poem x}}", 1));
    assert_eq!(made("{{other}}"), None);
    // one that names itself comes to an end
    let mut inner = made("{{me}}");
    for _ in 0..4 {
        inner = match inner {
            Some(MarkKind::Becomes { marks, .. }) => marks.into_iter().map(|m| m.kind).next(),
            _ => panic!(),
        };
    }
    assert!(matches!(inner, Some(MarkKind::Becomes { marks, .. }) if marks.is_empty()));
}

#[test]
fn quotes_boxes_lists_and_lines() {
    let table = [
        ("a\n> one\n> two **b**\nc", "a\n{Quote one\ntwo {Bold b}\nc}"),
        ("a\n> > in\n> out", "a\n{Quote in\nout}"),
        ("a\n> [!note]\n> words", "a\n{Box(note) <note>\nwords}"),
        ("a\n> [!TIP] So\n> words", "a\n{Box(tip) {Bold So}\nwords}"),
        ("a\n#+BEGIN_NOTE\nwords\n\nmore\n#+END_NOTE\nb", "a\n{Box(note) <note>\nwords\n\nmore\n{Fence }}\nb"),
        ("a\n#+BEGIN_QUOTE\nwords\n#+END_QUOTE", "a\n{Quote {Fence }\nwords\n{Fence }}"),
        ("a\n#+BEGIN_CENTER\nwords\n#+END_CENTER", "a\n{Box(center) {Fence }\nwords\n{Fence }}"),
        ("a\n* one\n  more\n  * deep\n+ two", "a\n{Item <•>one\nmore\n{Item <•>deep}}\n{Item <•>two}"),
        ("a\n1. one\n2. two", "a\n{Item <1.>one}\n{Item <2.>two}"),
        ("a\n* [ ] one\n* [x] two\n1. [ ] three", "a\n{Item <_>one}\n{Item <x>two}\n{Item <1.><_>three}"),
        ("a\n+ one\n  -\t[a](b)\n+ [ ] two", "a\n{Item <•>one\n-\t{PageLink(b) a}}\n{Item <_>two}"),
        ("a\n#+BEGIN_TIP\n* one\n#+END_TIP", "a\n{Box(tip) <tip>\n{Item <•>one}\n{Fence }}"),
        ("a\n```rust\nlet a;\n```", "a\n{CodeBlock {Language rust}\n{CodeText(rust) let a;}\n{Fence }}"),
        ("a\n```\nlet a;\n```\nb", "a\n{CodeBlock {Fence }\n{CodeText() let a;}\n{Fence }}\nb"),
        ("a\n---\nb", "a\n{Rule }\nb"),
        ("a[^1] b\n[^1]: the **foot**", "a{Footnote 1} b\n{Footnote 1} the {Bold foot}"),
        ("a <kbd>Ctrl</kbd> H<sub>2</sub>O", "a {Keys Ctrl} H<sub>2</sub>O"),
        ("a <b>x <i>y</i></b> or <u>z</u> b", "a {Bold x {Italic y}} or {Underline z} b"),
        ("<b>alone</b>", "{Bold alone}"),
        ("<b>a *b* [[P]]</b> **c** d", "{Bold a {Italic b} {PageLink(P) P}} {Bold c} d"),
        ("<u># b</u> x", "{Underline # b} x"),
        (
            "a <b>x</i> <script>alert(1)</script> <img src=x onerror=alert(1)>",
            "a <b>x</i> <script>alert(1)</script> <img src=x onerror=alert(1)>",
        ),
        (
            "a <mark style=\"background-color: #ff0; position: fixed\">y</mark>",
            "a {Colored(Colours { letters: None, ground: Some(Ground { color: #ff0, is_dark: Some(false) }), line: None }) y}",
        ),
        ("a <mark style=\"background-color: url(//x)\">y</mark>", "a {Highlight y}"),
        (
            "[:b \"words\"] and [:span {:style \"color: red\"} \"red\" [:i \"too\"]]",
            "{Bold words} and {Colored(Colours { letters: Some(red), ground: None, line: None }) red{Italic too}}",
        ),
        ("a [:b.mine \"words\"] b", "a {Bold words} b"),
        // a new line, as in Logseq, which shows `<br>` as it stands
        ("one[:br]two [:i \"a\" [:br] \"b\"] <br> c", "one<\n>two {Italic a<\n>b} <br> c"),
        ("| a |\n|---|\n| x[:br]y |", "{Table { head: true, sides: [None] } {Cell | a }|\n|---|\n{Cell | x<\n>y }|}"),
        ("<blockquote>\na <b>b</b>\n</blockquote>", "{Quote \na {Bold b}\n}"),
        ("a <blockquote>b</blockquote>", "a <blockquote>b</blockquote>"),
        ("[:script \"x\"]", "[:script \"x\"]"),
        ("a @@html: <b>x</b>@@ b", "a  b"),
        (
            "a <mark style=\"background: navy\">y</mark>",
            "a {Colored(Colours { letters: None, ground: Some(Ground { color: navy, is_dark: Some(true) }), line: None }) y}",
        ),
        (
            "a <mark style=\"background: hsl(240, 100%, 25%)\">y</mark>",
            "a {Colored(Colours { letters: None, ground: Some(Ground { color: hsl(240, 100%, 25%), is_dark: Some(true) }), line: None }) y}",
        ),
        ("a {{cloze one,two,  **b**}}", "a {Cloze one,two,  {Bold b}}"),
        ("a {{cloze one, two}} {{nope x}}", "a {Cloze one, two} {{nope x}}"),
        ("a \\*b\\*", "a *b*"),
        ("\\Delta x", "<Δ> x"),
        ("a\n#+BEGIN_NOTE\nnever closed", "a\n{Tag(+BEGIN_NOTE) #+BEGIN_NOTE}\nnever closed"),
        (
            "| a | b |\n|---|:-:|\n| **1** |  |",
            "{Table { head: true, sides: [None, Some(Center)] } {Cell | a }{Cell | b }|\n|---|:-:|\n{Cell | {Bold 1} }{Cell |  }|}",
        ),
        (
            "a\n| x \\| [[p]] | y |\nb",
            "a\n{Table { head: true, sides: [] } {Cell | x \\| {PageLink(p) p} }{Cell | y }|}\nb",
        ),
        ("a\n```rust\nnever closed", "a\n```rust\nnever closed"),
    ];
    let wrong: Vec<_> = table
        .iter()
        .map(|(text, wanted)| (seen(text, Kind::Markdown), *wanted))
        .filter(|(is, wanted)| is != wanted)
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Whoever draws them puts one into the other: they never cross, and they are whole letters.
fn drawable(text: &str, marks: &[Mark]) -> bool {
    let mut open: Vec<usize> = Vec::new();
    marks.iter().all(|m| {
        while open.last().is_some_and(|to| *to <= m.from) {
            open.pop();
        }
        let is_in = open.last().is_none_or(|to| m.to <= *to);
        open.push(m.to);
        is_in && m.from <= m.to && text.get(m.from..m.to).is_some()
    })
}

#[test]
fn what_is_drawn_never_crosses() {
    fn files_in(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() { files_in(&path, found) } else { found.push(path) }
        }
    }
    let mut files = Vec::new();
    files_in(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures"), &mut files);
    let mut crossed = Vec::new();
    let mut texts = 0;
    for file in files {
        let Some(kind) = page::Kind::of(&file.to_string_lossy()) else { continue };
        let read = page::read(&std::fs::read(&file).unwrap(), kind, &mut rules::Stamps::of(1));
        for block in &read.row {
            texts += 1;
            // also cut off anywhere, as while one types
            let text = block.text();
            for end in text.char_indices().map(|(i, _)| i).chain([text.len()]).rev().take(200) {
                let block = Block::new(block.id, 0, text[..end].to_owned(), Stamp::new(1, 2));
                let marks = paint(&block, kind);
                if !drawable(&text[..end], &marks) {
                    crossed.push((file.clone(), text[..end].to_owned(), marks));
                    break;
                }
            }
        }
    }
    assert!(texts > 500, "{texts}");
    assert!(crossed.is_empty(), "{} of {texts}: {:#?}", crossed.len(), &crossed[..crossed.len().min(4)]);
}

/// The signs round what a page says of itself are no dash and no line across, whatever stands below them (chapter 13).
#[test]
fn the_lines_round_front_matter() {
    for below in ["", "\n", "\nIntro"] {
        let text = format!("---\ntags: é\n---{below}");
        let block = Block::new(BlockId(Stamp::new(1, 1)), 0, text.clone(), Stamp::new(1, 2)).as_head();
        let all: Vec<_> =
            paint(&block, Kind::Markdown).iter().map(|m| format!("{:?} {}", m.kind, &text[m.from..m.to])).collect();
        assert_eq!(all, ["Property ---", "Property tags: é", "PropertyName tags", "Property ---"], "{text:?}");
    }
}

//! Formatting put on and taken off (chapter 02, Typing), what is open before the cursor, and how links are written (04).
#![allow(clippy::disallowed_types)] // the tables have as many shapes as files
use page::{Formatting::*, Kind, MarkKind, Opens, format, link_over, link_to, opening, paint, tag_to};
use rules::{Block, BlockId, Stamp};
use serde_json::Value;

fn block(text: &str) -> Block {
    Block::new(BlockId(Stamp::new(9, 0)), 0, text.to_owned(), Stamp::new(9, 1))
}

/// `<` and `>` stand round the words that are meant, `|` where the cursor is; the same of the outcome.
fn formatted(kind: Kind, how: &page::Formatting, said: &str) -> String {
    let (text, part) = match said.find('|') {
        Some(at) => (said.replace('|', ""), at..at),
        None => (said.replace(['<', '>'], ""), said.find('<').unwrap()..said.find('>').unwrap() - 1),
    };
    let Some(new) = format(&block(&text), kind, part, how) else { return "nothing".to_owned() };
    let mut text = text;
    for patch in new.patches.iter().rev() {
        text.replace_range(patch.part.clone(), &patch.text);
    }
    if new.part.is_empty() {
        text.insert(new.part.start, '|');
    } else {
        text.insert(new.part.end, '>');
        text.insert(new.part.start, '<');
    }
    text
}

#[track_caller]
fn md(how: page::Formatting, before: &str, after: &str) {
    let marks = paint(&block(&before.replace(['<', '>', '|'], "")), Kind::Markdown);
    assert_eq!(formatted(Kind::Markdown, &how, before), after, "{how:?} on {before:?}, read as {marks:?}");
}
/// There, and with the same key back again.
#[track_caller]
fn there_and_back(how: page::Formatting, before: &str, after: &str) {
    md(how.clone(), before, after);
    md(how, after, before);
}

#[test]
fn the_same_key_puts_it_on_and_takes_it_off() {
    there_and_back(Bold, "a <b c> d", "a **<b c>** d");
    there_and_back(Italic, "a <b> d", "a *<b>* d");
    there_and_back(Strike, "<ž>", "~~<ž>~~");
    there_and_back(Highlight, "a <b> d", "a ==<b>== d");
    there_and_back(Code, "a <b> d", "a `<b>` d");
    there_and_back(Italic, "**<b>**", "***<b>***");
    there_and_back(Bold, "*<b>*", "***<b>***");
    for (how, after) in [(Bold, "*<b>*"), (Italic, "/<b>/"), (Strike, "+<b>+"), (Highlight, "^^<b>^^"), (Code, "~<b>~")]
    {
        assert_eq!(formatted(Kind::Org, &how, "a <b> c"), format!("a {after} c"));
        assert_eq!(formatted(Kind::Org, &how, &format!("a {after} c")), "a <b> c");
    }
}

#[test]
fn what_is_put_on_is_read_as_that() {
    let cases = [(Bold, MarkKind::Bold), (Italic, MarkKind::Italic), (Strike, MarkKind::Strike)];
    let more = [(Highlight, MarkKind::Highlight), (Code, MarkKind::Code)];
    for kind in [Kind::Markdown, Kind::Org] {
        for (how, mark) in cases.iter().chain(&more) {
            for text in ["a <b c> d", "<b>", "TODO <b> c", "a [[<x y>]] b", "x\n<y>"] {
                let new = formatted(kind, how, text).replace(['<', '>'], "");
                let marks = paint(&block(&new), kind);
                assert!(marks.iter().any(|m| m.kind == *mark), "{how:?} {kind:?} {text:?}: {new:?}");
            }
        }
    }
}

#[test]
fn a_part_of_what_is_formatted() {
    md(Bold, "**one <two> three**", "**one** <two> **three**");
    md(Bold, "**<one> two**", "<one> **two**");
    md(Bold, "**one <two>**", "**one** <two>");
    md(Bold, "<**one**>", "<one>");
    md(Bold, "<a **b** c>", "**<a b c>**");
    md(Bold, "**on<e** two>", "**on<e two>**");
    md(Italic, "**one <two** three>", "***one <two** three>*");
    md(Bold, "**one *t<w>o* x**", "**one** *t<w>o* **x**");
}

/// The same formatting is written in several ways; what is there keeps its own signs.
#[test]
fn signs_that_somebody_else_has_written() {
    md(Italic, "_one <two> three_", "_one_ <two> _three_");
    md(Italic, "_<one>_", "<one>");
    md(Bold, "__one <two>__", "__one__ <two>");
    md(Highlight, "^^one <two> three^^", "^^one^^ <two> ^^three^^");
    md(Code, "``one <two> three``", "``one`` <two> ``three``");
    md(Italic, "<_one_ two>", "*<one two>*");
    md(Italic, "<one _two_>", "*<one two>*");
    assert_eq!(formatted(Kind::Org, &Code, "=one <two> three="), "=one= <two> =three=");
    assert_eq!(formatted(Kind::Org, &Code, "=<one>="), "<one>");
    // `<` stands for the words here, so the text is given apart
    let html = |text: &str, words: &str| {
        let from = text.find(words).unwrap();
        let new = format(&block(text), Kind::Markdown, from..from + words.len(), &Bold).unwrap();
        let mut text = text.to_owned();
        for patch in new.patches.iter().rev() {
            text.replace_range(patch.part.clone(), &patch.text);
        }
        text
    };
    assert_eq!(html("a <b>one two three</b>", "two"), "a <b>one</b> two <b>three</b>");
    assert_eq!(html("a <b>one</b>", "one"), "a one");
}

#[test]
fn a_link_in_other_formatting() {
    md(Link(None), "**[<one>](https://x.org)**", "**<one>**");
    md(Link(None), "<**[one](https://x.org)**>", "<**one**>");
    md(Link(None), "a *b [o<n>e](https://x.org)*", "a *b o<n>e*");
    md(Link(None), "**[[<page>]]**", "nothing");
    md(Link(None), "**<one>**", "**[one](|)**");
}

#[test]
fn blanks_and_lines() {
    md(Bold, "a< b >c", "a< **b** >c");
    md(Bold, "<a\n\nb>", "**<a**\n\n**b>**");
    md(Bold, "<TODO a>", "<TODO **a>**");
    md(Bold, "<# a\n- b\n1. c>", "<# **a**\n- **b**\n1. **c>**");
    md(Bold, "<a\nkey:: b>", "**<a**\nkey:: b>");
}

#[test]
fn never_inside_of_what_has_another_meaning() {
    md(Bold, "a [[b <c>]]", "a **[[b <c>]]**");
    md(Bold, "a #t<a>g", "a **#t<a>g**");
    md(Bold, "a `b <c>`", "a **`b <c>`**");
    md(Bold, "[<a> b](http://x.org)", "[**<a>** b](http://x.org)");
    md(Bold, "http://x.org/<a>", "**http://x.org/<a>**");
    md(Bold, "```\n<a>\n```", "nothing");
    md(Bold, "a\nkey:: <b>", "nothing");
    md(Bold, "[[a |b]]", "nothing");
    md(Code, "<a ` b>", "<a ` b>");
}

#[test]
fn a_cursor_alone() {
    there_and_back(Bold, "a | b", "a **|** b");
    there_and_back(Italic, "|", "*|*");
    md(Italic, "**|**", "***|***");
    md(Bold, "**one|** b", "**one**| b");
    md(Bold, "**one**| b", "**one|** b");
    md(Bold, "**o|ne** b", "o|ne b");
    md(Bold, "a wo|rd b", "a **wo|rd** b");
    md(Highlight, "a ==|== b", "a | b");
}

#[test]
fn links() {
    let to = || Link(Some("https://x.org/a".to_owned()));
    md(Link(None), "a <b c> d", "a [b c](|) d");
    md(Link(None), "a | d", "a [|]() d");
    md(Link(None), "<https://x.org>", "[|](https://x.org)");
    md(Link(None), "[a <b>](https://x.org)", "a <b>");
    md(Link(None), "[[a <b>]]", "nothing");
    md(to(), "a <b> c", "a [b](https://x.org/a)| c");
    let org = |how, said| formatted(Kind::Org, &how, said);
    assert_eq!(org(Link(None), "a <b> c"), "a [[|][b]] c");
    assert_eq!(org(Link(None), "|"), "[[|][]]");
    assert_eq!(org(to(), "a <b> c"), "a [[https://x.org/a][b]]| c");
    assert_eq!(link_over(Kind::Markdown, "a", "http://x.org/b(c"), "[a](http://x.org/b%28c)");
    assert_eq!(link_over(Kind::Markdown, "a", "http://x.org/b(c)"), "[a](http://x.org/b(c))");
}

fn table(path: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(path);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn the_tables() {
    for row in table("export/paste-address-over-words.json").as_array().unwrap() {
        let said = |key: &str| row[key].as_str().unwrap();
        let kind = if said("format") == "org" { Kind::Org } else { Kind::Markdown };
        assert_eq!(link_over(kind, said("selected"), said("pasted")), said("result"));
    }
    for row in table("names/links-and-tags.json").as_array().unwrap() {
        let said = |key: &str| row[key].as_str().unwrap();
        assert_eq!((link_to(said("name")), tag_to(said("name"))), (said("link").to_owned(), said("tag").to_owned()));
    }
    for name in ["a, b", "v1.", "a#b", "(x)", "日本", "C++", "what?"] {
        let text = format!("see {} now", tag_to(name));
        let tags: Vec<_> = paint(&block(&text), Kind::Markdown).into_iter().map(|m| m.kind).collect();
        assert!(
            tags.contains(&MarkKind::Tag(name.to_owned())) || tags.contains(&MarkKind::PageLink(name.to_owned())),
            "{text}: {tags:?}"
        );
    }
}

/// Who asks for a link gets the list also behind what looks like a formula; what opens by itself stays shut (Q-UNCLOSED-FORMULA).
#[test]
fn opened_by_a_command() {
    let what = |text: &str, by| {
        let settings = page::Settings::default().properties;
        opening(&block(text), Kind::Markdown, text.find("]]").unwrap(), by, &settings).map(|o| o.what)
    };
    for text in ["in $HOME [[]]", "in $HOME [[Gar]]"] {
        assert_eq!(what(text, page::By::Command), Some(Opens::Page));
        assert_eq!(what(text, page::By::Letters), None);
    }
    assert_eq!(what("`a [[]]`", page::By::Command), None);
}

/// What is open at `|`: the whole, and the words in it.
fn open(said: &str) -> String {
    open_in(Kind::Markdown, false, said)
}
fn open_in(kind: Kind, is_head: bool, said: &str) -> String {
    let settings =
        page::PropertyLinks { lists: vec![page::PropertyName::of("authors")], ..page::Settings::default().properties };
    let at = said.find('|').unwrap();
    let text = said.replace('|', "");
    let block = if is_head { block(&text).as_head() } else { block(&text) };
    match opening(&block, kind, at, page::By::Letters, &settings) {
        Some(o) => {
            let sign = match o.what {
                Opens::Page => "[[",
                Opens::Tag => "#",
                Opens::Block => "((",
                Opens::Language => "```",
                Opens::Box => "<",
                Opens::Placeholder => "<%",
                Opens::Property => "::",
                Opens::Value => &text[o.of.clone().unwrap()],
                Opens::Command => "/",
            };
            format!("{sign} {} <{}>", &text[o.whole], &text[o.words])
        }
        None => "nothing".to_owned(),
    }
}

/// Whatever is a code block once it is written out opens no menu while it is being written: one reading says both. (Within a
/// line a single sign may be anything until it is closed.)
#[test]
fn what_will_be_a_code_block_opens_nothing() {
    const PIECES: [&str; 20] = [
        "a",
        " ",
        "\n",
        "$",
        "`c",
        "c`",
        "``c",
        "c``",
        "~",
        "=",
        "[[b]]",
        "[b](c)",
        "\n```\n",
        "\n~~~\n",
        "\n#+BEGIN_SRC js\n",
        "\n#+END_SRC\n",
        "\n#+BEGIN_QUOTE\n",
        "\n#+END_QUOTE\n",
        "\n> ",
        "\n:PROPERTIES:\n:a: b\n:END:\n",
    ];
    let mut seed = 7_u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % n
    };
    let (mut tried, mut wrong) = (0, Vec::new());
    for round in 0..6000 {
        let kind = [Kind::Markdown, Kind::Org][round % 2];
        let whole: String = (0..3 + next(8)).map(|_| PIECES[next(PIECES.len())]).collect();
        let lines = page::meaning(&block(&whole), kind).code.into_iter().map(|c| c.body);
        for part in lines {
            for at in part.clone().filter(|at| whole.is_char_boundary(*at)) {
                tried += 1;
                let said = open_in(kind, false, &format!("{}[[a|", &whole[..at]));
                if said != "nothing" {
                    wrong.push(format!("{kind:?} {:?} at {at} of {whole:?}: {said}", &whole[..at]));
                }
            }
        }
    }
    assert!(
        tried > 3000 && wrong.is_empty(),
        "{} of {tried}:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(12)].join("\n")
    );
}

#[test]
fn a_value_in_front_matter() {
    assert_eq!(open_in(Kind::Markdown, true, "---\ntags: a, Gar|\n---"), "tags , Gar <Gar>");
    assert_eq!(open_in(Kind::Markdown, true, "---\nkind: bo|\n---\nIntro"), "kind : bo <bo>");
    assert_eq!(open_in(Kind::Markdown, true, "---\nkind: note\ntags: Gar|"), "tags : Gar <Gar>", "begun");
    assert_eq!(open_in(Kind::Markdown, true, "---\nkind: note\ntags: Gar|\nmore\n---"), "nothing", "one says nothing");
    for said in ["---\ntags: a\n---\nso: Gar|", "tags: Gar|"] {
        assert_eq!(open_in(Kind::Markdown, true, said), "nothing", "{said}");
    }
    assert_eq!(open("---\ntags: Gar|\n---"), "nothing", "only a page has it");
}

/// In what is shown as a formula nothing is offered: `[[`, `#` and `/` are its letters.
#[test]
fn a_backslash_before_a_letter_is_seen() {
    let hidden =
        |text: &str| paint(&block(text), Kind::Markdown).into_iter().filter(|m| m.kind == MarkKind::Sign).count();
    assert_eq!((hidden("wrong $\\frac{a}{$ end"), hidden("C:\\new"), hidden("a \\* b \\[c")), (0, 0, 2));
}

#[test]
fn nothing_is_open_in_a_formula() {
    for said in [
        "**so $x [[a|$**",
        "|$x #a|$|",
        "\\begin{align}\n[[a|\n\\end{align}",
        "\\begin{align}\na /|\n\\end{align}",
        "so \\(a #b|\\)",
        // not closed yet
        "$a [[b|",
        "so $a /to|",
        "($\\alpha #gar|",
        "so \\(a [[b|",
        "\\begin{align}\na [[b|",
        "$$ a [[b|",
    ] {
        assert_eq!(open(said), "nothing", "{said:?}");
    }
    assert_eq!(open_in(Kind::Org, false, "#+BEGIN_EXPORT latex\n[[a|\n#+END_EXPORT"), "nothing");
    for said in [
        "it costs $5, see [[a|",
        "in US$ [[a|",
        "$x^2$ and [[a|",
        "$a$ [[a|",
        "`$a` [[a|",
        "\\$a [[a|",
        "$$x$$ [[a|",
        "\\(x\\) [[a|",
        "$a\n[[a|",
        // the closing sign of a formula opens no other one, whatever stands around it
        "$O(n)$, see [[a|",
        "$f(x)$, [[a|",
        "($\\{a\\}$) [[a|",
        // nor does one in a name, in an address, or with a blank behind it
        "[[$x]] and [[a|",
        "#[[$x]] and [[a|",
        "{{video $x}} and [[a|",
        "[so]($x) and [[a|",
        "a $ b [[a|",
    ] {
        assert_eq!(open(said), "[[ [[a <a>", "{said:?}");
    }
}

#[test]
fn what_is_open_before_the_cursor() {
    let cases = [
        ("[[|", "[[ [[ <>"),
        ("see [[coo| for dinner", "[[ [[coo <coo>"),
        ("see [[coo|]] for dinner", "[[ [[coo]] <coo>"),
        ("[[Ga|rden]] x", "[[ [[Garden]] <Garden>"),
        ("[[a| [[b]]", "[[ [[a <a>"),
        ("[[Notes on [[Ad|", "[[ [[Ad <Ad>"),
        ("[[a]] b|", "nothing"),
        ("#|", "# # <>"),
        ("a #to|, b", "# #to <to>"),
        ("#t|wo x", "# #two <two>"),
        ("a #[[two w|]]", "# #[[two w]] <two w>"),
        ("a#b|", "nothing"),
        ("## a|", "nothing"),
        ("##|", "nothing"),
        ("# |", "nothing"),
        ("[[a\nb|", "nothing"),
        ("`[[a|`", "nothing"),
        ("```\n[[a|\n```", "nothing"),
        ("```\n#a|", "nothing"),
        ("$x [[a|$", "nothing"),
        ("[a](http://x.org/ #b|)", "nothing"),
        ("tags:: #a|", "# #a <a>"),
        ("tags:: [[a|", "[[ [[a <a>"),
        ("日本 [[日|]]", "[[ [[日]] <日>"),
        ("see ((milk and| bread", "(( ((milk and <milk and>"),
        ("see ((milk|))", "(( ((milk)) <milk>"),
        ("((a [[b|", "[[ [[b <b>"),
        ("[a](((b|)))", "(( ((b)) <b>"),
        ("((a+b)*c|", "nothing"),
        ("`((a|", "(( ((a <a>"),
        ("```|", "``` ``` <>"),
        ("x\n```ru|", "``` ```ru <ru>"),
        ("```r|u\nlet a\n```", "``` ```ru <ru>"),
        ("```\na\n```|", "nothing"),
        ("```ru st|", "nothing"),
        ("a ```ru|", "nothing"),
        ("<|", "< < <>"),
        ("x\n<qu|", "< <qu <qu>"),
        ("a < b|", "nothing"),
        ("a <b|", "nothing"),
        ("<b>|", "nothing"),
        ("due <%tod|", "<% <%tod <tod>"),
        ("<% today| %>", "<% <% today %> < today >"),
        ("<% today %>|", "nothing"),
        ("::|", ":: :: <>"),
        ("a\n::sta|", ":: ::sta <sta>"),
        ("a ::sta|", "nothing"),
        ("status::|", "status : <>"),
        ("a\nstatus:: |", "status :  <>"),
        ("a\nstatus:: in g|arden", "status : in garden <in garden>"),
        ("a\nstatus:: one, two|", "status : one, two <one, two>"),
        ("a\ntags:: one, tw|", "tags , tw <tw>"),
        ("a\ntags:: on|, two", "tags : on <on>"),
        ("a\nAuthors:: Alice, B|", "Authors , B <B>"),
        ("a\nwith:: #alice, |", "with ,  <>"),
        ("a\nwith:: say #1 of all, |", "with : say #1 of all,  <say #1 of all, >"),
        ("a\nwith:: [[A]], [[B]]|", "with , [[B]] <[[B]]>"),
        ("a\nwith:: [[A]], [[B|", "[[ [[B <B>"),
        ("a\nsta|tus:: open", "nothing"),
        ("`a::b|`", "nothing"),
        ("/|", "/ / <>"),
        ("a /qu|ote", "/ /qu <qu>"),
        ("a /link to|", "/ /link to <link to>"),
        ("a /link |", "nothing"),
        ("a / b|", "nothing"),
        ("a/b|", "nothing"),
        ("/usr/bin|", "nothing"),
        ("http://x|", "nothing"),
        ("`a /b|`", "nothing"),
        ("```\n/b|\n```", "nothing"),
        ("[[Project /b|", "[[ [[Project /b <Project /b>"),
        ("a\npath:: /us|", "path : /us </us>"),
    ];
    let wrong: Vec<_> = cases.iter().map(|(said, wanted)| (said, open(said), wanted)).filter(|c| c.1 != *c.2).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Chapter 13: in an Org page what one does in a Markdown page.
#[test]
fn properties_begun_in_org() {
    let cases = [
        ("a\n:PROPERTIES:\n:|\n:END:", ":: : <>"),
        ("a\n:PROPERTIES:\n:sta|\n:END:", ":: :sta <sta>"),
        ("a\n:PROPERTIES:\n:id: 12\n:sta|:\n:END:", ":: :sta: <sta>"),
        ("a\n:PROPERTIES:\n:status: in g|arden\n:END:", "status : in garden <in garden>"),
        ("a\n:PROPERTIES:\n:tags: one, tw|\n:END:", "tags , tw <tw>"),
        ("a\n:PROPERTIES:\n:with: [[B|\n:END:", "[[ [[B <B>"),
        ("a\n:PROPERTIES:\n:END:|", "nothing"),
        ("a\n:PROPERTIES:|\n:END:", "nothing"),
        ("a\n:sta|", "nothing"),
        ("a\n:PROPERTIES:\n:id: 12\n:END:\n:sta|", "nothing"),
        ("#+|", ":: #+ <>"),
        ("a\n:PROPERTIES:\n:id: 12\n:sta|", ":: :sta <sta>"),
        ("a\n:PROPERTIES:\n:with: [[B|", "[[ [[B <B>"),
        ("a\n:LOGBOOK:\n:sta|\n:END:", "nothing"),
        ("#+title: x\n#+sta|", ":: #+sta <sta>"),
        ("#+title: x\n#+tags: one, tw|", "tags , tw <tw>"),
        ("#+BEGIN_QU|", "nothing"),
        ("a\n#+sta|", "nothing"),
        ("a #to|", "# #to <to>"),
        ("::|", "nothing"),
        ("a\n#+BEGIN_SRC |", "``` #+BEGIN_SRC  <>"),
        ("#+begin_src ru|", "``` #+begin_src ru <ru>"),
        ("#+BEGIN_SRC ru|\nx\n#+END_SRC", "``` #+BEGIN_SRC ru <ru>"),
        ("#+BEGIN_SRC rust|x y", "nothing"),
        ("```ru|", "``` ```ru <ru>"),
        ("```\nx\n```|", "nothing"),
        ("#+BEGIN_SRC python\n# comm|", "nothing"),
        ("#+BEGIN_SRC python\n[[foo|", "nothing"),
        ("#+BEGIN_SRC python\n#+END_SRC\n[[foo|", "[[ [[foo <foo>"),
    ];
    let of = |(said, wanted): &(&'static str, &'static str)| {
        (*said, open_in(Kind::Org, !said.contains("a\n"), said), *wanted)
    };
    let wrong: Vec<_> = cases.iter().map(of).filter(|c| c.1 != c.2).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A block of the text has no properties in this form.
#[test]
fn a_block_in_org_offers_no_property_of_the_page() {
    assert_eq!(open_in(Kind::Org, false, "#+sta|"), "nothing");
    assert_eq!(open_in(Kind::Org, false, "#+|"), "nothing");
}

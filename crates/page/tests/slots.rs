//! Which parts of a text are pictures, and of which file; which are formulas; and what is embedded.
use page::{Beside, DrawingKind, Kind, NoResult, Size, SlotKind, Source, drawing_kind, embeds, slots};
use rules::{Block, BlockId, Stamp};

/// Each as it stands in the text, its file and its name.
fn pictures(text: &str, kind: Kind) -> Vec<(String, String, String)> {
    let block = Block::new(BlockId(Stamp::new(1, 1)), 1, text.to_owned(), Stamp::new(1, 2));
    let told = |s: page::Slot| match s.what {
        SlotKind::Picture { file, name, .. } => Some((text[s.from..s.to].to_owned(), file, name)),
        SlotKind::Formula { .. } | SlotKind::Code { .. } => None,
        _ => panic!("no picture"),
    };
    slots(&block, kind).into_iter().filter_map(told).collect()
}

/// Each as it stands in the text, its mathematics, and whether it is set large.
fn formulas(text: &str, kind: Kind) -> Vec<(String, String, bool)> {
    let block = Block::new(BlockId(Stamp::new(1, 1)), 1, text.to_owned(), Stamp::new(1, 2));
    let told = |s: page::Slot| match s.what {
        SlotKind::Formula { tex, display, .. } => Some((text[s.from..s.to].to_owned(), tex, display)),
        _ => None,
    };
    slots(&block, kind).into_iter().filter_map(told).collect()
}

fn one(part: &str, tex: &str, display: bool) -> (String, String, bool) {
    (part.to_owned(), tex.to_owned(), display)
}

#[test]
fn a_formula_in_a_sentence() {
    for kind in [Kind::Markdown, Kind::Org] {
        for (text, part, tex) in [
            ("so $x^2$ holds", "$x^2$", "x^2"),
            ("Ž $\\alpha_1$", "$\\alpha_1$", "\\alpha_1"),
            ("so $$y$$ there", "$$y$$", "y"),
            ("so \\(x\\) there", "\\(x\\)", "x"),
            ("so \\[y\\] there", "\\[y\\]", "y"),
            ("TODO prove $x$", "$x$", "x"),
        ] {
            assert_eq!(formulas(text, kind), [one(part, tex, false)], "{text:?}");
        }
    }
}

#[test]
fn a_formula_among_other_formatting() {
    for (text, part) in [
        ("**so $x$**", "$x$"),
        ("*a $x$ b*", "$x$"),
        ("==$x$==", "$x$"),
        ("[$x$](http://a.b)", "$x$"),
        ("## about $x$", "$x$"),
        ("> say $x$", "$x$"),
        ("* one\n* two $x$", "$x$"),
        ("| a | $x$ |\n|---|---|\n| 1 | 2 |", "$x$"),
        ("note[^1]\n[^1]: $x$", "$x$"),
    ] {
        assert_eq!(formulas(text, Kind::Markdown), [one(part, "x", false)], "{text:?}");
    }
}

#[test]
fn a_formula_on_lines_of_its_own() {
    for kind in [Kind::Markdown, Kind::Org] {
        for (text, part, tex) in [
            ("$$x$$", "$$x$$", "x"),
            ("$$x$$\nand then", "$$x$$", "x"),
            ("as\n$$\na\n+ b\n$$\nso", "$$\na\n+ b\n$$", "a\n+ b"),
            (
                "\\begin{align}\na &= b\n\\end{align}",
                "\\begin{align}\na &= b\n\\end{align}",
                "\\begin{align}\na &= b\n\\end{align}",
            ),
            // its letters keep their size
            (
                "\\begin{Bmatrix}\na\n\\end{Bmatrix}",
                "\\begin{Bmatrix}\na\n\\end{Bmatrix}",
                "\\begin{Bmatrix}\na\n\\end{Bmatrix}",
            ),
            (
                "\\begin{array}{cc}\na&b\n\\end{array}",
                "\\begin{array}{cc}\na&b\n\\end{array}",
                "\\begin{array}\n{cc}\na&b\n\\end{array}",
            ),
        ] {
            assert_eq!(formulas(text, kind), [one(part, tex, true)], "{text:?}");
        }
    }
    let export = "#+BEGIN_EXPORT latex\nx^2\n#+END_EXPORT";
    assert_eq!(formulas(export, Kind::Org), [one(export, "x^2", true)]);
    let quoted = "> $$\n> a\n> $$";
    assert_eq!(formulas(quoted, Kind::Markdown), [one("$$\n> a\n> $$", "a", true)]);
}

/// Where one writes the mathematics: what a press puts the cursor before and behind.
#[test]
fn with_words_beside_it_a_formula_is_within_the_sentence() {
    for text in ["$$E=mc^2$$ [[Target]]", "so\n$$E=mc^2$$ there"] {
        assert_eq!(formulas(text, Kind::Markdown), [one("$$E=mc^2$$", "E=mc^2", false)], "{text:?}");
    }
    assert_eq!(formulas("so\n$$E=mc^2$$\nthere", Kind::Markdown), [one("$$E=mc^2$$", "E=mc^2", true)]);
}

#[test]
fn between_its_signs() {
    for (text, kind, words) in [
        ("so $x + y$ there", Kind::Markdown, "x + y"),
        ("so $$x$$ there", Kind::Markdown, "x"),
        ("so \\(x\\) there", Kind::Markdown, "x"),
        ("$$\na\n+ b\n$$", Kind::Markdown, "a\n+ b"),
        ("> $$\n> a > b\n> $$", Kind::Markdown, "a > b"),
        ("$a>$", Kind::Markdown, "a>"),
        ("\\begin{align}\na &= b\n\\end{align}", Kind::Markdown, "a &= b"),
        ("#+BEGIN_EXPORT latex\nx^2\n#+END_EXPORT", Kind::Org, "x^2"),
    ] {
        let block = Block::new(BlockId(Stamp::new(1, 1)), 1, text.to_owned(), Stamp::new(1, 2));
        let found = slots(&block, kind);
        let [page::Slot { from, to, what: SlotKind::Formula { opens, closes, .. } }] = &found[..] else {
            panic!("{text:?}: {found:?}")
        };
        assert_eq!(&text[from + opens..to - closes], words, "{text:?}");
    }
}

#[test]
fn what_is_no_formula() {
    for text in [
        "two $5 and $10 here",
        "`$x$`",
        "```\n$$\nx\n$$\n```",
        "title:: $x$",
        "$unclosed",
        "$$ unclosed",
        "$$\n$$",
        "a $ b $ c",
        "#+BEGIN_EXPORT html\n$x$\n#+END_EXPORT",
    ] {
        assert_eq!(formulas(text, Kind::Markdown), [], "{text:?}");
    }
}

#[test]
fn a_formula_and_a_picture_of_it() {
    let text = "$x$ ![$y$](../assets/a.png)";
    assert_eq!(formulas(text, Kind::Markdown), [one("$x$", "x", false)]);
    assert_eq!(pictures(text, Kind::Markdown).len(), 1);
}

/// Where a formula is one, a picture is one too: one walk through the text finds both.
#[test]
fn a_picture_in_a_table() {
    for (kind, text, part, name) in [
        (Kind::Markdown, "| x |\n| ![a](../assets/a.png) |", "![a](../assets/a.png)", "a"),
        (Kind::Org, "| x |\n| [[../assets/a.png]] |", "[[../assets/a.png]]", ""),
    ] {
        let found = [(part.to_owned(), "assets/a.png".to_owned(), name.to_owned())];
        assert_eq!(pictures(text, kind), found, "{text:?}");
    }
}

#[test]
fn a_picture_of_the_graph() {
    for (text, part, file, name) in [
        ("![a](../assets/a.png)", "![a](../assets/a.png)", "assets/a.png", "a"),
        ("see ![](assets/a.JPG), then", "![](assets/a.JPG)", "assets/a.JPG", ""),
        ("Ž ![č](/assets/in/č.webp)", "![č](/assets/in/č.webp)", "assets/in/č.webp", "č"),
        ("![a](../assets/a%20b.png)", "![a](../assets/a%20b.png)", "assets/a b.png", "a"),
        ("![a](../assets/50%25.png)", "![a](../assets/50%25.png)", "assets/50%.png", "a"),
        ("![a](../assets/50%.png)", "![a](../assets/50%.png)", "assets/50%.png", "a"),
        ("![a](../assets/a.png){:width 200}", "![a](../assets/a.png){:width 200}", "assets/a.png", "a"),
        ("TODO x ![a](../assets/a.png)", "![a](../assets/a.png)", "assets/a.png", "a"),
        ("a\n![a](../assets/a.png)\nb", "![a](../assets/a.png)", "assets/a.png", "a"),
        ("> ![a](../assets/a.png)", "![a](../assets/a.png)", "assets/a.png", "a"),
    ] {
        assert_eq!(pictures(text, Kind::Markdown), [(part.into(), file.into(), name.into())], "{text:?}");
    }
}

#[test]
fn as_large_as_the_text_says() {
    for (written, size) in [
        ("", Size::Own),
        ("{:width \"50%\"}", Size::Part(50)),
        ("{:width \"400%\"}", Size::Part(100)),
        ("{:height 300, :width 400}", Size::Wide(400)),
        ("{:width 400.6}", Size::Wide(401)),
        ("{:width \"400px\"}", Size::Wide(400)),
        ("{:height 300}", Size::High(300)),
        ("{:width 0}", Size::Own),
        ("{:width -5}", Size::Own),
        ("{:width 99999999999}", Size::Own),
        ("{:width big, :height 20}", Size::High(20)),
        ("{:width [1]}", Size::Own),
        (" {:width 400}", Size::Own),
    ] {
        let text = format!("![a](../assets/a.png){written}");
        let block = Block::new(BlockId(Stamp::new(1, 1)), 1, text.clone(), Stamp::new(1, 2));
        let SlotKind::Picture { size: is, .. } = slots(&block, Kind::Markdown).remove(0).what else {
            panic!("no picture")
        };
        assert_eq!(is, size, "{text}");
    }
}

#[test]
fn in_org() {
    for link in ["[[../assets/a.png]]", "[[file:../assets/a.png]]"] {
        let found = pictures(&format!("see {link}"), Kind::Org);
        assert_eq!(found, [(link.into(), "assets/a.png".into(), String::new())]);
    }
    assert_eq!(pictures("see [[../assets/a.png][the plan]] or [[assets]]", Kind::Org), []);
}

#[test]
fn two_in_one_text() {
    let found = pictures("![a](../assets/a.png) ![b](../assets/b.png)", Kind::Markdown);
    assert_eq!(found.iter().map(|(_, file, _)| file.as_str()).collect::<Vec<_>>(), ["assets/a.png", "assets/b.png"]);
}

#[test]
fn what_stays_text() {
    for text in [
        "[a](../assets/a.png)",
        "![a](../assets/a.pdf)",
        "![a](../assets/a.html)",
        "![a](https://x.y/assets/a.png)",
        "![a](file:///etc/a.png)",
        "![a](../pages/a.png)",
        "`![a](../assets/a.png)`",
        "```\n![a](../assets/a.png)\n```",
        "![a](../assets/a.png",
        "**![a](../assets/a.png)**", // as in Logseq
        "[[../assets/a.png]]",
    ] {
        assert_eq!(pictures(text, Kind::Markdown), [], "{text:?}");
    }
}

#[test]
fn what_is_embedded() {
    let of = |text: &str, kind| {
        let block = Block::new(BlockId(Stamp::new(1, 1)), 1, text.to_owned(), Stamp::new(1, 2));
        embeds(&block, kind).into_iter().map(|e| (text[e.part].to_owned(), e.source)).collect::<Vec<_>>()
    };
    for kind in [Kind::Markdown, Kind::Org] {
        let found = of("a {{embed ((x-1))}} b {{Embed [[Čaj [[a/b]] ]] }}", kind);
        let page = ("{{Embed [[Čaj [[a/b]] ]] }}".into(), Source::Page("Čaj [[a/b]]".into()));
        assert_eq!(found, [("{{embed ((x-1))}}".into(), Source::Block("x-1".into())), page]);
        for text in ["{{embed x}}", "{{embed [[]]}}", "{{embed (( ))}}", "{{query [[a]]}}", "{{embed [[a]]"] {
            assert_eq!(of(text, kind), [], "{text:?}");
        }
    }
    assert_eq!(of("`{{embed [[a]]}}`", Kind::Markdown), []);
}

/// Behind which text of the block each result stands.
fn results(text: &str, kind: Kind) -> Vec<(&str, Result<String, NoResult>)> {
    let block = Block::new(BlockId(Stamp::new(1, 1)), 1, text.to_owned(), Stamp::new(1, 2));
    let told = |s: page::Slot| match s.what {
        SlotKind::Calculated { beside, .. } => {
            assert_eq!(s.from, s.to, "it takes no place");
            let line = &text[text[..s.from].rfind('\n').map_or(0, |i| i + 1)..s.from];
            match beside {
                Beside::Result(out) => Some((line, Ok(out))),
                Beside::Marked(why) => Some((line, Err(why))),
                Beside::Nothing => panic!("nothing stands beside an empty line"),
            }
        }
        _ => None,
    };
    slots(&block, kind).into_iter().filter_map(told).collect()
}

#[test]
fn each_line_of_a_calculator_has_its_result_behind_it() {
    let out = |said: &str| Ok::<_, NoResult>(said.to_owned());
    let found = [("a = 2 * 3", out("6")), ("a + 1", out("7"))];
    for text in
        ["```calc\na = 2 * 3\n\na + 1\n```", "Sums\n~~~CALC\na = 2 * 3\n# only words\na + 1\n~~~\nand words behind"]
    {
        assert_eq!(results(text, Kind::Markdown), found, "{text:?}");
    }
    assert_eq!(results("#+BEGIN_SRC calc\na = 2 * 3\na + 1\n#+END_SRC", Kind::Org), found);
    // indented in a list and in a quote: behind the line as it stands there
    let indented = results("- so\n  ```calc\n  1 + 1\n  ```", Kind::Markdown);
    assert_eq!(indented, [("  1 + 1", out("2"))]);
    let quoted = results("> ```calc\n> 1 + 1\n> ```", Kind::Markdown);
    assert_eq!(quoted.iter().map(|r| &r.1).collect::<Vec<_>>(), [&out("2")]);
}

#[test]
fn a_line_that_is_no_sum_is_marked_and_the_next_computes() {
    let found = results("```calc\n1 +\nb\n1/0\n2\n```", Kind::Markdown);
    let why: Vec<_> = found.iter().map(|(line, result)| (*line, result.clone())).collect();
    assert!(matches!(why[0], ("1 +", Err(NoResult::NotRead(_)))), "{why:?}");
    assert!(matches!(why[1], ("b", Err(NoResult::NoSuchName(_)))), "{why:?}");
    assert_eq!(why[2], ("1/0", Err(NoResult::NoNumber)));
    assert_eq!(why[3], ("2", Ok("2".to_owned())));
}

#[test]
fn what_is_no_calculator_has_no_results() {
    for text in ["1 + 1", "`1 + 1` in calc", "```js\n1 + 1\n```", "```\ncalc\n1 + 1\n```", "```calc\n1 + 1"] {
        assert!(results(text, Kind::Markdown).is_empty(), "{text:?}");
    }
}

#[test]
fn a_tree_of_names() {
    let tree = |text: &str| {
        let block = Block::new(BlockId(Stamp::new(1, 1)), 1, text.to_owned(), Stamp::new(1, 2));
        slots(&block, Kind::Markdown).pop().map(|s| (text[s.from..s.to].to_owned(), s.what))
    };
    let is = |part: &str, name: &str| Some((part.to_owned(), SlotKind::Tree(name.into())));
    assert_eq!(tree("see {{namespace Shed/Tools}} here"), is("{{namespace Shed/Tools}}", "Shed/Tools"));
    assert_eq!(tree("{{namespace [[Shed]]}}"), is("{{namespace [[Shed]]}}", "Shed"));
    assert_eq!(tree("`{{namespace Shed}}` {{namespace}} {{names Shed}}"), None);
}

#[test]
fn a_reference_in_the_value_of_a_property() {
    let id = "65f0a1b2-0000-4000-8000-000000000001";
    for (text, is_one) in [
        (format!("words\nsource:: see (({id})) there"), true),
        (format!("source:: (({id}))"), true),
        (format!("source:: \"(({id}))\""), false),
    ] {
        let block = Block::new(BlockId(Stamp::new(0, 0)), 1, text.clone(), Stamp::new(0, 1));
        let found: Vec<_> = slots(&block, Kind::Markdown).into_iter().map(|s| text[s.from..s.to].to_owned()).collect();
        assert_eq!(found, if is_one { vec![format!("(({id}))")] } else { vec![] }, "{text}");
    }
}

#[test]
fn a_drawing_is_known_by_its_double_ending() {
    for (file, want) in [
        ("assets/plan.drawio.svg", Some(DrawingKind::Drawio)),
        ("assets/in/PLAN.DRAWIO.PNG", Some(DrawingKind::Drawio)),
        ("assets/v1.2.drawio.svg", Some(DrawingKind::Drawio)),
        ("assets/sketch.excalidraw.svg", Some(DrawingKind::Excalidraw)),
        ("assets/sketch.EXCALIDRAW.PNG", Some(DrawingKind::Excalidraw)),
        ("assets/photo.png", None),
        ("assets/icon.svg", None),
        ("assets/drawio.svg", None),
        ("assets/.drawio.svg", None),
        ("assets/plan.drawio.jpg", None),
        ("assets/plan.drawio.svg.bak", None),
        ("assets/plan.drawio", None),
        ("assets/sketch.excalidraw.webp", None),
    ] {
        assert_eq!(drawing_kind(file), want, "{file}");
    }
    let of = |text: &str, kind| {
        let block = Block::new(BlockId(Stamp::new(1, 1)), 1, text.to_owned(), Stamp::new(1, 2));
        match slots(&block, kind).remove(0).what {
            SlotKind::Picture { drawing, .. } => drawing,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(of("![p](../assets/plan.drawio.svg)", Kind::Markdown), Some(DrawingKind::Drawio));
    assert_eq!(of("[[../assets/sketch.excalidraw.png]]", Kind::Org), Some(DrawingKind::Excalidraw));
    assert_eq!(of("![](../assets/photo.png)", Kind::Markdown), None);
}

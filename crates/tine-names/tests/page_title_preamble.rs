//! T1 (og-t): the page title is read from the preamble the page model reads
//! (`doc::parse` / `org::parse_org` `pre_block`), and a line-streaming reader
//! that stops where `preamble_read` says `Settled` gets the same answer as a
//! reader of the whole file.
use tine_base::format::Format;
use tine_names::page_title::{page_title_from_preamble, preamble_read, PreambleRead};

const SHAPES: &[(&str, Format, Option<&str>)] = &[
    ("title:: Plain\n\n- body\n", Format::Md, Some("Plain")),
    (
        "# Heading\ntitle:: Heading Prop\n\n- body\n",
        Format::Md,
        None,
    ),
    (
        // Opening text (a fence) before the property node: no page properties
        // (named difference; OG reads `Fenced`; REG-CM-HEADER-TEXT-HIDDEN).
        "```\n- not a block\n```\ntitle:: Fenced\n- body\n",
        Format::Md,
        None,
    ),
    ("```\n- x\n```\n", Format::Md, None),
    (
        // Same rule as the fence above (named difference; OG reads `Src`).
        "#+BEGIN_SRC\n- x\n#+END_SRC\ntitle:: Src\n- b\n",
        Format::Md,
        None,
    ),
    // OG (mldoc 1.5.9 + extract-blocks) reads only the first property node,
    // which the `#tag line` ends: `title::` after it is opening text.
    (
        "alias:: a\n#tag line\ntitle:: After Tag\n- b\n",
        Format::Md,
        None,
    ),
    ("title:: Crlf\r\n\r\n- body\r\n", Format::Md, Some("Crlf")),
    (
        "alias:: a\rtitle:: Lone Cr\r- body\r",
        Format::Md,
        Some("Lone Cr"),
    ),
    ("- first\ntitle:: Too Late\n", Format::Md, None),
    ("title:: No Blocks\n", Format::Md, Some("No Blocks")),
    ("#+title: Org Title\n* h\n", Format::Org, Some("Org Title")),
    (
        "#+BEGIN_SRC\n* x\n#+END_SRC\n#+title: Org Src\n* r\n",
        Format::Org,
        Some("Org Src"),
    ),
    (
        ":PROPERTIES:\n:title: Drawer\n:END:\n* h\n",
        Format::Org,
        Some("Drawer"),
    ),
    ("* h\n#+title: Late\n", Format::Org, None),
];

fn streamed(text: &str, format: Format) -> String {
    let mut prefix = String::new();
    for line in text.split_inclusive(['\n']) {
        prefix.push_str(line);
        match preamble_read(&prefix, format) {
            PreambleRead::Settled(title) => {
                assert_eq!(
                    title,
                    page_title_from_preamble(text, format),
                    "settled title agrees with whole file"
                );
                return prefix;
            }
            PreambleRead::More => {}
            PreambleRead::Whole => return text.to_owned(),
        }
    }
    prefix
}

#[test]
fn title_follows_the_model_preamble_and_a_streamed_prefix_agrees() {
    for (text, format, expected) in SHAPES {
        let whole = page_title_from_preamble(text, *format);
        assert_eq!(whole.as_deref(), *expected, "whole file: {text:?}");
        let prefix = streamed(text, *format);
        assert_eq!(
            page_title_from_preamble(&prefix, *format),
            whole,
            "streamed prefix {prefix:?} of {text:?}"
        );
        let model_pre = match format {
            Format::Md => tine_text::doc::parse(text).pre_block,
            Format::Org => tine_text::org::parse_org(text).pre_block,
        };
        if expected.is_some() {
            assert!(
                model_pre.is_some(),
                "a title lives in the model preamble: {text:?}"
            );
        }
    }
}

#[test]
fn a_property_only_preamble_settles_at_the_first_bullet() {
    let text = "title:: Early\nalias:: e\n\n- first\n- second\n";
    let prefix = streamed(text, Format::Md);
    assert_eq!(prefix, "title:: Early\nalias:: e\n\n- first\n");
}

fn streamed_lines_and_title(text: &str, format: Format) -> (usize, Option<String>) {
    let total_lines = text.split_inclusive('\n').count();
    let mut prefix = String::new();
    for (idx, line) in text.split_inclusive('\n').enumerate() {
        prefix.push_str(line);
        match preamble_read(&prefix, format) {
            PreambleRead::Settled(title) => return (idx + 1, title),
            PreambleRead::More => {}
            PreambleRead::Whole => {
                return (total_lines, page_title_from_preamble(text, format));
            }
        }
    }
    (total_lines, page_title_from_preamble(&prefix, format))
}

#[test]
fn first_root_title_discovery_is_bounded_by_leading_property_lines() {
    let cases = [
        ("- title:: Foo\n", "- body\n", Some("Foo"), 2),
        ("- title:: Foo\n  tags:: bar\n", "- body\n", Some("Foo"), 3),
        ("- title:: Foo\n  tags:: bar\n", "  prose line\n", None, 3),
        ("- tags:: x\n", "- body\n", None, 2),
        (
            "- id:: 11111111-1111-4111-8111-111111111111\n",
            "- body\n",
            None,
            1,
        ),
        ("- \n", "- body\n", None, 1),
        ("-\n", "- body\n", None, 1),
        ("- title:: Foo\n\n", "- body\n", Some("Foo"), 3),
        ("- title:: Foo\n\n", "  prose line\n", None, 3),
        (
            "- title:: Foo\n  id:: 11111111-1111-4111-8111-111111111111\n",
            "- body\n",
            None,
            3,
        ),
        ("- title:: Foo\n", "  - child\n", Some("Foo"), 2),
    ];
    for (head, body_line, expected_title, max_lines) in cases {
        let small = format!("{head}{body_line}");
        let large = format!("{head}{}", body_line.repeat(10_000));
        let (small_lines, small_title) = streamed_lines_and_title(&small, Format::Md);
        let (large_lines, large_title) = streamed_lines_and_title(&large, Format::Md);
        assert_eq!(
            small_title,
            page_title_from_preamble(&small, Format::Md),
            "small title mismatch for {head:?}"
        );
        assert_eq!(
            large_title,
            page_title_from_preamble(&large, Format::Md),
            "large title mismatch for {head:?}"
        );
        assert_eq!(small_title.as_deref(), expected_title, "head={head:?}");
        assert_eq!(large_title.as_deref(), expected_title, "head={head:?}");
        assert_eq!(
            large_lines, small_lines,
            "10,000-line body read {large_lines} lines vs {small_lines} for 1-line body ({head:?})"
        );
        assert!(
            large_lines <= max_lines,
            "expected <= {max_lines} lines for {head:?}, read {large_lines}"
        );
    }
}

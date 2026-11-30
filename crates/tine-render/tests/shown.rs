//! The shown text's pieces: their joined text, their classes and their sources.

use tine_render::{callout_lead, shown, CalloutLead, Class, Kind, ShownOptions};
use tine_text::Format;

/// Each piece as (class, text, source bytes); generated pieces show `<g>`.
fn pieces(raw: &str, format: Format) -> Vec<(Class, String, String)> {
    shown(raw, format, ShownOptions::default())
        .pieces()
        .iter()
        .map(|p| {
            (
                p.class(),
                p.text().unwrap_or("<g>").to_string(),
                raw[p.source()].to_string(),
            )
        })
        .collect()
}

fn literal(raw: &str, format: Format) -> Vec<String> {
    let all = pieces(raw, format);
    all.into_iter()
        .filter(|p| p.0 == Class::Literal)
        .map(|p| p.1)
        .collect()
}

fn undrawn(raw: &str) -> Vec<String> {
    let all = pieces(raw, Format::Markdown);
    all.into_iter()
        .filter(|p| p.0 == Class::Undrawn)
        .map(|p| p.2)
        .collect()
}

#[test]
fn literal_pieces_are_their_source_bytes() {
    for (raw, format) in [
        (
            "plain **bold** `code` [[Page]] #tag [label](https://e.org/x)",
            Format::Markdown,
        ),
        ("a ~code~ [[Page][label]] <<target>> [fn:1]", Format::Org),
        (
            "p:: [label](https://e.org/x) and https://e.org/y\nbody",
            Format::Markdown,
        ),
        (
            "<div class=\"x\">hi <b>there</b><!-- no --></div>",
            Format::Markdown,
        ),
    ] {
        for (class, text, source) in pieces(raw, format) {
            if class == Class::Literal {
                assert_eq!(text, source, "{raw}");
            }
        }
    }
}

#[test]
fn a_page_ref_name_is_literal_and_its_brackets_are_markup() {
    let all = pieces("see [[Page]]", Format::Markdown);
    let texts: Vec<_> = all.iter().map(|p| (p.0, p.1.as_str())).collect();
    assert_eq!(
        texts,
        [
            (Class::Literal, "see "),
            (Class::Drawn, "[["),
            (Class::Literal, "Page"),
            (Class::Drawn, "]]")
        ]
    );
}

#[test]
fn text_the_window_does_not_draw_is_undrawn() {
    assert_eq!(undrawn("TODO [#A] task"), ["TODO", "[#A]"]);
    assert_eq!(
        undrawn("a {{query (and [[x]] y)}} b"),
        ["{{query (and [[x]] y)}}"]
    );
    assert_eq!(undrawn("> [!NOTE] Title\n> body"), ["[!NOTE] "]);
    assert_eq!(
        undrawn("x\nSCHEDULED: <2026-11-29 Sun>"),
        ["SCHEDULED: <2026-11-29 Sun>"]
    );
    assert_eq!(undrawn("a <b>hi</b> b"), ["<b>", "</b>"]);
    assert_eq!(
        undrawn("![alt](https://e.org/a.png)"),
        ["![", "alt", "](https://e.org/a.png)"]
    );
}

#[test]
fn a_property_value_keeps_its_label_literal_and_its_destination_drawn() {
    let all = pieces("text\nsrc:: [label](https://e.org/x)", Format::Markdown);
    assert!(all.contains(&(Class::Literal, "label".into(), "label".into())));
    assert!(all
        .iter()
        .any(|p| p.0 == Class::Drawn && p.1 == "](https://e.org/x)"));
    assert_eq!(
        literal("text\nsrc:: [[A page]]", Format::Markdown),
        ["text", "A page"]
    );
    let hidden = pieces(
        "text\nid:: 6571a0b2-0000-4000-8000-000000000000",
        Format::Markdown,
    );
    assert!(hidden.iter().all(|p| !p.2.contains("6571")));
}

#[test]
fn generated_pieces_carry_the_node_the_window_fills() {
    let text = shown(
        "ref ((6571a0b2-0000-4000-8000-000000000000)) $x$",
        Format::Markdown,
        ShownOptions::default(),
    );
    let kinds: Vec<_> = text
        .pieces()
        .iter()
        .filter(|p| p.generated().is_some())
        .map(|p| p.kind())
        .collect();
    assert_eq!(kinds, [Kind::BlockRef, Kind::Latex]);
    assert_eq!(literal("a\nb", Format::Markdown), ["a", "b"]);
}

#[test]
fn json_sources_are_utf16() {
    let json =
        shown("é [[Ünï]]", Format::Markdown, ShownOptions::default()).json_utf16("é [[Ünï]]");
    assert!(json.contains("\"s\":[4,7]"), "{json}");
}

#[test]
fn the_callout_lead_rule() {
    assert_eq!(
        callout_lead("[!NOTE] Title"),
        Some(CalloutLead {
            kind: 2..6,
            title: 8
        })
    );
    assert_eq!(
        callout_lead("[!tip]"),
        Some(CalloutLead {
            kind: 2..5,
            title: 6
        })
    );
    assert_eq!(
        callout_lead("[!NOTE]\u{a0} x"),
        Some(CalloutLead {
            kind: 2..6,
            title: 10
        })
    );
    assert_eq!(callout_lead("[!NOTE] a\nb"), None);
    assert_eq!(callout_lead("[!] x"), None);
    assert_eq!(callout_lead("[!NO TE] x"), None);
    assert_eq!(callout_lead("x [!NOTE]"), None);
}

#[test]
fn an_escaped_character_is_drawn_and_an_angle_email_is_literal() {
    let all = pieces("a \\*b\\* c", Format::Markdown);
    assert!(
        all.iter()
            .all(|p| p.0 != Class::Literal || !p.1.contains('*')),
        "{all:?}"
    );
    assert_eq!(
        literal("a <me@e.org> b", Format::Markdown),
        ["a ", "me@e.org", " b"]
    );
}

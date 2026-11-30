//! A pasted block's id and fold, and the rows paste removes, on the inputs
//! past reviews found (both formats).
use tine_outline::block_identity::{claim, paste};

const U: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const V: &str = "bbbbbbbb-0000-4000-8000-000000000002";

fn md(rows: &str) -> String {
    format!("T\n{rows}")
}
fn org(rows: &str) -> String {
    format!("T\n:PROPERTIES:\n{rows}\n:END:")
}
/// `raw` pasted against holders `held` (exact spellings, compared lower-cased).
fn pasted(raw: &str, is_org: bool, held: &[&str]) -> (String, Option<String>) {
    let out = paste(raw, is_org, &mut |id| {
        held.iter().any(|h| h.eq_ignore_ascii_case(id))
    });
    (out.raw, out.id)
}

#[test]
fn a_padded_id_is_held_only_by_its_own_spelling() {
    let padded = format!("\u{a0}\u{1a}{U}");
    for (raw, is_org) in [
        (md(&format!("id:: {padded}")), false),
        (org(&format!(":id: {padded}")), true),
    ] {
        assert_eq!(
            pasted(&raw, is_org, &[U]),
            (raw.clone(), Some(padded.clone()))
        );
        assert_eq!(pasted(&raw, is_org, &[&padded]).0, "T");
    }
    for gap in [" ", "  ", " \t", " \u{c}"] {
        assert_eq!(
            pasted(&md(&format!("id::{gap}\u{1a}{U}")), false, &[U]).0,
            "T",
            "{gap:?}"
        );
        assert_eq!(
            pasted(&org(&format!(":id:{gap}\u{1a}{U}")), true, &[U]).0,
            "T",
            "{gap:?}"
        );
    }
}

#[test]
fn invisible_edges_read_as_reopen_reads_them() {
    let nel = format!("\u{85}{U}");
    assert_eq!(
        claim(&md(&format!("id:: {nel}")), false).id.as_deref(),
        Some(nel.as_str())
    );
    assert_eq!(
        claim(&org(&format!(":id: {nel}")), true).id.as_deref(),
        Some(nel.as_str())
    );
    let bom = format!("\u{feff}\u{85}{U}");
    for (raw, is_org) in [
        (org(&format!(":id:{bom}")), true),
        (md(&format!("id:: {bom}")), false),
    ] {
        assert_eq!(pasted(&raw, is_org, &[U]), (raw.clone(), Some(bom.clone())));
    }
    assert!(!claim(&org(":collapsed:\u{feff}\u{85}true"), true).collapsed);
}

#[test]
fn rows_led_by_invisible_characters() {
    assert_eq!(pasted(&md(&format!("\u{1a}id:: {U}")), false, &[U]).0, "T");
    assert_eq!(pasted(&org(&format!("\u{1a}:id: {U}")), true, &[U]).0, "T");
    assert_eq!(pasted(&md(&format!("\u{85}id:: {U}")), false, &[U]).0, "T");
    let bom_led = md(&format!("\u{feff}id:: {U}"));
    assert_eq!(pasted(&bom_led, false, &[U]), (bom_led.clone(), None));
    assert_eq!(
        pasted(&md(&format!("\u{feff}\rid:: {U}")), false, &[U]).0,
        "T\n\u{feff}"
    );
}

#[test]
fn a_bare_cr_ends_a_line_as_reopen_reads_it() {
    let raw = md(&format!("id:: {U}\rid:: x"));
    assert_eq!(pasted(&raw, false, &["x"]), (raw.clone(), Some(U.into())));
    assert_eq!(pasted(&raw, false, &[U]), (md("id:: x"), Some("x".into())));
    let raw = org(&format!(":id: {U}\r:id: {V}"));
    assert_eq!(
        pasted(&raw, true, &[U]),
        (org(&format!(":id: {V}")), Some(V.into()))
    );
    // Line terminators are never rewritten.
    let crlf = format!("T\r\nid:: {U}\r\ncollapsed:: true\r\n");
    assert_eq!(pasted(&crlf, false, &[U]).0, "T\r\ncollapsed:: true\r\n");
    assert!(claim(&crlf, false).collapsed);
}

#[test]
fn a_drawer_frame_goes_only_when_both_lines_are_exact() {
    assert_eq!(pasted(&org(&format!(":id: {U}")), true, &[U]).0, "T");
    let spaced = format!("T\n :PROPERTIES:\n:id: {U}\n:END:\t\nbody");
    assert_eq!(claim(&spaced, true).id.as_deref(), Some(U));
    assert_eq!(pasted(&spaced, true, &[U]).0, "T\nbody");
    let junk = format!("T\n:PROPERTIES:\n:id: {U}\n:END: junk");
    assert_eq!(pasted(&junk, true, &[U]).0, "T\n:PROPERTIES:\n:END: junk");
    // Frame names are exact in case: a lower-case frame stays, empty.
    let lower = format!("T\n:properties:\n:id: {U}\n:END:");
    assert_eq!(pasted(&lower, true, &[U]).0, "T\n:properties:\n:END:");
    // A Markdown block carrying an Org drawer.
    assert_eq!(pasted(&org(&format!(":id: {U}")), false, &[U]).0, "T");
    // Other entries keep the drawer.
    assert_eq!(
        pasted(&org(&format!(":id: {U}\n:a: b")), true, &[U]).0,
        org(":a: b")
    );
}

#[test]
fn each_removal_is_read_again() {
    // R1: `#+id:` is a property only after a `::` row; once that row goes it is body text.
    let raw = md(&format!("id:: {V}\n#+id: {U}"));
    assert_eq!(
        pasted(&raw, false, &[U, V]),
        (md(&format!("#+id: {U}")), None)
    );
    // R2: the next row loses its byte-order-mark lead once the first row goes.
    let untitled = format!("\nid:: {V}\n\u{feff}id:: {U}");
    assert_eq!(pasted(&untitled, false, &[U, V]), (String::new(), None));
    // A second id row stays when only the first is held, and the block claims it.
    let two = md(&format!("id:: {U}\nid:: {V}"));
    assert_eq!(
        pasted(&two, false, &[U]),
        (md(&format!("id:: {V}")), Some(V.into()))
    );
    let out = paste(&two, false, &mut |_| true);
    assert_eq!(
        (out.raw.as_str(), out.claims),
        ("T", vec![U.to_string(), V.to_string()])
    );
}

#[test]
fn empty_ids_claim_nothing_and_are_kept() {
    for raw in [
        md("id::"),
        md("id::\u{1a}"),
        md(&format!("id::\nid:: {U}")),
        org(":id:"),
    ] {
        let is_org = raw.contains(":PROPERTIES:");
        assert_eq!(
            pasted(&raw, is_org, &[U, "", "\u{1a}"]),
            (raw.clone(), None),
            "{raw:?}"
        );
    }
}

#[test]
fn folds_read_as_reopen_reads_them() {
    let fold = |rows: &str| claim(&md(rows), false).collapsed;
    assert!(fold("collapsed:: true"));
    assert!(fold("collapsed:: \u{1a}true"));
    assert!(!fold("collapsed:: \u{a0}\u{1a}true"));
    assert!(!fold("collapsed:: \u{85}true"));
    assert!(!fold("collapsed:: TRUE"));
    assert!(!fold("collapsed:: false\ncollapsed:: true"));
    assert!(!fold("> Q\n\u{a0}collapsed:: true"));
    assert!(!fold("k:: v\n#+collapsed: \u{feff}true"));
    assert!(fold("k:: v\n#+collapsed: true"));
    assert!(fold("\u{1a}collapsed:: true"));
    assert!(claim(&md("collapsed:: true\rcollapsed:: false"), false).collapsed);
    assert!(claim(&org(":collapsed: true"), true).collapsed);
}

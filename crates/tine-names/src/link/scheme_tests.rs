//! The bound: every answer depends only on the first [`ROUTE_PREFIX_BYTES`]
//! bytes, so a caller may pass just that prefix; and on every input decided
//! within the bound the answers are the unbounded rule's (kept here, as the
//! reference only).

use super::*;

const TABLE: &str = include_str!("../../../../fixtures/local-target-cases.json");

/// The longest prefix of at most the bound that ends on a character boundary
/// (what a caller slicing UTF-16 units hands over is at least this).
fn prefix(s: &str) -> &str {
    let mut end = s.len().min(ROUTE_PREFIX_BYTES);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// The unbounded rule as it stood before the bound (reference only).
fn reference_prefix(dest: &str, compact: bool) -> Option<String> {
    let mut name = String::new();
    for &c in dest.as_bytes() {
        if c <= b' ' && (compact || name.is_empty() || matches!(c, b'\t' | b'\n' | b'\r')) {
            continue;
        }
        if c == b':' && !name.is_empty() {
            return Some(if name.len() == 1 { String::new() } else { name });
        }
        let valid = if name.is_empty() {
            c.is_ascii_alphabetic()
        } else {
            c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-')
        };
        if !valid {
            return None;
        }
        name.push(c.to_ascii_lowercase() as char);
    }
    None
}

fn reference_route(dest: &str) -> SchemeRoute {
    let Some(scheme) = reference_prefix(dest, false) else {
        return match reference_prefix(dest, true) {
            Some(s) if refused_scheme(&s) => SchemeRoute::Drop,
            _ if is_ambiguous_drive(dest) => SchemeRoute::Drop,
            _ => SchemeRoute::Relative,
        };
    };
    match scheme.as_str() {
        "" if is_ambiguous_drive(dest) => SchemeRoute::Drop,
        "" => SchemeRoute::Drive,
        s if refused_scheme(s) => SchemeRoute::Drop,
        "http" | "https" => SchemeRoute::Web,
        "mailto" => SchemeRoute::Mail,
        "file"
            if tine_text::editor_text::js_trim(dest)
                .get(..5)
                .is_some_and(|p| p.eq_ignore_ascii_case("file:")) =>
        {
            if is_ambiguous_drive(dest) {
                SchemeRoute::Drop
            } else {
                SchemeRoute::File
            }
        }
        "file" if is_ambiguous_drive(dest) => SchemeRoute::Drop,
        _ => SchemeRoute::Defer(scheme),
    }
}

fn reference_preview(dest: &str) -> PreviewResource {
    if is_ambiguous_drive(dest) {
        return PreviewResource::Drop;
    }
    match reference_prefix(dest, true).as_deref() {
        None | Some("") | Some("file") => PreviewResource::LocalCandidate,
        Some("http" | "https" | "data") => PreviewResource::Browser,
        Some(_) => PreviewResource::Drop,
    }
}

/// Every destination string the table holds, raw from its sources too.
fn table_inputs() -> Vec<String> {
    let table: serde_json::Value = serde_json::from_str(TABLE).unwrap();
    let mut out = Vec::new();
    for row in table["rows"].as_array().unwrap() {
        if let Some(dest) = row.get("dest").and_then(|d| d.as_str()) {
            out.push(dest.to_owned());
        }
        let source = row["source"].as_str().unwrap();
        out.push(source.to_owned());
        for (open, close) in [("](", ')'), ("[[", ']'), ("<", '>')] {
            if let Some(at) = source.find(open) {
                let rest = &source[at + open.len()..];
                out.push(rest[..rest.find(close).unwrap_or(rest.len())].to_owned());
            }
        }
    }
    out
}

fn generated_inputs() -> Vec<String> {
    let b = ROUTE_PREFIX_BYTES;
    let mut out = Vec::new();
    for n in [
        0,
        1,
        7,
        b - 12,
        b - 11,
        b - 10,
        b - 2,
        b - 1,
        b,
        b + 1,
        2 * b,
        20_000,
    ] {
        let a = "a".repeat(n);
        let sp = " ".repeat(n);
        let tabs = "\t\n".repeat(n / 2);
        out.extend([
            format!("https://example.test/x?q={a}"),
            format!("data:image/png;base64,{a}"),
            format!("docs/a b.pdf?{a}"),
            format!("{sp}https://example.test/"),
            format!("{sp}javascript:alert(1)"),
            format!("{tabs}javascript:alert(1)"),
            format!("java{sp}script:alert(1)"),
            format!("j{tabs}ava\u{1}script:x"),
            format!("{sp}file:/x"),
            format!("{sp}C:/x"),
            format!("{a}:x"),
            format!("{a}"),
            format!("x{a}.png"),
            format!("zotero://select/{a}"),
            format!("{sp}"),
            format!("{}é", "a".repeat(n)),
            format!("{}é:x", "a".repeat(n)),
            format!("é{a}"),
            format!("\u{a0}{sp}file:x"),
        ]);
    }
    out
}

#[test]
fn every_answer_reads_only_the_bounded_prefix() {
    let inputs: Vec<String> = table_inputs()
        .into_iter()
        .chain(generated_inputs())
        .collect();
    assert!(inputs.len() > 400);
    for s in &inputs {
        let p = prefix(s);
        assert_eq!(scheme_route(s), scheme_route(p), "{s:.80?}");
        assert_eq!(anchor_route_code(s), anchor_route_code(p), "{s:.80?}");
        assert_eq!(preview_resource(s), preview_resource(p), "{s:.80?}");
        assert_eq!(
            preview_resource(s) as u32,
            preview_resource(p) as u32,
            "{s:.80?}"
        );
        assert_eq!(link_scheme(s), link_scheme(p), "{s:.80?}");
    }
}

/// The bound changes no answer the rule decides within it, and refuses the
/// rest (a scheme or leading whitespace running past the bound).
#[test]
fn the_bound_keeps_every_decided_answer() {
    for s in table_inputs().iter().chain(&generated_inputs()) {
        let route = scheme_route(s);
        let preview = preview_resource(s);
        let undecided = s.len() >= ROUTE_PREFIX_BYTES
            && route == SchemeRoute::Drop
            && reference_route(s) != SchemeRoute::Drop;
        if !undecided {
            assert_eq!(route, reference_route(s), "{s:.80?}");
        }
        if !(s.len() >= ROUTE_PREFIX_BYTES && preview == PreviewResource::Drop) {
            assert_eq!(preview, reference_preview(s), "{s:.80?}");
        }
    }
    // Every table destination is decided within the bound.
    for s in table_inputs() {
        assert_eq!(scheme_route(&s), reference_route(&s), "{s}");
        assert_eq!(preview_resource(&s), reference_preview(&s), "{s}");
    }
    // Undecided within the bound: refused, never opened or loaded.
    let hidden = format!("{}javascript:alert(1)", " ".repeat(ROUTE_PREFIX_BYTES));
    assert_eq!(scheme_route(&hidden), SchemeRoute::Drop);
    assert_eq!(preview_resource(&hidden), PreviewResource::Drop);
    let long = format!("{}:x", "a".repeat(ROUTE_PREFIX_BYTES));
    assert_eq!(scheme_route(&long), SchemeRoute::Drop);
    // Long tails after a decided prefix keep their answer.
    let query = format!("https://e.test/?{}", "a".repeat(20_000));
    assert_eq!(scheme_route(&query), SchemeRoute::Web);
}

#[test]
fn codes_name_the_routes_in_order() {
    let routes = [
        ("docs/a.png", SchemeRoute::Relative),
        ("https://x", SchemeRoute::Web),
        ("mailto:a@b", SchemeRoute::Mail),
        ("file:/x", SchemeRoute::File),
        ("C:/x", SchemeRoute::Drive),
        ("zotero://x", SchemeRoute::Defer("zotero".into())),
        ("javascript:x", SchemeRoute::Drop),
    ];
    for (code, (dest, want)) in routes.into_iter().enumerate() {
        assert_eq!(scheme_route(dest), want);
        assert_eq!(anchor_route_code(dest), code as u32, "{dest}");
    }
    for (code, dest) in ["docs/a.png", "https://x", "tel:1"].into_iter().enumerate() {
        assert_eq!(preview_resource(dest) as u32, code as u32, "{dest}");
    }
}

#[test]
fn every_refused_name_is_told_apart() {
    for name in REFUSED_SCHEMES {
        assert!(name.len() <= LONGEST_KNOWN, "{name}");
        assert_eq!(scheme_route(&format!("{name}:x")), SchemeRoute::Drop);
    }
}

#[test]
fn membership_reads_the_list_not_its_text() {
    // The list's own key name, and other JSON text, is no scheme name.
    for name in ["refused", "", "\"", "[", "javascript\""] {
        assert!(!refused_scheme(name), "{name:?} is not refused");
    }
    let table: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../src-tauri/external-link-schemes.json"
    ))
    .unwrap();
    for name in table["refused"].as_array().unwrap() {
        assert!(refused_scheme(name.as_str().unwrap()));
    }
    // A link to a custom scheme named like the key still asks for consent.
    assert!(matches!(scheme_route("refused://item"), SchemeRoute::Defer(s) if s == "refused"));
}

/// The static partition, pinned by hand rather than read back from the
/// generated lists: web and contact are linkable, `data:` only reaches the
/// raw-HTML sanitizer; the three are disjoint and their union is what it gets.
#[test]
fn static_scheme_partition_is_the_checked_in_one() {
    assert_eq!(WEB, ["https", "http"]);
    assert_eq!(CONTACT, ["mailto", "tel"]);
    assert_eq!(RAW_ONLY, ["data"]);
    let union = html_schemes();
    assert_eq!(
        union,
        ["https", "http", "mailto", "tel", "data"]
            .into_iter()
            .collect()
    );
    let listed = WEB.len() + CONTACT.len() + RAW_ONLY.len();
    assert_eq!(union.len(), listed, "the groups overlap");
    let policy: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../fixtures/html-sanitize-policy.json"
    ))
    .unwrap();
    assert!(policy.get("native").is_none());
    assert!(policy.get("browser").is_none());
    assert!(policy["export"].get("denyDataTagAttributes").is_none());
    assert!(policy["schemes"].is_object());
}

/// Golden answers of the static export rule: (input, anchor, media), where
/// `None` refuses and `Some` is the exact borrowed text emitted.
#[test]
fn export_url_golden_answers() {
    let padded = " https://ok.test ";
    let cases: &[(&str, Option<&str>, Option<&str>)] = &[
        // Relative paths and fragments, colons after the first `/ ? #`.
        ("#part", Some("#part"), Some("#part")),
        ("/a", Some("/a"), Some("/a")),
        (
            "../assets/x.png",
            Some("../assets/x.png"),
            Some("../assets/x.png"),
        ),
        ("docs/a:b", Some("docs/a:b"), Some("docs/a:b")),
        ("?q=a:b", Some("?q=a:b"), Some("?q=a:b")),
        ("foo%3Abar", Some("foo%3Abar"), Some("foo%3Abar")),
        ("a%3Ab", None, None),
        ("C%3Adocs/note.txt", None, None),
        ("/C:docs/note.txt", None, None),
        ("%2FC:docs/note.txt", None, None),
        ("//C:docs/note.txt", None, None),
        ("\\C:docs\\note.txt", None, None),
        (
            "assets/x%ZZ.png",
            Some("assets/x%ZZ.png"),
            Some("assets/x%ZZ.png"),
        ),
        // Web schemes in any ASCII case, with or without a host.
        (
            "https://ok.test/a?b=1&x=2",
            Some("https://ok.test/a?b=1&x=2"),
            Some("https://ok.test/a?b=1&x=2"),
        ),
        (
            "HTTPS://ok.test",
            Some("HTTPS://ok.test"),
            Some("HTTPS://ok.test"),
        ),
        (padded, Some("https://ok.test"), Some("https://ok.test")),
        ("https:#part", Some("https:#part"), Some("https:#part")),
        ("http:", Some("http:"), Some("http:")),
        ("http://[", Some("http://["), Some("http://[")),
        // Contact schemes link but are never media.
        ("mailto:a@b.c", Some("mailto:a@b.c"), None),
        ("MAILTO:x", Some("MAILTO:x"), None),
        ("tel:123", Some("tel:123"), None),
        ("TeL:42", Some("TeL:42"), None),
        ("\u{85}tel:123\u{85}", Some("tel:123"), None),
        // Empty, network paths, backslashes and ASCII controls.
        ("", None, None),
        ("   ", None, None),
        ("//host/x", None, None),
        (" //host", None, None),
        ("a\\b", None, None),
        ("/\\host", None, None),
        ("\u{0}x", None, None),
        ("a\u{7f}b", None, None),
        ("h\tttps://ok.test", None, None),
        ("\u{feff}tel:123", None, None),
        // Malformed or empty names and every other scheme.
        (":x", None, None),
        ("1:x", None, None),
        ("a b:c", None, None),
        ("a:b", None, None),
        ("C:/docs/a.pdf", None, None),
        ("https :x", None, None),
        ("sms:1", None, None),
        ("ftp://host/x", None, None),
        ("file:///tmp/x", None, None),
        ("tine:foo", None, None),
        ("data:image/png;base64,QQ==", None, None),
        ("javascript:x", None, None),
        ("vbscript:x", None, None),
        ("httpss:x", None, None),
        ("mail:x", None, None),
    ];
    for &(input, anchor, media) in cases {
        let read = ExportUrl::read(input);
        assert_eq!(read.as_ref().map(|u| u.url), anchor, "anchor {input:?}");
        assert_eq!(read.and_then(ExportUrl::media), media, "media {input:?}");
    }
    // The answer borrows the caller's text: no copy, no case change.
    let got = ExportUrl::read(padded).and_then(ExportUrl::media).unwrap();
    assert!(std::ptr::eq(got.as_ptr(), padded[1..].as_ptr()));
    // The whole string is read: a control byte past the interactive bound
    // still refuses, and a long relative path is still a path.
    let long = "a".repeat(4096);
    assert!(ExportUrl::read(&long).is_some());
    assert!(ExportUrl::read(&format!("{long}\u{1}")).is_none());
}

#[test]
fn web_prefix_media_and_browser_handoff_policies() {
    assert!(has_web_url_prefix("https://example.org"));
    assert!(has_web_url_prefix("HTTP://example.org"));
    assert!(!has_web_url_prefix(" http://example.org"));
    assert!(!has_web_url_prefix("https:foo"));

    assert!(media_http_allowed("https://youtu.be/abc", "https:", true));
    assert!(!media_http_allowed("https://", "https:", false));
    assert!(!media_http_allowed(
        "javascript:alert(1)",
        "javascript:",
        false
    ));

    assert!(browser_handoff("https://example.org", None, false, None, true).is_ok());
    assert!(browser_handoff("mailto:a@example.org", None, false, None, true).is_ok());
    assert!(browser_handoff("zotero://open/1", None, false, None, true).is_err());
    assert!(browser_handoff("zotero://open/1", Some("ZOTERO"), false, None, true).is_ok());
    assert!(browser_handoff("zotero://open/1", Some("obsidian"), false, None, true).is_err());
    assert!(browser_handoff("file:///tmp/a.pdf", Some("file"), false, None, true).is_err());
    assert!(browser_handoff("tine://graph", Some("tine"), false, None, true).is_err());
    assert!(browser_handoff("javascript:void(0)", Some("javascript"), false, None, true).is_err());
    assert!(browser_handoff(
        "#fragment",
        None,
        true,
        Some("https://reader.example/site/#fragment"),
        true
    )
    .is_ok());
    assert!(browser_handoff(
        "//host.example/a",
        None,
        false,
        Some("https://host.example/a"),
        true
    )
    .is_ok());
}

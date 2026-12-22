//! Raw-HTML sanitizer for the static-HTML export.
//!
//! Both engines (browser DOMPurify, static-export ammonia) read the one policy
//! table in `fixtures/html-sanitize-policy.json` (I-12, D-20261218-SAN): shared
//! tags, per-tag attributes, colour-only style properties, and URL schemes, plus
//! `export` fields (`linkRel`, `denyDataAttributes`) for static publication, and
//! `export.snippet`, the wider list for an `@@html: ...@@` snippet, which keeps
//! everything but scripts ([`sanitize`], D-20261222-XHT).
//! Media tags (`audio`/`video`/`source`) follow OG 6e7afa8eb's raw-HTML DOMPurify path
//! (src/main/frontend/security.cljs:5-11, components/block.cljs:3258-3261); keep the set
//! bounded to media, never iframe/object/embed. `autoplay` stays absent.
//! `style` keeps only colour declarations (`color_only_style`, which the app
//! calls through wasm as the batched `color_only_styles`), so an export shows
//! the colours the app shows and nothing that positions, hides or fetches.
//! Its schemes are `link_scheme`'s shared partition, and every kept `href`
//! obeys `link_scheme::ExportUrl`, the rule export applies to Markdown links.

use ammonia::Builder;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use tine_text::editor_text::{is_js_whitespace, js_trim};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportPolicy {
    link_rel: String,
    deny_data_attributes: Vec<String>,
    snippet: Kept,
}
/// What one kind of HTML keeps: the policy's top level for HTML typed in a
/// note (and Hiccup), `export.snippet` for an `@@html: ...@@` snippet.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    tags: Vec<String>,
    generic_attributes: Vec<String>,
    #[serde(default)]
    generic_attribute_prefixes: Vec<String>,
    tag_attributes: HashMap<String, Vec<String>>,
    /// `style` stays as written instead of colour declarations only.
    #[serde(default)]
    any_style: bool,
}
#[derive(Deserialize)]
struct Policy {
    #[serde(flatten)]
    typed: Kept,
    export: ExportPolicy,
}
const POLICY_JSON: &str = include_str!("../../../fixtures/html-sanitize-policy.json");
fn policy() -> &'static Policy {
    static POLICY: OnceLock<Policy> = OnceLock::new();
    POLICY.get_or_init(|| {
        serde_json::from_str(POLICY_JSON).expect("checked-in HTML sanitizer policy")
    })
}
// The policy's `styleProperties` as `STYLE_PROPERTIES`, compiled in
// (`build.rs`) so the app's wasm build carries neither the policy JSON nor a
// reader for it.
include!(concat!(env!("OUT_DIR"), "/style_properties.rs"));

/// JavaScript's `\s` as a regex class body: ECMAScript's WhiteSpace and
/// LineTerminator code points (ECMA-262 §12.2, §12.3), the set
/// `editor_text::is_js_whitespace` answers and `String.prototype.trim` strips (U+FEFF in,
/// U+0085 out). The app's colour rule was written in JavaScript; Rust's
/// `str::trim` and regex `\s` use Unicode White_Space, which differs on both.
/// A test checks this class against that set for every char; the rule itself
/// asks `is_js_whitespace` / `js_trim`.
#[cfg(test)]
/// A test checks this class against that set for every char.
const ECMASCRIPT_WHITESPACE_CLASS: &str =
    r"\t\n\x0B\x0C\r \xA0\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

/// The colour functions a literal may use, matched ASCII-case-insensitively.
const COLOR_FUNCTIONS: &[&str] = &[
    "rgb", "rgba", "hsl", "hsla", "hwb", "lab", "lch", "oklab", "oklch",
];
/// Words a colour function's body may not contain (ASCII case folded): a nested call.
const COLOR_FUNCTION_BANNED: &[&str] = &[
    "var", "calc", "url", "env", "attr", "image", "min", "max", "clamp",
];

/// Whether `v` is one closed colour literal: the JavaScript pattern
/// `/^(?:#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})|[a-z]{3,30}|(?:rgb|…|oklch)\(\s*[-+0-9a-z.%/,\s]{1,80}\))$/i`
/// matched directly, in one pass over `v`. (The browser build's `regex` has no
/// lazy DFA, so this pattern's 80-fold Unicode class ran on the slow engine,
/// about 5 µs a value.) A function body is the text between the name's `(` and
/// the closing `)` ending `v`; `\s*` then 1-80 body characters, where `\s` is
/// itself a body character, holds exactly when the body is non-empty, all body
/// characters, and at most 80 of them follow its leading whitespace.
fn is_color_literal(v: &str) -> bool {
    let bytes = v.as_bytes();
    if let Some(hex) = v.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    if bytes.iter().all(u8::is_ascii_alphabetic) {
        return (3..=30).contains(&bytes.len());
    }
    let Some(open) = v.find('(') else {
        return false;
    };
    let Some(body) = v[open + 1..].strip_suffix(')') else {
        return false;
    };
    if !COLOR_FUNCTIONS
        .iter()
        .any(|name| v[..open].eq_ignore_ascii_case(name))
    {
        return false;
    }
    let is_space = is_js_whitespace;
    let is_body = |c: char| c.is_ascii_alphanumeric() || "-+.%/,".contains(c) || is_space(c);
    let leading = body.chars().take_while(|&c| is_space(c)).count();
    let mut total = 0usize;
    for c in body.chars() {
        if !is_body(c) {
            return false;
        }
        total += 1;
    }
    total >= 1 && total - leading <= 80
}

/// The colour declarations of a `style` value, serialized `prop: value; …`;
/// "" if none, the one rule for both the app (through the wasm export
/// `color_only_styles`) and export: the property must be one of the policy's
/// `styleProperties`, and the value one closed colour literal (no
/// url(), var(), calc(), image-set() or `!important`).
///
/// Every step reproduces the app's former JavaScript rule (`colorOnlyStyle`,
/// kept as the oracle in `src/render/htmlSanitize.test.tsx`): split on `;`,
/// split at the first `:`, ECMAScript trim, Unicode lowercase of the property
/// (`toLowerCase`), and patterns that match like a JavaScript regex without
/// the `u` flag: `\s` is the ECMAScript set and `i` folds ASCII letters only
/// (`[a-zA-Z]`, `(?i-u)`; Rust's Unicode folding would let `ſ` and the Kelvin
/// sign match `s` and `k`).
pub(crate) fn color_only_style(value: &str) -> String {
    let mut kept = String::new();
    push_color_only_style(value, &mut kept);
    kept
}

/// [`color_only_style`] appended to `out`, with no allocation of its own (the
/// batch calls it once per value).
fn push_color_only_style(value: &str, out: &mut String) {
    let start = out.len();
    for declaration in value.split(';') {
        let Some((property, v)) = declaration.split_once(':') else {
            continue;
        };
        let property = js_trim(property);
        // `toLowerCase`: for ASCII text, ASCII lowercase, without a copy.
        let matched = if property.is_ascii() {
            STYLE_PROPERTIES.iter().find(|p| {
                p.bytes()
                    .eq(property.bytes().map(|b| b.to_ascii_lowercase()))
            })
        } else {
            let lower = property.to_lowercase();
            STYLE_PROPERTIES.iter().find(|p| **p == lower)
        };
        let v = js_trim(v);
        let Some(property) = matched.filter(|_| is_color_literal(v)) else {
            continue;
        };
        // A function body may contain letters (`from`, `none`) but never a nested call.
        if v.find('(').is_some_and(|open| {
            let body = v[open..].as_bytes();
            COLOR_FUNCTION_BANNED.iter().any(|word| {
                body.windows(word.len())
                    .any(|w| w.eq_ignore_ascii_case(word.as_bytes()))
            })
        }) {
            continue;
        }
        if out.len() > start {
            out.push_str("; ");
        }
        out.push_str(property);
        out.push_str(": ");
        out.push_str(v);
    }
}

/// `color_only_style` for many values in one call, so the app crosses into
/// wasm once per sanitized fragment rather than once per `[style]` element.
/// `values` is every value concatenated and `lengths[i]` the length of value
/// `i` in UTF-16 code units (JavaScript's `length`): lengths, not a separator,
/// so no attribute value can shift a boundary. Returns the kept declarations
/// concatenated and their UTF-16 lengths, in input order. O(total bytes).
///
/// A JavaScript caller's values reach Rust as one UTF-8 string, where a lone
/// high surrogate ending one value and a lone low surrogate starting the next
/// become one character. Encoded alone, each half would be U+FFFD, so a
/// character straddling a boundary is read as U+FFFD on both sides: each value
/// gets the answer it gets through `color_only_style`. Lengths that overrun the
/// text read the missing part as empty (no panic: a panic aborts the instance).
pub fn color_only_styles(values: &str, lengths: &[u32]) -> (String, Vec<u32>) {
    let bytes = values.as_bytes();
    let mut kept = String::with_capacity(values.len() / 2);
    let mut kept_lengths = Vec::with_capacity(lengths.len());
    let mut pos = 0usize;
    // The second half of a character that straddled the previous boundary,
    // owed to the next non-empty value (a character has at most two units).
    let mut carry = false;
    for &length in lengths {
        let mut remaining = length as usize;
        let head = carry && remaining > 0;
        if head {
            remaining -= 1;
            carry = false;
        }
        let start = pos;
        let mut straddle = false;
        while remaining > 0 && pos < bytes.len() {
            // ASCII is one unit a byte: take a whole run at once.
            let run = remaining.min(bytes.len() - pos);
            if bytes[pos..pos + run].is_ascii() {
                pos += run;
                remaining -= run;
                continue;
            }
            let (width, units) = match bytes[pos] {
                0x00..=0x7F => (1, 1),
                0xC0..=0xDF => (2, 1),
                0xE0..=0xEF => (3, 1),
                _ => (4, 2),
            };
            pos += width;
            if units > remaining {
                straddle = true;
                carry = true;
                break;
            }
            remaining -= units;
        }
        let end = if straddle { pos - 4 } else { pos };
        let before = kept.len();
        if head || straddle {
            let mut value = String::new();
            if head {
                value.push('\u{FFFD}');
            }
            value.push_str(&values[start..end]);
            if straddle {
                value.push('\u{FFFD}');
            }
            push_color_only_style(&value, &mut kept);
        } else {
            push_color_only_style(&values[start..end], &mut kept);
        }
        let added = &kept[before..];
        let units = if added.is_ascii() {
            added.len()
        } else {
            added.encode_utf16().count()
        };
        kept_lengths.push(units as u32);
    }
    (kept, kept_lengths)
}

/// Whether `value` parses as a `data:` URL under WHATWG leading-control/space
/// stripping and ASCII tab/LF/CR removal (matching ammonia's `Url::parse`).
fn is_data_url(value: &str) -> bool {
    let mut bytes = value
        .trim_start_matches(|c: char| c.is_ascii_control() || c == ' ')
        .bytes()
        .filter(|&b| !matches!(b, b'\t' | b'\n' | b'\r'));
    b"data:"
        .iter()
        .all(|&want| bytes.next().is_some_and(|b| b.to_ascii_lowercase() == want))
}

/// Sanitize HTML typed in a note, or transcribed Hiccup, to the shared
/// allowlist. Event handlers, `<iframe>`/`<script>`, and `javascript:` URIs are
/// stripped; `style` keeps only colour declarations; `href`/`src` are limited
/// to safe schemes. With `snippet`, a block's HTML that holds export snippets:
/// everything stays but scripts, event handlers and script links
/// (D-20261222-XHT). Which site a kept `<iframe>` may load is the published
/// page's own `frame-src`; print loads none.
pub fn sanitize(html: &str, snippet: bool) -> String {
    let export = &policy().export;
    let kept = if snippet {
        &export.snippet
    } else {
        &policy().typed
    };
    let set = |names: &'static [String]| names.iter().map(String::as_str).collect::<HashSet<_>>();
    let mut generic = set(&kept.generic_attributes);
    generic.insert("style");
    let tag_attrs = kept
        .tag_attributes
        .iter()
        .map(|(tag, attrs)| (tag.as_str(), set(attrs)))
        .collect();
    Builder::default()
        // ammonia drops `<style>` with its text unless the list keeps the tag.
        .rm_clean_content_tags(set(&kept.tags))
        .tags(set(&kept.tags))
        .generic_attributes(generic)
        .generic_attribute_prefixes(set(&kept.generic_attribute_prefixes))
        .tag_attributes(tag_attrs)
        .url_schemes(crate::link::html_schemes())
        .attribute_filter(|element, attribute, value| {
            if attribute == "style" && !kept.any_style {
                let color = color_only_style(value);
                return (!color.is_empty()).then(|| color.into());
            }
            // A drawing reuses its own shapes, never an outside file's.
            if element == "use" && attribute == "href" && !value.starts_with('#') {
                return None;
            }
            // A link keeps its destination only under the export's link rule; an
            // anchor that fails keeps its text, as a Markdown link does. An SVG
            // picture's `href` is a source; ammonia reads no URL in the other two.
            if attribute == "href" && element != "image"
                || matches!(attribute, "background" | "cite")
            {
                return crate::link::ExportUrl::read(value).map(|_| value.into());
            }
            // DOMPurify permits data: only in media-tag data-URI attributes
            // (src); `href` already returned through `ExportUrl::read` above, so
            // mirror the `poster` exclusion here. A frame would run its document.
            let deny =
                element == "iframe" || export.deny_data_attributes.iter().any(|a| a == attribute);
            if deny && is_data_url(value) {
                None
            } else {
                Some(value.into())
            }
        })
        .link_rel(Some(&export.link_rel))
        .clean(html)
        .to_string()
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    fn sanitize(html: &str) -> String {
        super::sanitize(html, false)
    }
    fn sanitize_snippet(html: &str) -> String {
        super::sanitize(html, true)
    }

    /// The colour rule's `\s` class is the outline's one JavaScript
    /// whitespace set, for every char.
    #[test]
    fn whitespace_class_is_the_js_whitespace_set() {
        let class = regex::Regex::new(&format!("^[{}]$", super::ECMASCRIPT_WHITESPACE_CLASS))
            .expect("class");
        let mut buf = [0u8; 4];
        let differ: Vec<u32> = (0..=0x10FFFFu32)
            .filter_map(char::from_u32)
            .filter(|&c| {
                class.is_match(c.encode_utf8(&mut buf))
                    != tine_text::editor_text::is_js_whitespace(c)
            })
            .map(u32::from)
            .collect();
        assert!(differ.is_empty(), "class and set differ at {differ:X?}");
    }

    #[derive(Deserialize)]
    struct Case {
        name: String,
        input: String,
        #[serde(rename = "mustContain")]
        must_contain: Vec<String>,
        #[serde(rename = "mustNotContain")]
        must_not_contain: Vec<String>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Cases {
        cases: Vec<Case>,
        snippet_cases: Vec<Case>,
    }

    // `cases` are the ones the TS/DOMPurify side runs, so the two render surfaces
    // enforce the same policy; `snippetCases` are the export's own.
    #[test]
    fn contract_fixtures() {
        let raw = include_str!("../../../fixtures/html-sanitize-cases.json");
        let parsed: Cases = serde_json::from_str(raw).expect("fixtures parse");
        let typed = parsed.cases.iter().map(|c| (c, sanitize(&c.input)));
        let snippets = parsed.snippet_cases.iter();
        for (c, out) in typed.chain(snippets.map(|c| (c, sanitize_snippet(&c.input)))) {
            for needle in &c.must_contain {
                assert!(
                    out.contains(needle.as_str()),
                    "[{}] expected output to contain {needle:?}, got {out:?}",
                    c.name
                );
            }
            for needle in &c.must_not_contain {
                assert!(
                    !out.contains(needle.as_str()),
                    "[{}] expected output NOT to contain {needle:?}, got {out:?}",
                    c.name
                );
            }
        }
    }

    /// Every tag and attribute the snippet list names comes out again, so the
    /// policy lists nothing the parser's spelling or ammonia's own tables drop.
    #[test]
    fn every_name_in_the_snippet_list_survives() {
        let kept = &super::policy().export.snippet;
        let around = [
            ("", ""),
            ("<svg>", "</svg>"),
            ("<math>", "</math>"),
            ("<table>", "</table>"),
            ("<table><tr>", "</tr></table>"),
            ("<table><colgroup>", "</colgroup></table>"),
        ];
        for tag in &kept.tags {
            let survives = around.iter().any(|(open, close)| {
                // An animation element stays only when what it animates may.
                let element = format!("<{tag} attributeName=\"transform\" values=\"0\"></{tag}>");
                sanitize_snippet(&format!("{open}{element}{close}")).contains(&format!("<{tag}"))
            });
            assert!(survives, "<{tag}>");
        }
        for attribute in &kept.generic_attributes {
            let survives = ["p", "svg", "math"].iter().any(|tag| {
                sanitize_snippet(&format!("<{tag} {attribute}=\"1\">x</{tag}>"))
                    .contains(&format!(" {attribute}=\"1\""))
            });
            assert!(survives, "{attribute}");
        }
        for never in [
            "script", "select", "template", "base", "meta", "link", "object", "embed",
        ] {
            assert!(!kept.tags.iter().any(|tag| tag == never), "<{never}>");
        }
    }

    #[test]
    fn native_media_policy_matches_the_live_renderer() {
        let out = sanitize(
            r#"<audio controls loop muted preload="metadata" src="https://media.example/audio.ogg">
                 <source src="https://media.example/audio.opus" type="audio/ogg">
               </audio>
               <video controls loop muted preload="none" poster="https://media.example/poster.jpg"
                      width="640" height="360" src="https://media.example/video.mp4">
                 <source src="https://media.example/video.webm" type="video/webm">
               </video>"#,
        );

        for needle in [
            "<audio",
            "<video",
            "<source",
            "controls",
            "loop",
            "muted",
            "preload=\"metadata\"",
            "poster=\"https://media.example/poster.jpg\"",
            "width=\"640\"",
            "height=\"360\"",
            "type=\"audio/ogg\"",
            "type=\"video/webm\"",
        ] {
            assert!(out.contains(needle), "expected {needle:?} in {out:?}");
        }
    }

    #[test]
    fn executable_media_and_external_request_primitives_stay_dead() {
        let out = sanitize(
            r#"<script>steal()</script>
               <img src="https://media.example/x.png" onerror="steal()">
               <audio autoplay src="javascript:steal()"></audio>
               <video autoplay poster="data:image/png;base64,AAAA" src="data:video/mp4;base64,AAAA"></video>
               <source src="javascript:steal()" type="video/mp4">
               <iframe src="https://evil.example"></iframe>
               <object data="https://evil.example"></object>
               <embed src="https://evil.example">"#,
        );

        for needle in [
            "<script",
            "onerror",
            "autoplay",
            "javascript:",
            "<iframe",
            "<object",
            "<embed",
        ] {
            assert!(
                !out.contains(needle),
                "did not expect {needle:?} in {out:?}"
            );
        }
        // data: in media `src` survives (DOMPurify/OG DATA_URI_TAGS); data: in
        // `poster` is stripped, matching DOMPurify's live-render behavior.
        assert!(!out.contains("data:image"), "poster kept: {out:?}");
        assert!(out.contains("data:video/mp4;base64,AAAA"), "src: {out:?}");
    }

    #[test]
    fn network_path_and_backslash_links_lose_their_href() {
        for href in [
            "//evil.example/x",
            " //evil.example",
            "\\\\evil.example",
            "/\\evil.example",
        ] {
            let out = sanitize(&format!("<a href=\"{href}\">x</a>"));
            assert!(!out.contains("href="), "{href:?}: {out:?}");
            assert!(out.contains(">x</a>"), "{href:?}: {out:?}");
        }
        for href in [
            "https://ok.example/",
            "page.html#b1",
            "#b1",
            "../assets/a.pdf",
        ] {
            let out = sanitize(&format!("<a href=\"{href}\">x</a>"));
            assert!(
                out.contains(&format!("href=\"{href}\"")),
                "{href:?}: {out:?}"
            );
        }
        // Media sources are unchanged: the export's link rule is about navigation.
        assert!(
            sanitize("<img src=\"//cdn.example/a.png\">").contains("src=\"//cdn.example/a.png\"")
        );
    }

    /// Golden outputs of the raw-HTML scheme split: ammonia keeps an attribute
    /// only under one of the five partition schemes (its own URL parse first),
    /// and a kept `href` must also pass the export link rule.
    #[test]
    fn raw_html_schemes_are_the_partition_union() {
        let cases = [
            // (href, src), whether each survives.
            ("https://ok.test/a", true, true),
            ("HTTPS://ok.test", true, true),
            ("mailto:a@b.c", true, true),
            ("tel:123", true, true),
            ("data:image/png;base64,QQ==", false, true),
            ("sms:1", false, false),
            ("ftp://host/x", false, false),
            ("file:///tmp/x", false, false),
            ("javascript:x", false, false),
            // ammonia's own parse refuses these although Markdown keeps them.
            ("https:#part", false, false),
            ("http:", false, false),
        ];
        for (url, href, src) in cases {
            let a = sanitize(&format!("<a href=\"{url}\">x</a>"));
            assert_eq!(a.contains("href="), href, "href {url:?}: {a:?}");
            assert!(a.contains(">x</a>"), "{url:?}: {a:?}");
            let img = sanitize(&format!("<img src=\"{url}\">"));
            assert_eq!(img.contains("src="), src, "src {url:?}: {img:?}");
        }
        // A kept href is the authored value, padding included.
        let out = sanitize("<a href=\" https://ok.test \">x</a>");
        assert!(out.contains("href=\" https://ok.test \""), "{out:?}");
    }

    #[test]
    fn data_href_on_links_is_stripped_like_dompurify() {
        let out = sanitize(r#"<a href="data:text/html,<script>steal()</script>">x</a>"#);
        assert!(!out.contains("data:"), "{out:?}");
        assert!(out.contains(">x</a>"), "{out:?}");
        let split = sanitize(r#"<a href="da&#x09;ta:text/html,<script>steal()</script>">x</a>"#);
        assert!(!split.contains("href="), "{split:?}");
    }

    #[test]
    fn is_data_url_strips_whatwg_splits_controls_case_and_del_on_poster() {
        use super::is_data_url;
        // Tab/LF/CR anywhere before the colon, uppercase, leading C0 and space, leading DEL.
        let data_inputs = [
            "data:image/png;base64,AAAA",
            "DATA:image/png;base64,AAAA",
            "DaTa:image/png;base64,AAAA",
            "da\tta:image/png;base64,AAAA",
            "da\nta:image/png;base64,AAAA",
            "d\rata:image/png;base64,AAAA",
            "data\t:image/png;base64,AAAA",
            "\tDA\nTA\r:image/png;base64,AAAA",
            "   data:image/png;base64,AAAA",
            "\x01data:image/png;base64,AAAA",
            "\x1fdata:image/png;base64,AAAA",
            "\x7fdata:image/png;base64,AAAA",
        ];
        for raw in data_inputs {
            assert!(is_data_url(raw), "expected is_data_url({raw:?}) == true");
            let out = sanitize(&format!(r#"<video poster="{raw}"></video>"#));
            assert!(!out.contains("poster="), "poster kept for {raw:?}: {out:?}");
        }
        // HTML entity-encoded tab/LF/CR splits on video[poster].
        for encoded in [
            "da&#x09;ta:image/png;base64,AAAA",
            "da&#x0a;ta:image/png;base64,AAAA",
            "d&#x0d;ata:image/png;base64,AAAA",
            "data&#x09;:image/png;base64,AAAA",
        ] {
            let out = sanitize(&format!(r#"<video poster="{encoded}"></video>"#));
            assert!(
                !out.contains("poster="),
                "poster kept for {encoded:?}: {out:?}"
            );
        }
        // NUL turns into U+FFFD at HTML parse time, so da\u{FFFD}ta: is an inert relative URL.
        assert!(!is_data_url("da\u{FFFD}ta:image/png;base64,AAAA"));
        let nul = sanitize(r#"<video poster="da&#x00;ta:image/png;base64,AAAA"></video>"#);
        assert!(!nul.contains("data:"), "unexpected data: in {nul:?}");
        // Non-data URLs remain allowed.
        for safe in [
            "https://example.test/poster.png",
            "assets/poster.png",
            "data_not_a_scheme.png",
            "dat:a",
        ] {
            assert!(
                !is_data_url(safe),
                "expected is_data_url({safe:?}) == false"
            );
        }
    }

    /// Batch `values` (JavaScript strings, as UTF-16) the way the app does and
    /// compare with one `color_only_style` call per value, each value encoded on
    /// its own (lone surrogates become U+FFFD, as TextEncoder makes them).
    fn assert_batch_agrees(values: &[Vec<u16>]) {
        use super::{color_only_style, color_only_styles};
        let joined: Vec<u16> = values.concat();
        let lengths: Vec<u32> = values.iter().map(|v| v.len() as u32).collect();
        let (kept, kept_lengths) = color_only_styles(&String::from_utf16_lossy(&joined), &lengths);
        let kept: Vec<u16> = kept.encode_utf16().collect();
        assert_eq!(kept_lengths.len(), values.len());
        let mut at = 0;
        for (value, &n) in values.iter().zip(&kept_lengths) {
            let got = String::from_utf16_lossy(&kept[at..at + n as usize]);
            at += n as usize;
            assert_eq!(
                got,
                color_only_style(&String::from_utf16_lossy(value)),
                "{value:?}"
            );
        }
        assert_eq!(at, kept.len());
    }

    fn js(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn color_only_styles_matches_one_call_per_value() {
        let values: Vec<Vec<u16>> = [
            "color: red",
            "",
            "position:fixed;color:#c00",
            ";",
            "color:\u{feff}red;background-color:#0c0",
            "font-size: 9px",
            "color: rgb(1,\u{a0}2,\u{feff}3)",
            "color: red; x: \u{1F600}",
            "\u{1F600}",
            "color: red",
        ]
        .iter()
        .map(|s| js(s))
        .collect();
        assert_batch_agrees(&values);
        assert_batch_agrees(&[]);
        assert_batch_agrees(&[js("")]);
    }

    #[test]
    fn color_only_styles_reads_a_surrogate_pair_split_across_values_as_two_lone_halves() {
        let high = 0xD83D;
        let low = 0xDE00;
        let mut first = js("color: red;x");
        first.push(high);
        let mut last = vec![low];
        last.extend(js(";color: blue"));
        assert_batch_agrees(&[first.clone(), last.clone()]);
        // Through an empty value in between, the halves still meet in the joined text.
        assert_batch_agrees(&[first.clone(), vec![], last.clone()]);
        assert_batch_agrees(&[vec![high], vec![low]]);
        assert_batch_agrees(&[js("color:red"), vec![low], vec![high]]);
    }

    /// The pattern `is_color_literal` and the banned-word check replaced,
    /// as they were written (regex, `(?i-u)` = JavaScript `/i` without `u`).
    #[test]
    fn color_literal_matches_the_former_patterns() {
        use super::{is_color_literal, COLOR_FUNCTION_BANNED, ECMASCRIPT_WHITESPACE_CLASS};
        let ws = ECMASCRIPT_WHITESPACE_CLASS;
        let color = regex::Regex::new(&format!(
            r"^(?:#(?:[0-9a-fA-F]{{3,4}}|[0-9a-fA-F]{{6}}|[0-9a-fA-F]{{8}})|[a-zA-Z]{{3,30}}|(?i-u:rgb|rgba|hsl|hsla|hwb|lab|lch|oklab|oklch)\([{ws}]*[-+0-9a-zA-Z.%/,{ws}]{{1,80}}\))$"
        ))
        .unwrap();
        let banned = regex::Regex::new(r"(?i-u)var|calc|url|env|attr|image|min|max|clamp").unwrap();
        let mut spaces: Vec<String> = (0..=0xFEFFu32)
            .filter_map(char::from_u32)
            .filter(|&c| tine_text::editor_text::is_js_whitespace(c))
            .map(|c| c.to_string())
            .collect();
        spaces.extend(["\u{85}", "\u{200B}", "\u{180E}", "\0", "\u{1F600}"].map(String::from));
        let heads = [
            "",
            "#",
            "#c",
            "#c0",
            "#c00",
            "#c00c",
            "#c00c0",
            "#cc00cc",
            "#cc00cc0",
            "#cc00cc00",
            "#cc00cc00c",
            "#g00",
            "#C0C0C0",
            "re",
            "red",
            "RED",
            "rebeccapurple",
            "\u{17F}ilver",
            "blac\u{212A}",
            "rgb",
            "RGBA",
            "hsl",
            "hsla",
            "hwb",
            "lab",
            "lch",
            "oklab",
            "OkLch",
            "rgbx",
            "xrgb",
            "url",
            "r g b",
            "abcdefghijabcdefghijabcdefghij",
            "abcdefghijabcdefghijabcdefghijk",
        ];
        let bodies = [
            "",
            "1 2 3",
            "220, 38, 38",
            "1 2 3 / 50%",
            "from red h s l",
            "var(--x)",
            "calc(1) 2 3",
            "1)",
            "(1",
            "-+.%/,",
            "a_b",
            "1;2",
            "\u{17F}",
            "MIN 1",
            "Image",
        ];
        let mut inputs: Vec<String> = Vec::new();
        for h in heads {
            inputs.push(h.to_string());
            inputs.push(format!("{h})"));
            for b in bodies {
                inputs.push(format!("{h}({b})"));
                inputs.push(format!("{h}({b}"));
                inputs.push(format!("{h}({b}))"));
            }
            for w in &spaces {
                inputs.push(format!("{h}{w}"));
                inputs.push(format!("{h}({w}1{w}2{w})"));
                inputs.push(format!("{h}({w})"));
                inputs.push(format!("{h}({w}{w})"));
            }
            for n in [79, 80, 81] {
                inputs.push(format!("{h}({})", "1".repeat(n)));
                for w in ["\u{A0}", " "] {
                    inputs.push(format!("{h}({}{})", w.repeat(5), "1".repeat(n)));
                    inputs.push(format!("{h}({}{})", "1".repeat(n), w));
                    inputs.push(format!("{h}({})", w.repeat(n)));
                }
            }
        }
        let matching = inputs.iter().filter(|v| color.is_match(v)).count();
        assert!(
            matching > 100 && matching < inputs.len() / 2,
            "{matching} of {}",
            inputs.len()
        );
        let differ: Vec<&String> = inputs
            .iter()
            .filter(|v| color.is_match(v) != is_color_literal(v))
            .collect();
        assert!(differ.is_empty(), "{differ:?}");
        let new_banned = |v: &str| {
            let body = v.to_ascii_lowercase();
            COLOR_FUNCTION_BANNED.iter().any(|word| body.contains(word))
        };
        let differ: Vec<&String> = inputs
            .iter()
            .filter(|v| banned.is_match(v) != new_banned(v))
            .collect();
        assert!(differ.is_empty(), "{differ:?}");
    }

    #[test]
    fn color_only_styles_reads_overrun_lengths_as_empty() {
        let (kept, lengths) = super::color_only_styles("color:red", &[9, 4, 0]);
        assert_eq!(kept, "color: red");
        assert_eq!(lengths, [10, 0, 0]);
    }
}

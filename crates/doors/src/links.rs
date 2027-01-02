//! External `tine://` links (spec/16): one place reads and writes all seven forms.
use page::GivenId;
use std::fmt;

/// A longer one is no link: it comes from anywhere, and a name so long is nobody's.
const LONGEST: usize = 16 * 1024;

/// The seven exact forms of external `tine://` links (spec/16).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TineLink {
    /// `tine://graph/<graph id>`
    Graph(GivenId),
    /// `tine://page/<name>` or `tine://page/<name>?graph=<graph id>`
    Page { name: String, graph: Option<GivenId> },
    /// `tine://block/<block id>`
    Block(GivenId),
    /// `tine://today`
    Today,
    /// `tine://capture`
    Capture,
    /// `tine://search?q=<text>`
    Search(String),
}

/// Whether a command-line word begins with the `tine://` scheme (case-insensitive).
pub(crate) fn is_tine_link(word: &str) -> bool {
    word.get(..7).is_some_and(|prefix| prefix.eq_ignore_ascii_case("tine://"))
}

impl TineLink {
    /// Parses one of the seven exact forms, decoding each component once.
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.len() > LONGEST
            || !is_tine_link(raw)
            || raw.chars().any(|c| c.is_ascii_whitespace() || c.is_control() || c == '#')
        {
            return None;
        }
        let rest = &raw[7..];
        let (before_query, query) = match rest.split_once('?') {
            Some((before, q)) if !q.is_empty() => (before, Some(q)),
            Some(_) => return None,
            None => (rest, None),
        };
        let (verb, segment) = match before_query.split_once('/') {
            Some((v, "")) => (v, None), // some programs end an address so
            Some((v, s)) if !s.contains('/') => (v, Some(s)),
            Some(_) => return None,
            None => (before_query, None),
        };
        match verb.to_ascii_lowercase().as_str() {
            "today" if segment.is_none() && query.is_none() => Some(TineLink::Today),
            "capture" if segment.is_none() && query.is_none() => Some(TineLink::Capture),
            "graph" if query.is_none() => segment.and_then(parse_uuid).map(TineLink::Graph),
            "block" if query.is_none() => segment.and_then(parse_uuid).map(TineLink::Block),
            "page" => {
                let name = segment.and_then(decode_once).filter(|n| !n.trim().is_empty())?;
                let graph = match query {
                    None => None,
                    Some(q) => Some(q.strip_prefix("graph=").and_then(parse_uuid)?),
                };
                Some(TineLink::Page { name, graph })
            }
            "search" if segment.is_none() => {
                let q = query.filter(|q| !q.contains('&'))?;
                let val = q.strip_prefix("q=")?;
                let text = decode_once(val).filter(|t| !t.trim().is_empty())?;
                Some(TineLink::Search(text))
            }
            _ => None,
        }
    }
}

impl fmt::Display for TineLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TineLink::Graph(id) => write!(f, "tine://graph/{id}"),
            TineLink::Page { name, graph: Some(id) } => write!(f, "tine://page/{}?graph={id}", encode(name)),
            TineLink::Page { name, graph: None } => write!(f, "tine://page/{}", encode(name)),
            TineLink::Block(id) => write!(f, "tine://block/{id}"),
            TineLink::Today => f.write_str("tine://today"),
            TineLink::Capture => f.write_str("tine://capture"),
            TineLink::Search(text) => write!(f, "tine://search?q={}", encode(text)),
        }
    }
}

/// Encodes one component per RFC 3986 (unreserved ASCII stays plain, everything else uppercase `%XX`).
fn encode(text: &str) -> String {
    use fmt::Write;
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Decodes percent-escapes exactly once; refuses invalid hex, invalid UTF-8, and control characters.
fn decode_once(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hi = hex_nibble(*bytes.get(i + 1)?)?;
            let lo = hex_nibble(*bytes.get(i + 2)?)?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let decoded = String::from_utf8(out).ok()?;
    (!decoded.chars().any(char::is_control)).then_some(decoded)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// What stands in the graph's `logseq/tine-graph-id`.
pub(crate) fn graph_id(file: &[u8]) -> Option<GivenId> {
    parse_uuid(std::str::from_utf8(file).ok()?.trim())
}

/// Strict canonical 36-character UUID check (no leading/trailing whitespace or escapes).
fn parse_uuid(raw: &str) -> Option<GivenId> {
    if raw.len() != 36 || !raw.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return None;
    }
    let id = GivenId::of(raw);
    id.is_usual().then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRAPH_ID: &str = "6a3f0c1e-0031-4c2b-9d5a-7e10b2c40031";
    const BLOCK_ID: &str = "6a3f0c1e-0032-4c2b-9d5a-7e10b2c40032";

    #[test]
    fn seven_forms_format_and_roundtrip_byte_for_byte() {
        let cases = [
            (
                TineLink::Page { name: "Projects".into(), graph: Some(GivenId::of(GRAPH_ID)) },
                format!("tine://page/Projects?graph={GRAPH_ID}"),
            ),
            (
                TineLink::Page { name: "Project/Plan".into(), graph: Some(GivenId::of(GRAPH_ID)) },
                format!("tine://page/Project%2FPlan?graph={GRAPH_ID}"),
            ),
            (TineLink::Page { name: "two words".into(), graph: None }, "tine://page/two%20words".into()),
            (TineLink::Page { name: "Čeština".into(), graph: None }, "tine://page/%C4%8Ce%C5%A1tina".into()),
            (TineLink::Block(GivenId::of(BLOCK_ID)), format!("tine://block/{BLOCK_ID}")),
            (TineLink::Today, "tine://today".into()),
            (TineLink::Capture, "tine://capture".into()),
            (TineLink::Search("a&b c".into()), "tine://search?q=a%26b%20c".into()),
            (TineLink::Graph(GivenId::of(GRAPH_ID)), format!("tine://graph/{GRAPH_ID}")),
        ];
        for (link, expected) in cases {
            assert_eq!(link.to_string(), expected);
            assert!(is_tine_link(&expected));
            assert_eq!(TineLink::parse(&expected), Some(link));
        }
    }

    #[test]
    fn special_characters_single_decode_and_unicode() {
        let tricky_names = [
            "a/b/c",
            "100% done?",
            "C# & F# = cool+fun",
            "%2F literal percent",
            "%2520 double encoded",
            "🚀👩‍💻 Notes",
            "یادداشت‌های فارسی / مرحبا",
            "Čeština ěščřžýáíé",
            "spaces  and ~._-",
        ];
        for name in tricky_names {
            let link = TineLink::Page { name: name.into(), graph: None };
            let encoded = link.to_string();
            assert_eq!(TineLink::parse(&encoded), Some(link.clone()), "page {name:?} -> {encoded}");

            let with_graph = TineLink::Page { name: name.into(), graph: Some(GivenId::of(GRAPH_ID)) };
            assert_eq!(TineLink::parse(&with_graph.to_string()), Some(with_graph));

            let search = TineLink::Search(name.into());
            let search_url = search.to_string();
            assert_eq!(TineLink::parse(&search_url), Some(search), "search {name:?} -> {search_url}");
        }
        // Single decode only: %252F decodes to literal "%2F", never "/"
        assert_eq!(TineLink::parse("tine://page/%252F"), Some(TineLink::Page { name: "%2F".into(), graph: None }));
        assert_eq!(TineLink::parse("tine://page/%2520"), Some(TineLink::Page { name: "%20".into(), graph: None }));
        // Plus sign in query stays literal "+", never space
        assert_eq!(TineLink::parse("tine://search?q=C++"), Some(TineLink::Search("C++".into())));
        // Raw valid UTF-8 IRI is accepted and formats back to canonical percent-encoded ASCII
        assert_eq!(
            TineLink::parse("tine://page/Čeština"),
            Some(TineLink::Page { name: "Čeština".into(), graph: None })
        );
        assert_eq!(TineLink::parse("tine://page/🚀"), Some(TineLink::Page { name: "🚀".into(), graph: None }));
        assert_eq!(TineLink::parse("tine://page/مرحبا"), Some(TineLink::Page { name: "مرحبا".into(), graph: None }));
    }

    #[test]
    fn case_insensitive_scheme_and_uuid() {
        assert!(is_tine_link("TINE://today"));
        assert!(is_tine_link("TiNe://page/Foo"));
        assert!(!is_tine_link("http://example.com"));
        assert!(!is_tine_link("tine:/today"));
        assert_eq!(TineLink::parse("TINE://today"), Some(TineLink::Today));
        assert_eq!(TineLink::parse("tine://today/"), Some(TineLink::Today));
        assert_eq!(TineLink::parse("Tine://CAPTURE"), Some(TineLink::Capture));
        assert_eq!(
            TineLink::parse(&format!("TINE://GRAPH/{}", GRAPH_ID.to_uppercase())),
            Some(TineLink::Graph(GivenId::of(GRAPH_ID)))
        );
        assert_eq!(
            TineLink::parse(&format!("TINE://PAGE/Foo?graph={}", GRAPH_ID.to_uppercase())),
            Some(TineLink::Page { name: "Foo".into(), graph: Some(GivenId::of(GRAPH_ID)) })
        );
        assert_eq!(
            TineLink::parse(&format!("Tine://Block/{}", BLOCK_ID.to_uppercase())),
            Some(TineLink::Block(GivenId::of(BLOCK_ID)))
        );
        assert_eq!(TineLink::parse("TINE://SEARCH?q=hello"), Some(TineLink::Search("hello".into())));
    }

    #[test]
    fn rejects_malformed_adversarial_and_overlong() {
        let bad = [
            "",
            "http://today",
            "tine://",
            "tine://unknown",
            "tine://open/tmp/graph",
            "tine://delete/Page",
            "tine://user@today",
            "tine://page:80/Foo",
            "tine://page/",
            "tine://page/%20%20",
            "tine://page/Project/Plan",
            "tine://page/Foo/",
            "tine://page/Foo?",
            "tine://page/Foo?other=1",
            "tine://page/Foo?graph=",
            "tine://page/Foo?graph=not-a-uuid",
            &format!("tine://page/Foo?graph={GRAPH_ID}&extra=1"),
            &format!("tine://page/Foo?graph=%20{GRAPH_ID}"),
            "tine://page/Foo#section",
            "tine://page/two words",
            "tine://page/Foo\tBar",
            "tine://page/Foo\nBar",
            "tine://page/Foo%00Bar",
            "tine://page/Foo%0ABar",
            "tine://page/Foo%0DBar",
            "tine://page/Foo%1FBar",
            "tine://page/Foo%7FBar",
            "tine://page/Foo%ZZBar",
            "tine://page/Foo%+ABar",
            "tine://page/Foo%2",
            "tine://page/%FF",
            "tine://graph",
            "tine://graph/",
            "tine://graph/not-a-uuid",
            &format!("tine://graph/{GRAPH_ID}/extra"),
            &format!("tine://graph/{GRAPH_ID}?x=1"),
            &format!("tine://graph/%20{GRAPH_ID}"),
            "tine://block",
            "tine://block/",
            "tine://block/not-a-uuid",
            &format!("tine://block/{BLOCK_ID}/extra"),
            &format!("tine://block/{BLOCK_ID}?graph={GRAPH_ID}"),
            "tine://today/extra",
            "tine://today?x=1",
            "tine://today#frag",
            "tine://capture?text=inject",
            "tine://search",
            "tine://search?",
            "tine://search?q=",
            "tine://search?q=%20%20",
            "tine://search?x=foo",
            "tine://search?q=a&b=c",
            "tine://search/extra?q=a",
            "tine://search?q=a#frag",
            "tine://search?q=a%00b",
        ];
        for raw in bad {
            assert_eq!(TineLink::parse(raw), None, "{raw:?}");
        }
        let too_long = format!("tine://page/{}", "a".repeat(LONGEST));
        assert_eq!(TineLink::parse(&too_long), None);
        let prefix = "tine://page/";
        let at_limit = format!("{prefix}{}", "a".repeat(LONGEST - prefix.len()));
        assert!(TineLink::parse(&at_limit).is_some());
    }
}

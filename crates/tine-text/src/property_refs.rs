//! The members of one property value: the ONE answer to "which names does a
//! property value contain?", read by the reference walk (index, aliases, model
//! observation, rename, merge), the window's property chips and page tags,
//! and query atoms.
//!
//! OG 0.10.9 graph-parser `text.cljs:100-131,148-185` (`parse-property`):
//! the value's top-level reference forms from mldoc's property parse
//! (`Property.property_references`, the parser's own whole-value reading with
//! macros disabled: [`lsdoc::property_references`]) after
//! `mldoc.cljc:117-132` `ast-link?` removal, united, for a comma-separated
//! key, with the comma members of the Plain children of the value's first
//! DOCUMENT node. Nothing nested in another inline form (emphasis,
//! sub/superscript, a link label) is a member. Never split the whole raw
//! value: spaces and commas inside a reference belong to its name.

use crate::editor_text::{is_js_whitespace, js_trim};
use lsdoc::ast::{Inline, Url};
use std::ops::Range;

/// How a value is read, by its key (the caller decides from the graph config).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grammar {
    /// A comma-separated key (`tags`, `alias`, `aliases`, configured keys):
    /// references plus comma members.
    Linkable,
    /// Every other parsed key: references only.
    Parsed,
    /// A key in `:ignored-page-references-keywords`: OG keeps the string and
    /// `block.cljs` `extract-refs-from-property-value` reads its ordinary
    /// inline parse, so macros stay macros.
    Literal,
}

/// The syntactic form a member was read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Link,
    NestedLink,
    Tag,
    /// A comma member of a Plain node.
    Plain,
}

/// Where a member stands, by the value's ordinary inline parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Within {
    Value,
    /// Wholly inside the `{{embed …}}` at this range.
    Embed(Range<usize>),
    /// Wholly inside another macro at this range.
    Macro(Range<usize>),
}

/// One member with its native coordinates, byte offsets in the value as given
/// (untrimmed). `token` is the whole reference token, wrappers included; for a
/// plain member it is the bytes its name was decoded from (escapes included).
/// `run` is the name's own bytes, absent when no contiguous run spells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub token: Range<usize>,
    pub run: Option<Range<usize>>,
    pub kind: Kind,
    pub within: Within,
}

/// The members of `value` in source order, before identity deduplication. A
/// wholly quoted value has none. O(value bytes): one inline parse, a second
/// (the macro-disabled one) when the value holds `{{`, and for
/// [`Grammar::Linkable`] one bounded document parse. No I/O.
pub fn members(value: &str, is_org: bool, grammar: Grammar) -> Vec<Member> {
    let r = read(value, is_org, grammar);
    if r.string {
        Vec::new()
    } else {
        r.members
    }
}

/// A value's block references with its ordinary inline parse, so a caller
/// that also walks the value's nodes (the reference walk's rename targets)
/// parses it once.
pub struct Reading {
    /// [`members`], or for a [`Reading::string`] value the string's
    /// references.
    pub members: Vec<Member>,
    /// `parse-property` found no member, so the value is a string; a block
    /// still references the top-level references of its ordinary parse
    /// (`block.cljs` `extract-refs-from-property-value`), which differ from
    /// the members only when the value holds a macro.
    pub string: bool,
    /// The trimmed value's ordinary inline parse (macros are macros); empty
    /// when it has no members to read (blank or quoted) or is deeper than the
    /// parser's bound.
    pub nodes: Vec<Inline>,
    /// The trimmed value's offset in `value`: node spans start here.
    pub lead: usize,
    /// The macro-disabled parse (`lsdoc::property_references`) when `value`
    /// contained `{{` under a non-literal grammar, reused by rename targets so
    /// macro arguments are never parsed twice.
    pub(crate) skipped: Option<Vec<Inline>>,
}

/// [`members`] and the parse behind them. Costs as [`members`].
pub fn read(value: &str, is_org: bool, grammar: Grammar) -> Reading {
    let lead = value.len() - value.trim_start().len();
    let text = value.trim();
    let mut out = Vec::new();
    if text.is_empty() || (text.len() > 1 && text.starts_with('"') && text.ends_with('"')) {
        return Reading {
            members: out,
            string: false,
            nodes: Vec::new(),
            lead,
            skipped: None,
        };
    }
    use crate::bound::{parse_inline_bounded, parse_property_references_bounded};
    let fmt = format(is_org);
    let nodes = parse_inline_bounded(text, fmt).unwrap_or_default();
    // An ignored key keeps OG's ordinary inline reading. Otherwise the
    // references are the parser's macro-disabled reading, which for a value
    // without `{{` is the ordinary one (`lsdoc::property_references`).
    let skipped = (grammar != Grammar::Literal && text.contains("{{"))
        .then(|| parse_property_references_bounded(text, fmt).unwrap_or_default());
    let reader = Read { text, org: is_org };
    reader.references(skipped.as_deref().unwrap_or(&nodes), &mut out);
    if skipped.is_some() {
        place_in_macros(&nodes, &mut out);
    }
    if grammar == Grammar::Linkable {
        plain_members(text, is_org, &mut out);
    }
    let string = out.is_empty();
    if string && skipped.is_some() {
        reader.references(&nodes, &mut out);
    }
    crate::block_regions::sort_by_start(&mut out, |m| m.token.start);
    let shift = |r: &mut Range<usize>| *r = r.start + lead..r.end + lead;
    for member in &mut out {
        shift(&mut member.token);
        if let Some(run) = member.run.as_mut() {
            shift(run);
        }
        if let Within::Embed(r) | Within::Macro(r) = &mut member.within {
            shift(r);
        }
    }
    Reading {
        members: out,
        string,
        nodes,
        lead,
        skipped,
    }
}

fn format(is_org: bool) -> &'static str {
    if is_org {
        "org"
    } else {
        "md"
    }
}

/// The name run of an accepted page link node (`[[x]]`, Org `[[x][label]]`,
/// Markdown `[label]([[x]])`), relative to the node. O(node bytes).
pub(crate) fn page_link_run(node: &str, org: bool) -> Option<Range<usize>> {
    if node.len() < 4 {
        return None;
    }
    if org {
        return Some(2..node.find("][").unwrap_or(node.len() - 2));
    }
    if node.starts_with("[[") {
        return Some(2..node.len() - 2);
    }
    let split = node.rfind("](")?;
    let target = node.get(split + 2..node.len() - 1)?;
    let lead = target.len() - target.trim_start().len();
    let start = split + 2 + lead + 2;
    Some(start..start + target.trim().len().checked_sub(4)?)
}

/// Marks each reference member wholly inside a macro of the ordinary parse
/// `nodes` (the reference walk rewrites it as that macro's argument; an embed
/// is its site). A reference that only starts inside one (`{{x [[a}} b]]`)
/// stands in the value. `out` holds references only, in source order.
/// O(nodes + members + M log M) for M macros (the walk visits nested levels
/// out of order; macros never overlap, so one cursor serves).
fn place_in_macros(nodes: &[Inline], out: &mut [Member]) {
    let mut macros = Vec::new();
    crate::render::visit_inlines(nodes, |node| {
        if let Inline::Macro {
            name,
            span: Some(s),
            ..
        } = node
        {
            macros.push(if name.eq_ignore_ascii_case("embed") {
                Within::Embed(s.0..s.1)
            } else {
                Within::Macro(s.0..s.1)
            });
        }
    });
    let range = |w: &Within| match w {
        Within::Embed(r) | Within::Macro(r) => r.clone(),
        Within::Value => 0..0,
    };
    crate::block_regions::sort_by_start(&mut macros, |w| range(w).start);
    let mut macros = macros.into_iter().peekable();
    for member in out {
        let t = &member.token;
        while macros.next_if(|w| range(w).end <= t.start).is_some() {}
        if let Some(w) = macros
            .peek()
            .filter(|w| range(w).start <= t.start && t.end <= range(w).end)
        {
            member.within = w.clone();
        }
    }
}

struct Read<'a> {
    text: &'a str,
    org: bool,
}

impl Read<'_> {
    fn references(&self, nodes: &[Inline], out: &mut Vec<Member>) {
        out.extend(
            nodes
                .iter()
                .filter_map(|n| self.top_reference(n))
                .filter(|r| !r.0.is_empty())
                .map(|(name, token, run, kind)| Member {
                    name,
                    token,
                    run,
                    kind,
                    within: Within::Value,
                }),
        );
    }

    fn slot(&self, node: &Inline) -> Option<(String, Range<usize>, Option<Range<usize>>, Kind)> {
        let token = |span: &Option<lsdoc::ast::Span>| {
            span.as_ref()
                .map(|s| s.0..s.1)
                .filter(|r| r.start <= r.end && r.end <= self.text.len())
        };
        match node {
            Inline::Link {
                url: Url::PageRef { v } | Url::Search { v },
                span,
                ..
            } => {
                let t = token(span)?;
                let run = page_link_run(&self.text[t.clone()], self.org)
                    .map(|r| t.start + r.start..t.start + r.end);
                Some((v.trim().to_owned(), t, run, Kind::Link))
            }
            Inline::NestedLink { content, span } => {
                let t = token(span)?;
                let name = content.strip_prefix("[[")?.strip_suffix("]]")?;
                let n = &self.text[t.clone()];
                let run = (n.starts_with("[[") && n.ends_with("]]") && n.len() >= 4)
                    .then(|| t.start + 2..t.end - 2);
                Some((name.trim().to_owned(), t, run, Kind::NestedLink))
            }
            _ => None,
        }
    }

    /// OG `get-ref-from-ast` on one top-level node (no `tag_child` recursion).
    fn top_reference(
        &self,
        node: &Inline,
    ) -> Option<(String, Range<usize>, Option<Range<usize>>, Kind)> {
        match node {
            Inline::Link {
                url: Url::PageRef { v },
                ..
            } if !crate::block_regions::local_asset_target(v) => self.slot(node),
            Inline::NestedLink { .. } => self.slot(node),
            Inline::Tag { children, span } => {
                let t = span
                    .as_ref()
                    .map(|s| s.0..s.1)
                    .filter(|r| r.start <= r.end && r.end <= self.text.len())?;
                let (name, run) = match children.first()? {
                    Inline::Plain { text, .. } => {
                        let at = t.start + 1;
                        (
                            text.trim().to_owned(),
                            self.text[at..]
                                .starts_with(text.as_str())
                                .then(|| at..at + text.len()),
                        )
                    }
                    child => {
                        let (name, _, run, _) = self.slot(child)?;
                        (name, run)
                    }
                };
                Some((name, t, run, Kind::Tag))
            }
            _ => None,
        }
    }
}

/// OG `extract-refs-by-commas`: it parses the value with the DOCUMENT entry
/// point (`gp-mldoc/->edn`) and splits the Plain children of the first node.
/// Only a paragraph has inline children there; any other first node (heading,
/// list, quote, table, rule, directive, comment, example, math, HTML, hiccup)
/// gives none, so `# x` has no comma member while `\# x` has `# x`. The parser
/// decides the form and the source of each decoded byte; nothing here looks
/// at the text. O(value bytes), one bounded document parse.
fn plain_members(text: &str, is_org: bool, out: &mut Vec<Member>) {
    let nodes = match crate::bound::parse_text_bounded(text, format(is_org))
        .and_then(|doc| doc.blocks.into_iter().next())
    {
        Some(lsdoc::ast::Block::Paragraph { inline, .. }) => inline,
        _ => return,
    };
    for node in nodes {
        let Inline::Plain {
            text: plain,
            span,
            span_map,
        } = node
        else {
            continue;
        };
        // lsdoc keeps the segment type crate-private; its fields are public.
        let map: Option<Vec<_>> = span_map.map(|m| m.iter().map(|s| (s.0, s.1, s.2)).collect());
        let whole = span.as_ref().map_or(0..0, |s| s.0..s.1);
        let source = PlainSource::new(text, &plain, span, map.as_deref());
        let mut source = source.map(|s| (s, 0));
        let mut at = 0;
        for segment in plain.split(crate::block_regions::is_linkable_property_separator) {
            // OG trims each member the JavaScript way (`string/trim`).
            let name = js_trim(segment);
            if !name.is_empty() {
                let offset =
                    at + segment.len() - segment.trim_start_matches(is_js_whitespace).len();
                let run = source
                    .as_mut()
                    .and_then(|(s, cursor)| s.range(offset..offset + name.len(), cursor));
                out.push(Member {
                    name: name.to_owned(),
                    token: run.clone().unwrap_or(whole.clone()),
                    run,
                    kind: Kind::Plain,
                    within: Within::Value,
                });
            }
            at += segment.len();
            at += plain[at..].chars().next().map_or(0, char::len_utf8);
        }
    }
}

/// The names of a comma-separated key's value, in source order, before
/// identity deduplication. O(value bytes), no I/O.
pub fn linkable_names(value: &str, is_org: bool) -> Vec<String> {
    members(value, is_org, Grammar::Linkable)
        .into_iter()
        .map(|m| m.name)
        .collect()
}

/// A comma-separated value's members as (name, spelling) in source order, and
/// whether they and the separators between them are its whole text (a union
/// of members then drops none of it). Costs as [`members`].
pub fn linkable_members(value: &str, is_org: bool) -> (Vec<(String, String)>, bool) {
    let read = members(value, is_org, Grammar::Linkable);
    let mut covered = vec![false; value.len()];
    read.iter()
        .for_each(|m| covered[m.token.clone()].fill(true));
    let gap = |c| crate::block_regions::is_linkable_property_separator(c) || is_js_whitespace(c);
    let whole = value.char_indices().all(|(at, c)| covered[at] || gap(c));
    let spelled = |m: Member| (m.name, value[m.token].to_owned());
    (read.into_iter().map(spelled).collect(), whole)
}

/// Where a plain node's decoded text came from in the parsed value.
enum PlainSource<'a> {
    /// The text is its source slice, starting here.
    Verbatim(usize),
    /// The parser's segments `(text offset, source offset, length)`, in order;
    /// bytes outside them (an escape's backslash) belong to no text byte.
    Mapped(usize, &'a [(usize, usize, usize)]),
}

impl<'a> PlainSource<'a> {
    fn new(
        value: &str,
        text: &str,
        span: Option<lsdoc::ast::Span>,
        map: Option<&'a [(usize, usize, usize)]>,
    ) -> Option<Self> {
        let span = span?;
        if value.get(span.0..span.1) == Some(text) {
            return Some(Self::Verbatim(span.0));
        }
        map.map(|map| Self::Mapped(span.0, map))
    }

    /// Source bytes of decoded text bytes `range` (non-empty, after any
    /// earlier range): from the end of the byte before it (the node start
    /// for the first) through the end of its last byte, so a leading escape
    /// is included. `cursor` only moves forward: O(1) amortized per call.
    fn range(&self, range: Range<usize>, cursor: &mut usize) -> Option<Range<usize>> {
        let (start, map) = match self {
            Self::Verbatim(start) => return Some(start + range.start..start + range.end),
            Self::Mapped(start, map) => (*start, *map),
        };
        let mut end_of = |byte: usize| {
            while map.get(*cursor).is_some_and(|s| s.0 + s.2 <= byte) {
                *cursor += 1;
            }
            map.get(*cursor)
                .filter(|s| s.0 <= byte)
                .map(|s| s.1 + byte - s.0 + 1)
        };
        let from = match range.start {
            0 => start,
            byte => end_of(byte - 1)?,
        };
        Some(from..end_of(range.end - 1)?)
    }
}

/// How OG reads the value of `key` (`text.cljs` `parse-property`).
pub(crate) fn property_grammar(key: &str, config: &tine_config::ParseConfig) -> Grammar {
    let key = tine_base::property_key::fold_property_key(key);
    if crate::property_keys::reference_parsing_suppressed(&key, config) {
        Grammar::Literal
    } else if crate::property_keys::separated_by_commas(&key, config) {
        Grammar::Linkable
    } else {
        Grammar::Parsed
    }
}

/// The page references and (for comma-configured keys) plain comma segments of
/// one trimmed property value under `key`. Returns empty vectors when
/// reference parsing is suppressed for `key`.
pub fn property_members(
    key: &str,
    trimmed: &str,
    is_org: bool,
    config: &tine_config::ParseConfig,
) -> (Vec<String>, Vec<String>) {
    let grammar = property_grammar(key, config);
    if grammar == Grammar::Literal {
        return (Vec::new(), Vec::new());
    }
    let (mut refs, mut segments) = (Vec::new(), Vec::new());
    for m in members(trimmed, is_org, grammar) {
        if m.kind == Kind::Plain {
            segments.push(m.name);
        } else {
            refs.push(m.name);
        }
    }
    (refs, segments)
}

#[cfg(test)]
mod member_range_tests {
    use super::{Grammar, Kind};

    #[test]
    fn mixed_quoted_members_keep_their_complete_native_name_ranges() {
        for org in [false, true] {
            assert!(members("\"literal\"", org).is_empty());
            let value = "\"literal\", p\\\"q";
            let parsed = members(value, org);
            assert_eq!(parsed[0], ("\"literal\"".into(), Some("\"literal\""), true));
            assert_eq!(parsed.len(), 2);
            assert_eq!(parsed[1].1, Some("p\\\"q"));
        }
    }

    fn members(value: &str, org: bool) -> Vec<(String, Option<&str>, bool)> {
        super::members(value, org, Grammar::Linkable)
            .into_iter()
            .map(|m| {
                let plain = m.kind == Kind::Plain;
                let range = if plain { m.run } else { Some(m.token) };
                (m.name, range.map(|r| &value[r]), plain)
            })
            .collect()
    }

    #[test]
    fn plain_members_carry_the_bytes_the_parser_decoded_them_from() {
        let m = |name: &str, raw: &str| (name.to_owned(), Some(raw.to_owned()), true);
        let owned = |v: Vec<(String, Option<&str>, bool)>| {
            v.into_iter()
                .map(|(n, r, p)| (n, r.map(str::to_owned), p))
                .collect::<Vec<_>>()
        };
        assert_eq!(owned(members("C\\#", false)), [m("C#", "C\\#")]);
        assert_eq!(
            owned(members("foo\\*bar", false)),
            [m("foo*bar", "foo\\*bar")]
        );
        assert_eq!(
            owned(members(" a, \\#x, b\\,c, x\\\\", false)),
            [
                m("a", "a"),
                m("#x", "\\#x"),
                m("b", "b"),
                m("c", "c"),
                m("x\\", "x\\\\")
            ]
        );
        // Org keeps the backslash: the bytes are the name.
        assert_eq!(owned(members("C\\#", true)), [m("C\\#", "C\\#")]);
        // A reference's range is its whole token.
        assert_eq!(
            owned(members("[[C\\#]], b", false)),
            [
                ("C#".to_owned(), Some("[[C\\#]]".to_owned()), false),
                m("b", "b")
            ]
        );
    }

    #[test]
    fn members_are_top_level_and_read_macros_in_place() {
        use super::{members, Grammar, Kind, Within};
        let names = |value: &str, org: bool| -> Vec<String> {
            members(value, org, Grammar::Linkable)
                .into_iter()
                .map(|m| m.name)
                .collect()
        };
        // Emphasis, sub/superscript and link labels hold no member.
        assert!(names("**[[a]]**", false).is_empty());
        assert_eq!(names("[[a [[b]]]]", false), ["a [[b]]"]);
        assert_eq!(names("{{renderer [[m]]}}", false), ["m"]);
        let embed = members("x, {{embed [[a]]}}", false, Grammar::Linkable);
        let e = &embed[1];
        assert_eq!((e.name.as_str(), e.kind), ("a", Kind::Link));
        assert_eq!(e.within, Within::Embed(3..18));
        assert_eq!(e.run, Some(13..14));
        // A literal key reads macros as macros.
        assert!(members("{{embed [[a]]}}", false, Grammar::Literal).is_empty());
        // A link crossing a macro's end stands in the value.
        let crossing = members("{{x [[a}} b]]", false, Grammar::Parsed);
        assert_eq!(
            (crossing[0].name.as_str(), &crossing[0].within),
            ("a}} b", &Within::Value)
        );
        // No member: the value is a string, and only a block references the
        // string's top-level `[[b]]` (mldoc keeps the bold run whole).
        let string = super::read("{{x **[[a]]}} [[b]]**", false, Grammar::Parsed);
        assert!(
            string.string && members("{{x **[[a]]}} [[b]]**", false, Grammar::Parsed).is_empty()
        );
        assert_eq!(
            string.members.iter().map(|m| &m.name).collect::<Vec<_>>(),
            ["b"]
        );
        // Tag runs: bare and bracketed.
        let t = &members("#a, #[[b c]]", false, Grammar::Parsed);
        assert_eq!(
            (t[0].run.clone(), t[1].run.clone()),
            (Some(1..2), Some(7..10))
        );
    }
}

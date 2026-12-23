//! How this crate's scanners place a parse's nodes in the text it read: a
//! block's read ([`crate::BlockText`]) through its [`Positions`], a whole
//! document's parse at its own offsets; and where a block's title line ends.

use crate::block_regions::Range;
use crate::editor_text::js_trim;
use crate::{BlockText, Format, Positions};
use lsdoc::ast::{Block, Span};
use tine_base::property_key::{fold_property_key, folded_property_key_bytes};

/// The grammar for reading page outlines and block text, given whether the file is Org.
pub fn text_format(is_org: bool) -> Format {
    [Format::Markdown, Format::Org][usize::from(is_org)]
}

/// Where a parse's offsets sit in the text it read: a whole document's are
/// its own; a block read's are [`Positions::covers`]'.
#[derive(Clone, Copy)]
pub(crate) enum Coords {
    Document,
    Block(Positions),
}
impl Coords {
    /// The stored byte at parser offset `at`, clamped to `raw`. O(1).
    pub(crate) fn raw(self, raw: &str, at: usize) -> usize {
        match self {
            Coords::Document => at.min(raw.len()),
            Coords::Block(positions) => positions.cover(at),
        }
    }

    /// The stored bytes of a parse's part: [`Positions::cut`] in a block read,
    /// the span itself in a whole document; `None` when they are not
    /// characters of `raw`. O(1).
    pub fn part(self, raw: &str, span: Span) -> Option<Range> {
        let r = match self {
            Coords::Document => span.0..span.1,
            Coords::Block(positions) => positions.cut(span)?,
        };
        raw.get(r.clone())?;
        Some(Range(r.start, r.end))
    }

    /// A property value's stored bytes: [`Self::part`] less the whitespace
    /// Logseq's (JavaScript) `trim` removes at both ends ([`js_trim`]). O(value).
    pub fn value(self, raw: &str, span: Span) -> Option<Range> {
        let Range(start, end) = self.part(raw, span)?;
        let s = js_trim(&raw[start..end]);
        let at = s.as_ptr() as usize - raw.as_ptr() as usize;
        Some(Range(at, at + s.len()))
    }
}

/// The value a row holding one-line `typed` reads back: [`Coords::value`]'s
/// read of `typed` as a row value (`tine.k:: typed`), again until it no longer
/// changes, since a read can expose a character only a second read drops
/// (`\u{a0}\u{1a}z` reads `\u{1a}z`, which reads `z`). What both writers and
/// a cross-format paste write. O(value bytes): one read of `typed`; a read of
/// that one trimmed line drops only its leading characters the parser skips or
/// the trim drops, so the rest is a scan of that run, each distinct character
/// asked of the reader once (a read of it before `z`).
pub(crate) fn storable(typed: &str) -> String {
    let Some(read) = read_back(typed).filter(|read| read != typed) else {
        return typed.to_string();
    };
    let mut drops: Vec<(char, bool)> = Vec::new();
    let mut dropped = |c: char| match drops.iter().find(|(d, _)| *d == c) {
        Some(&(_, d)) => d,
        None => {
            let d = read_back(&format!("{c}z")).is_some_and(|r| r == "z");
            drops.push((c, d));
            d
        }
    };
    let start = read.find(|c| !dropped(c)).unwrap_or(read.len());
    read[start..].to_string()
}

/// One read of `value` as a row value. O(value bytes).
fn read_back(value: &str) -> Option<String> {
    let row = crate::block_regions::parse_document(&format!("tine.k:: {value}"), false);
    let value = row.page_properties().next().map(|p| p.value.clone());
    value
}

// Source-only placement scans, counted separately from the parser's leading trim.
#[cfg(test)]
thread_local! {
    pub(crate) static LEAD_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The byte after the first LF at or after `start`, or the end of the source.
pub(crate) fn line_end_after(raw: &str, start: usize) -> usize {
    raw[start..].find('\n').map_or(raw.len(), |p| start + p + 1)
}

/// Where lsdoc's headline (the title with its line terminator) ends, when that
/// differs from the first line end: an empty title before the properties or drawer
/// lsdoc reads at the title position (`*` then `:PROPERTIES:`, `- id:: x`),
/// where the block's metadata begins. Other nodes at the title position (a
/// quote, `#+TITLE: x`) are the block's first line, so that line stays its
/// title line. A nonempty headline owns the rest of its line when only blanks
/// follow (lsdoc ends a bare `TODO ` before its trailing blanks, and a CRLF
/// page keeps each line's CR in the raw), so rows never split the title line;
/// a headline that already ends with its newline stays where it is, and one
/// that ends inside the next line's indentation ends at that line's start.
pub(crate) fn headline_end(raw: &str, blocks: &[Block], positions: Positions) -> Option<usize> {
    let (Block::Bullet { span, .. } | Block::Heading { span, .. }) = blocks.first()? else {
        return None;
    };
    let lead = positions.content_start();
    let mut at = positions.covers(*span.as_ref()?).end;
    let drawer = matches!(
        blocks.get(1),
        Some(Block::Properties { .. } | Block::Drawer { .. })
    );
    if at == lead && !drawer {
        return None;
    }
    if !raw.is_char_boundary(at) {
        at = raw.len();
    }
    // The block's parsed text starts after its leading trim, so an empty
    // headline before an indented drawer ends after that line's indentation;
    // the indentation is the metadata line's own.
    if let Some(nl) = raw[..at].rfind('\n') {
        if raw[nl + 1..at].trim().is_empty() {
            at = nl + 1;
        }
    }
    if at > lead && !raw[..at].ends_with('\n') {
        let line_end = raw[at..].find('\n').map_or(raw.len(), |p| at + p + 1);
        if raw[at..line_end].trim().is_empty() {
            at = line_end;
        }
    }
    (at != line_end_after(raw, lead)).then_some(at)
}

/// The block-level list property (OG `:logseq.order-list-type`).
pub(crate) const ORDER_LIST_KEY: &str = "logseq.order-list-type";
pub(crate) const NUMBERED_LIST_TYPE: &str = "number";

/// Top-level property declarations in parser order, including duplicates.
pub fn declared_properties(text: &BlockText) -> impl Iterator<Item = (&str, &str)> {
    text.tree()
        .iter()
        .flat_map(|node| match node {
            Block::Properties { props, .. } => props.as_slice(),
            _ => &[],
        })
        .map(|p| (p.0.as_str(), p.1.as_str()))
}

/// Visit effective stored properties of one block in declaration order,
/// including any author property swallowed by a final Markdown quote (GH #895).
/// The third argument is the byte of the block at which that value stands: on the
/// last top-level row of its name, for each identity declaration on its own row.
/// None when that row does not hold the value as it is read. The `id` the block shows is
/// the last one visited, as the value in force of every field is. A `#+id:` line is no row
/// of the block's own, so it is left out. O(declarations and rows).
pub fn visit_block_properties<'a>(
    text: &'a BlockText,
    regions: &'a crate::block_regions::BlockRegions,
    (raw, org): (&str, bool),
    mut visit: impl FnMut(&'a str, &'a str, Option<usize>),
) {
    let mut fields = Fields::default();
    for (key, value) in declared_properties(text) {
        fields.push(key, value);
    }
    if !fields.slots.contains_key(crate::tine_keys::AUTHOR) {
        crate::swallowed_rows::visit_author_facet(regions, |k, v| fields.push(k, v));
    }
    let mut rows = vec![None; fields.rows.len()];
    let is_id =
        |(slot, (key, _)): (usize, &(&str, &str))| crate::authored::is_id(key).then_some(slot);
    let mut ids = fields.rows.iter().enumerate().filter_map(is_id);
    for row in regions.properties.iter().filter(|row| row.sheet_field) {
        let slot = if crate::authored::is_id(&row.key) {
            ids.next()
        } else {
            (fields.slots.get(&fold_property_key(&row.key))).copied()
        };
        if let Some(slot) = slot {
            rows[slot] = Some(row);
        }
    }
    let id_row = |row: &Option<&crate::block_regions::Property>, hash: bool| {
        row.is_some_and(|p| {
            crate::authored::is_id(&p.key) && crate::authored::hash_row(p, org) == hash
        })
    };
    let shown = regions.shown_id(raw, org);
    let at = rows.iter().position(|row| row.is_some() && *row == shown);
    if let (Some(at), Some(last)) = (at, rows.iter().rposition(|row| id_row(row, false))) {
        fields.rows.swap(at, last);
        rows.swap(at, last);
    }
    for ((key, value), row) in fields.rows.into_iter().zip(rows) {
        if id_row(&row, true) {
            continue;
        }
        // The value read keeps the odd spaces the row leaves out of its own.
        let start = row
            .filter(|row| value.trim() == row.value)
            .map(|row| row.value_range.0 - (value.len() - value.trim_start().len()));
        visit(key, value, start);
    }
}

/// Appends the block's fields as `,"properties":[[key, value, start], …]`, nothing when it has none. With `trees` each
/// also carries the tree of its value as a line of its own ([`BlockText::json`]), or null where that is the value as written.
pub fn push_properties(
    bundle: &mut String,
    text: &BlockText,
    regions: &crate::block_regions::BlockRegions,
    (raw, is_org): (&str, bool),
    trees: bool,
) {
    use lsdoc::ast::{Block, Inline};
    let json = |field: &(&str, &str, Option<usize>)| {
        serde_json::to_string(field).expect("strings and a number serialize")
    };
    let start = bundle.len();
    visit_block_properties(text, regions, (raw, is_org), |key, value, at| {
        let more = bundle.len() != start;
        bundle.push_str(if more { "," } else { ",\"properties\":[" });
        bundle.push_str(&json(&(key, value, at)));
        if trees {
            let line = BlockText::titled(value, text_format(is_org));
            let written = matches!(line.tree(), [Block::Bullet { marker: None, priority: None, size: None, inline, .. }]
                if matches!(&inline[..], [Inline::Plain { text, .. }] if text == value));
            bundle.pop();
            bundle.push(',');
            bundle.push_str(&if written {
                "null".to_string()
            } else {
                line.json()
            });
            bundle.push(']');
        }
    });
    if bundle.len() != start {
        bundle.push(']');
    }
}

/// What a reader of a block's drawn text needs, from one read: `{"blocks": tree, "properties": …}` with the tree and the
/// fields of the block's full read, each field with the tree of its value. O(block bytes).
pub fn shown_json(raw: &str, is_org: bool) -> String {
    let mut text = BlockText::titled(raw, text_format(is_org));
    let regions = crate::block_regions::from_blocks(raw, is_org, &text);
    if !is_org {
        crate::block_regions::strip_swallowed_rows(raw, &mut text);
    }
    let mut shown = ["{\"blocks\":", &text.json()].concat();
    push_properties(&mut shown, &text, &regions, (raw, is_org), true);
    shown.push('}');
    shown
}

/// One slot per field in authored order. Identity rows remain source evidence.
#[derive(Default)]
pub(crate) struct Fields<'a> {
    slots: std::collections::HashMap<String, usize>,
    rows: Vec<(&'a str, &'a str)>,
}

impl<'a> Fields<'a> {
    pub(crate) fn push(&mut self, key: &'a str, value: &'a str) {
        let slot = if crate::authored::is_id(key) {
            self.rows.len()
        } else {
            *self
                .slots
                .entry(fold_property_key(key))
                .or_insert(self.rows.len())
        };
        if slot == self.rows.len() {
            self.rows.push((key, value));
        } else {
            self.rows[slot].1 = value;
        }
    }

    /// The value in force of a folded `key`. O(1).
    pub(crate) fn value(&self, key: &str) -> Option<&'a str> {
        self.slots.get(key).map(|&slot| self.rows[slot].1)
    }

    pub(crate) fn pairs(self) -> Vec<(&'a str, &'a str)> {
        self.rows
    }
}

/// Borrow the effective value for a normalized key. Scans only the supplied block's
/// declarations and preserves the parser's value bytes.
pub(crate) fn declared_property_value<'a>(
    properties: impl Iterator<Item = (&'a str, &'a str)>,
    key: &str,
) -> Option<&'a str> {
    let key = folded_property_key_bytes(key);
    properties
        .filter_map(|(name, value)| {
            folded_property_key_bytes(name)
                .eq(key.clone())
                .then_some(value)
        })
        .last()
}

/// The effective list type, with the editor's value trimming. The scan is
/// confined to the supplied declarations, which may come from a cached parse.
fn list_type<'a>(properties: impl Iterator<Item = (&'a str, &'a str)>) -> Option<&'a str> {
    declared_property_value(properties, ORDER_LIST_KEY).map(js_trim)
}

/// Whether the own list declaration is numbered, without parsing again.
pub fn own_numbered<'a>(properties: impl Iterator<Item = (&'a str, &'a str)>) -> bool {
    list_type(properties) == Some(NUMBERED_LIST_TYPE)
}

/// OG-compatible inline references for one block body — the index path. Fed the
/// re-bulleted form (like OG) so a `TODO [#A]` marker/priority isn't mis-read as
/// a `#A` tag. Returns page names (original case) + UUID-gated block ids, each
/// sorted+deduped (`lsdoc::refs`). Tine layers tags::/alias::/namespace + rename
/// on top of this; `refs.rs` keeps that app-layer.
pub fn block_refs(raw: &str, is_org: bool) -> lsdoc::ast::Refs {
    BlockText::projected(raw, text_format(is_org)).1
}

/// The block's own list type, trimmed.
pub fn own_list_type(raw: &str, is_org: bool) -> Option<String> {
    let text = BlockText::titled(raw, text_format(is_org));
    list_type(declared_properties(&text)).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bound::block_content_start;
    use crate::BlockText;

    #[test]
    fn file_format_selects_the_text_grammar() {
        assert_eq!(text_format(false), Format::Markdown);
        assert_eq!(text_format(true), Format::Org);
    }

    /// The content start a caller without the read computes is the read's.
    #[test]
    fn content_start_is_the_reads() {
        for lead in [
            "",
            " ",
            "\t\n",
            "\u{feff}",
            "\u{85}",
            " \u{85}",
            "\u{3000}\r\n",
        ] {
            for body in ["", "x", "TODO a\nb", "é"] {
                let raw = format!("{lead}{body}");
                for format in [Format::Markdown, Format::Org] {
                    let read = BlockText::titled(&raw, format).positions().content_start();
                    assert_eq!(block_content_start(&raw), read, "{raw:?}");
                }
            }
        }
    }

    fn task(raw: &str, is_org: bool) -> Option<String> {
        match BlockText::titled(raw, text_format(is_org)).tree().first() {
            Some(Block::Bullet { marker, inline, .. } | Block::Heading { marker, inline, .. }) => {
                marker.clone().filter(|_| inline.is_empty())
            }
            _ => None,
        }
    }

    /// Structural edits put rows after the same title line, so a leading-blank
    /// bare task stays one through an id, a schedule and a user property, in
    /// both formats.
    #[test]
    fn a_bare_task_stays_a_task_through_row_edits() {
        use crate::block_regions::{edit, Edit};
        let todo = Some("TODO".to_string());
        let id = || Edit::Property {
            key: "id".into(),
            value: Some("6679-abc".into()),
            exact: false,
        };
        let scheduled = || Edit::Planning {
            which: "Scheduled".into(),
            value: Some("<2026-11-12 Thu>".into()),
        };
        let prop = || Edit::Property {
            key: "owner".into(),
            value: Some("me".into()),
            exact: false,
        };
        for (raw, is_org, request) in [
            ("\nTODO", true, id as fn() -> Edit),
            ("\nTODO", true, scheduled),
            ("\nTODO", false, id),
            ("\nTODO", false, scheduled),
            ("\nTODO", false, prop),
            ("\n\nTODO\n", false, id),
        ] {
            let after = edit(raw, is_org, request()).unwrap();
            assert!(
                after.trim_start().starts_with("TODO\n"),
                "{is_org} {raw:?} -> {after:?}"
            );
            assert_eq!(task(&after, is_org), todo, "{is_org} {raw:?} -> {after:?}");
        }
    }

    /// The title/metadata boundary is lsdoc's headline, so an empty Org title
    /// before its id drawer keeps the drawer as its own; Markdown and CRLF
    /// twins likewise, and rows after a title go after lsdoc's headline.
    #[test]
    fn rows_go_after_the_parsed_headline() {
        use crate::block_regions::{edit, parse, Edit};
        let fold = || Edit::Property {
            key: "collapsed".into(),
            value: Some("true".into()),
            exact: false,
        };
        for (raw, is_org, after) in [
            (
                "\n:PROPERTIES:\n:id: x\n:END:",
                true,
                "\n:PROPERTIES:\n:id: x\n:collapsed: true\n:END:",
            ),
            (
                "\r\n:PROPERTIES:\r\n:id: x\r\n:END:\r",
                true,
                "\r\n:PROPERTIES:\r\n:id: x\r\n:collapsed: true\r\n:END:\r",
            ),
            ("x\r", true, "x\r\n:PROPERTIES:\n:collapsed: true\n:END:"),
            ("x\r", false, "x\r\ncollapsed:: true"),
            (
                "\nTODO",
                true,
                "\nTODO\n:PROPERTIES:\n:collapsed: true\n:END:",
            ),
            ("\nTODO", false, "\nTODO\ncollapsed:: true"),
            (
                "title\nbody",
                true,
                "title\n:PROPERTIES:\n:collapsed: true\n:END:\nbody",
            ),
        ] {
            assert_eq!(
                parse(raw, is_org).id.map(|p| p.value),
                (raw.contains("id:")).then(|| "x".to_string()),
                "{raw:?}"
            );
            assert_eq!(
                edit(raw, is_org, fold()).unwrap(),
                after,
                "{is_org} {raw:?}"
            );
        }
        // An empty headline before an indented drawer: the drawer's line,
        // indentation included, is where metadata begins, so the drawer stays
        // the block's own and a fold updates it.
        for (raw, at) in [
            ("\n  :PROPERTIES:\n  :id: x\n  :END:\n", 1),
            ("\n\t:PROPERTIES:\n\t:id: x\n\t:END:", 1),
            ("\r\n  :PROPERTIES:\r\n  :id: x\r\n  :END:\r\n", 2),
        ] {
            assert_eq!(parse(raw, true).headline_end, Some(at), "{raw:?}");
            assert_eq!(
                parse(raw, true).id.map(|p| p.value).as_deref(),
                Some("x"),
                "{raw:?}"
            );
            let folded = edit(raw, true, fold()).unwrap();
            assert_eq!(folded.matches(":PROPERTIES:").count(), 1, "{folded:?}");
            let rows = parse(&folded, true);
            assert_eq!(rows.id.map(|p| p.value).as_deref(), Some("x"), "{folded:?}");
            assert!(folded.contains(":collapsed: true"), "{folded:?}");
        }
        // A titleless block's rows begin at the title: a new row joins the end
        // of the run, a schedule goes before it, and both stay readable.
        let owner = || Edit::Property {
            key: "owner".into(),
            value: Some("me".into()),
            exact: false,
        };
        let scheduled = || Edit::Planning {
            which: "Scheduled".into(),
            value: Some("<2026-11-12 Thu>".into()),
        };
        for (raw, is_org) in [
            ("id:: x\nfoo:: a", false),
            ("\nid:: x\nfoo:: a", false),
            (":PROPERTIES:\n:id: x\n:foo: a\n:END:", true),
        ] {
            let added = edit(raw, is_org, owner()).unwrap();
            let rows = parse(&added, is_org);
            let keys: Vec<_> = rows.properties.iter().map(|p| p.key.as_str()).collect();
            assert_eq!(keys, ["id", "foo", "owner"], "{added:?}");
            let planned = edit(raw, is_org, scheduled()).unwrap();
            let rows = parse(&planned, is_org);
            assert_eq!(rows.planning.len(), 1, "{planned:?}");
            assert_eq!(
                rows.id.map(|p| p.value).as_deref(),
                Some("x"),
                "{planned:?}"
            );
            assert_eq!(rows.properties.len(), 2, "{planned:?}");
        }
        // Most blocks carry no headline end of their own (their headline is
        // their first line), so their empty regions stay shared.
        for raw in [
            "",
            "x",
            "x\r",
            "title\nbody",
            "\nTODO",
            "TODO\r\n:PROPERTIES:\r\n:id: x\r\n:END:",
            // A title's trailing blanks and terminator are its own.
            "TODO \nbody",
            "TODO \t\r\nbody",
            "TODO \r",
            // A headline that already ends with its newline keeps it there:
            // a blank second line is the body's.
            "x\n\nbody",
            "x\r\n\r\nbody",
            "TODO\n \nbody",
            // A node at the title position is the title line.
            "#+TITLE: t\n:PROPERTIES:\n:id: x\n:END:",
            "> q\n:PROPERTIES:\n:id: x\n:END:",
        ] {
            assert_eq!(parse(raw, true).headline_end, None, "{raw:?}");
        }
        for raw in [
            "#+TITLE: t\nid:: x",
            "> q\nid:: x",
            "TODO \nbody",
            "## TODO \r\nbody",
            "x\n\nbody",
            "x\r\n\r\nbody",
        ] {
            assert_eq!(parse(raw, false).headline_end, None, "{raw:?}");
        }
        assert_eq!(
            parse("\nid:: x\ncollapsed:: true", false).headline_end,
            Some(1)
        );
        assert_eq!(
            parse("id:: x\ncollapsed:: true", false).headline_end,
            Some(0)
        );
        // An empty title before its rows: metadata begins at the title.
        assert_eq!(
            parse("\n:PROPERTIES:\n:id: x\n:END:", true).headline_end,
            Some(1)
        );
        assert_eq!(
            parse(":PROPERTIES:\n:id: x\n:END:", true).headline_end,
            Some(0)
        );
        assert_eq!(parse("\n:LOGBOOK:\n:END:", true).headline_end, Some(1));
    }

    /// `storable` as the model defines it: `typed` read as a row value, again
    /// until the read no longer changes.
    fn stable_read(typed: &str) -> String {
        let mut value = typed.to_string();
        while let Some(read) = read_back(&value).filter(|read| *read != value) {
            value = read;
        }
        value
    }

    /// Acceptance 11: the one-read-and-scan `storable` equals the
    /// repeat-until-stable definition on edges built from every character the
    /// parser skips or a trim drops, and from ones neither drops.
    #[test]
    fn storable_is_the_stable_read() {
        let pool = [
            "\u{1a}", "\u{a0}", "\u{feff}", "\u{b}", "\u{85}", "\t", " ", "\u{c}", "\u{3000}",
            "\u{2028}", "\u{2003}", ":", "a", "\\", "😀", "\r", "\n",
        ];
        let edges: Vec<String> = std::iter::once(String::new())
            .chain(pool.iter().map(|a| a.to_string()))
            .chain(
                pool.iter()
                    .flat_map(|a| pool.iter().map(move |b| format!("{a}{b}"))),
            )
            .collect();
        let cores = [
            "",
            "z",
            "#+tag:",
            "[a]",
            "x\u{1a}y",
            "s:: v",
            "\u{1a}\u{a0}\u{1a}z",
        ];
        let mut count = 0;
        for lead in &edges {
            for tail in &pool {
                for core in cores {
                    let typed = format!("{lead}{core}{tail}");
                    assert_eq!(storable(&typed), stable_read(&typed), "{typed:?}");
                    count += 1;
                }
            }
        }
        assert_eq!(count, 307 * 17 * 7);
    }

    /// Acceptance 11: `storable`, and both writers through it, parse a number
    /// of bytes linear in the value on the r9 review's witness, where each read
    /// exposes one more character to drop (the repeated read parsed once per
    /// character: 529-621 ms at n = 4096).
    #[test]
    fn storable_cost_is_linear() {
        use crate::block_regions::{edit, Edit};
        let typed = |n: usize| format!("{}{}", "\u{a0}\u{1a}".repeat(n), "z".repeat(n));
        let paths: [(&str, fn(&str)); 3] = [
            ("storable", |t| {
                std::hint::black_box(storable(t));
            }),
            ("page writer", |t| {
                let parts = ["old:: x\n".to_string()];
                std::hint::black_box(crate::block_regions::set_page_properties(
                    &parts,
                    false,
                    "old",
                    Some(t),
                ))
                .unwrap();
            }),
            ("block writer", |t| {
                let request = Edit::Property {
                    key: "old".into(),
                    value: Some(t.into()),
                    exact: false,
                };
                std::hint::black_box(edit("T\nold:: x", false, request)).unwrap();
            }),
        ];
        for (name, path) in paths {
            crate::block::assert_linear(name, |n| path(&typed(n)), 4096);
        }
        assert_eq!(storable(&typed(4096)), "z".repeat(4096));
    }
}

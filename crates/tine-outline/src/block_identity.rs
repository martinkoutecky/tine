//! Which id and fold a block claims, read as a reopened page reads them, and
//! the removal of an id row another block holds (what paste does to the block).
//!
//! The rule is over the block's parsed properties, every `Properties` node's
//! entries in order: the id is the first entry whose key, trimmed as Rust's
//! `str::trim` trims, is `id` (ASCII case-insensitive), none when that entry's
//! value is empty; the block is folded when the first `collapsed` entry's value
//! is exactly `true`. The native reader (the block index's authored id and a
//! document block's fold) asks [`authored_id`] and [`folded`] over the
//! properties it already parsed; [`read`] parses a raw block the way the
//! reopened page does, with its line endings normalized first.

use crate::block_text::{text_format, Coords};
use lsdoc::ast::{Block, EntrySyntax};
use tine_text::BlockText;

fn is_key(key: &str, name: &str) -> bool {
    key.trim().eq_ignore_ascii_case(name)
}

/// The block's id among its property entries `(key, value)` in order, and the
/// entry's position: the first `id` entry, none when its value is empty. O(entries).
fn id_entry<'a>(entries: impl IntoIterator<Item = (&'a str, &'a str)>) -> Option<(usize, &'a str)> {
    entries
        .into_iter()
        .enumerate()
        .find(|(_, (key, _))| is_key(key, "id"))
        .map(|(at, (_, value))| (at, value))
        .filter(|(_, value)| !value.is_empty())
}

/// [`id_entry`]'s value: the id the index keys the block by. O(entries).
pub fn authored_id<'a>(entries: impl IntoIterator<Item = (&'a str, &'a str)>) -> Option<&'a str> {
    id_entry(entries).map(|(_, value)| value)
}

/// Whether the block is folded: its first `collapsed` entry's value is exactly
/// `true`. O(entries).
pub fn folded<'a>(entries: impl IntoIterator<Item = (&'a str, &'a str)>) -> bool {
    entries
        .into_iter()
        .find(|(key, _)| is_key(key, "collapsed"))
        .is_some_and(|(_, value)| value == "true")
}

/// One read of a block's raw: its id, the raw line the id's entry sits on
/// (none when that entry shares its line with another entry or a drawer
/// delimiter), whether that entry is a drawer entry, and its fold.
struct Read {
    id: Option<String>,
    line: Option<usize>,
    drawer: bool,
    collapsed: bool,
}

/// Read `raw` as the reopened page reads the block: line endings normalized
/// (a raw line ends at CRLF, CR or LF, so normalized line i is raw line i),
/// then one parse. A raw that holds neither `id` nor `collapsed` in any ASCII
/// case has no such key, so it is not parsed. O(block bytes).
fn read(raw: &str, org: bool) -> Read {
    let none = Read {
        id: None,
        line: None,
        drawer: false,
        collapsed: false,
    };
    let lower = raw.to_ascii_lowercase();
    if !lower.contains("id") && !lower.contains("collapsed") {
        return none;
    }
    let text = tine_text::lf_form(raw);
    let parsed = BlockText::titled(&text, text_format(org));
    let coords = Coords::Block(parsed.positions());
    let line_of = |span| {
        coords.part(&text, span).map(|r| {
            text.as_bytes()[..r.0]
                .iter()
                .filter(|b| **b == b'\n')
                .count()
        })
    };
    // Each entry's key, value and span, and the line of every entry and drawer delimiter.
    let (mut entries, mut lines) = (Vec::new(), Vec::new());
    for block in parsed.tree() {
        if let Block::Properties {
            props,
            entries: spans,
            drawers,
            ..
        } = block
        {
            for (property, span) in props.iter().zip(spans) {
                entries.push((property.0.as_str(), property.1.as_str(), span));
                lines.push(line_of(span.line));
            }
            for d in drawers {
                lines.extend([line_of(d.open), line_of(d.close)]);
            }
        }
    }
    let collapsed = folded(entries.iter().map(|e| (e.0, e.1)));
    let Some((at, id)) = id_entry(entries.iter().map(|e| (e.0, e.1))) else {
        return Read { collapsed, ..none };
    };
    let span = entries[at].2;
    let line = line_of(span.line)
        .filter(|l| lines.iter().filter(|other| **other == Some(*l)).count() == 1);
    Read {
        id: Some(id.to_string()),
        line,
        drawer: span.syntax == EntrySyntax::Drawer,
        collapsed,
    }
}

/// A pasted block's final raw and what it claims: the id it claims (none when
/// it has none), the ids it claimed in turn while held ids were removed (the
/// last one is `id` when it has one), whether any row was removed, and its fold.
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct Pasted {
    pub raw: String,
    pub id: Option<String>,
    pub claims: Vec<String>,
    pub removed: bool,
    pub collapsed: bool,
}

/// `raw`'s lines: `(start, text end, end)` byte offsets, a line ending at
/// CRLF, CR or LF; the last line may have no terminator (`text end == end`).
/// O(bytes).
fn raw_lines(raw: &str) -> Vec<(usize, usize, usize)> {
    let bytes = raw.as_bytes();
    let (mut lines, mut start, mut at) = (Vec::new(), 0, 0);
    while at < bytes.len() {
        let width = match bytes[at] {
            b'\r' if bytes.get(at + 1) == Some(&b'\n') => 2,
            b'\r' | b'\n' => 1,
            _ => {
                at += 1;
                continue;
            }
        };
        lines.push((start, at, at + width));
        at += width;
        start = at;
    }
    if start < bytes.len() || lines.is_empty() {
        lines.push((start, bytes.len(), bytes.len()));
    }
    lines
}

/// Remove raw line `line` with its terminator (the one before it when it is
/// the last line and has none), and the drawer frame it leaves empty when
/// `drawer` and the lines around it are exactly `:PROPERTIES:` and `:END:`
/// (ASCII whitespace around them allowed). O(bytes).
fn remove_line(raw: &str, line: usize, drawer: bool) -> Option<String> {
    let lines = raw_lines(raw);
    if line >= lines.len() {
        return None;
    }
    let exact = |i: usize, frame: &str| {
        let (start, text_end, _) = lines[i];
        raw[start..text_end].trim_matches(|c: char| c.is_ascii_whitespace()) == frame
    };
    let framed = drawer
        && line > 0
        && line + 1 < lines.len()
        && exact(line - 1, ":PROPERTIES:")
        && exact(line + 1, ":END:");
    let (first, last) = if framed {
        (line - 1, line + 1)
    } else {
        (line, line)
    };
    let (mut start, end) = (lines[first].0, lines[last].2);
    if lines[last].1 == end && first > 0 {
        start = lines[first - 1].1;
    }
    let mut out = raw.to_string();
    out.replace_range(start..end, "");
    Some(out)
}

/// Paste's rule for one block's final raw: while the id it claims is
/// non-empty and `held` (asked with the id as read), remove the raw line that
/// id was read from, with its own terminator (the one before it for the last
/// line), and the drawer frame it leaves empty when both frame lines are
/// exact; then read the result again. No other byte is removed or changed,
/// and line terminators are never rewritten. Cost: one parse per removed row,
/// plus one (each round removes a line, so it ends); k held rows over n bytes
/// are O(k·n), and k is 0 or 1 on an ordinary paste.
pub fn paste(raw: &str, org: bool, held: &mut dyn FnMut(&str) -> bool) -> Pasted {
    let mut raw = raw.to_string();
    let mut claims = Vec::new();
    let mut removed = false;
    loop {
        let r = read(&raw, org);
        let Some(id) = r.id else {
            return Pasted {
                raw,
                id: None,
                claims,
                removed,
                collapsed: r.collapsed,
            };
        };
        claims.push(id.clone());
        let next = if held(&id) {
            r.line.and_then(|line| remove_line(&raw, line, r.drawer))
        } else {
            None
        };
        match next {
            Some(next) => {
                raw = next;
                removed = true;
            }
            None => {
                return Pasted {
                    raw,
                    id: Some(id),
                    claims,
                    removed,
                    collapsed: r.collapsed,
                }
            }
        }
    }
}

/// The block's id and fold as reopen reads them, removing nothing. O(block bytes).
pub fn claim(raw: &str, org: bool) -> Pasted {
    paste(raw, org, &mut |_| false)
}

//! TQL SPEC §4.2.1 pre-pass: rewrites the three non-SQL surface forms
//! (`@block`/`@page` anchors, `[[x]]`/`#x` page names, `-- ` disabled runs)
//! into SQLite expression text before [`sqlparser`] sees it.

use super::*;
use crate::tql_scan::{names_page, switched_off, unquoted_date, Piece, Scan};
use std::ops::Range;

// ---------------------------------------------------------------------------
// 4.2.1 Pre-pass
// ---------------------------------------------------------------------------

pub(super) struct PrePass {
    pub(super) sql: String,
    /// SQL byte boundaries mapped back to authored byte boundaries.
    pub(super) origins: Vec<usize>,
    pub(super) anchor: Anchor,
    /// The anchor token was the whole query: every row of the anchor.
    pub(super) empty: bool,
    /// Where `sql` starts inside the ORIGINAL text — `Some` only when the
    /// pre-pass rewrote NOTHING, so a byte offset into `sql` is also a byte
    /// offset into text the author actually typed.
    ///
    /// §4.3.2 makes spans presentation metadata, and §7.4's retained
    /// wrong-anchor leaf carries one. A span into desugared or run-lifted text
    /// would point at characters the user never wrote, so when the pre-pass
    /// rewrote anything this is `None` and the retained leaf is simply
    /// unspanned. Nothing downstream depends on the span: the frontend finds
    /// the retained leaves by walking the tree.
    pub(super) offset: Option<usize>,
}

pub(super) fn pre_pass(text: &str, diagnostics: &mut Vec<Diagnostic>) -> PrePass {
    let (anchor, rest, offset) = take_anchor(text);
    if rest.trim().is_empty() {
        return PrePass {
            sql: "true".to_string(),
            origins: vec![offset; 5],
            anchor,
            empty: true,
            offset: None,
        };
    }
    let mut problems = Vec::new();
    let sql = rewrite(&rest, true, &mut problems);
    let spanned = Cell::default();
    diagnostics.extend(problems.into_iter().map(|(at, diagnostic)| {
        let at = offset + at.start..offset + at.end;
        diagnostic.with_span(Some(Span::counted_from(text, &spanned, at)))
    }));
    let unchanged = sql.text == rest;
    PrePass {
        sql: sql.text,
        origins: sql.origins.iter().map(|origin| offset + origin).collect(),
        anchor,
        empty: false,
        offset: unchanged.then_some(offset),
    }
}

/// Step 1: a leading `@block` / `@page`, plus one following `and`.
pub(super) fn take_anchor(text: &str) -> (Anchor, String, usize) {
    let lead = text.len() - text.trim_start().len();
    let body = &text[lead..];
    let lower = body.to_ascii_lowercase();
    for (token, anchor) in [("@block", Anchor::Block), ("@page", Anchor::Page)] {
        if !lower.starts_with(token) {
            continue;
        }
        let after = &body[token.len()..];
        if after
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            continue;
        }
        let trimmed = after.trim_start();
        let skipped = after.len() - trimmed.len();
        let mut consumed = lead + token.len() + skipped;
        // `get`, not `[..3]`: a multibyte character at byte 3 is ordinary
        // query text, not a reason to panic (I-22).
        let rest = if trimmed
            .get(..3)
            .is_some_and(|word| word.eq_ignore_ascii_case("and"))
            && !trimmed[3..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            consumed += 3;
            &trimmed[3..]
        } else {
            trimmed
        };
        return (anchor, rest.to_string(), consumed);
    }
    (Anchor::Block, text.to_string(), 0)
}

/// SQL being written, with the authored byte each of its boundaries stands
/// for. A boundary between two parts belongs to the later one.
struct Sql {
    text: String,
    origins: Vec<usize>,
}

impl Sql {
    /// Authored text, as it stands.
    fn copy(&mut self, authored: &str, at: usize) {
        self.append(Sql {
            text: authored.to_string(),
            origins: (at..=at + authored.len()).collect(),
        });
    }

    /// Text that stands for the authored bytes `from..to`.
    fn write(&mut self, sql: &str, from: usize, to: usize) {
        let mut origins = vec![from; sql.len()];
        origins.push(to);
        self.append(Sql {
            text: sql.to_string(),
            origins,
        });
    }

    fn append(&mut self, part: Sql) {
        self.origins.pop();
        self.origins.extend(part.origins);
        self.text.push_str(&part.text);
    }
}

/// What stands where the query expects a condition or a connector next.
#[derive(Clone, Copy, PartialEq)]
enum Slot {
    /// Nothing yet: the start, or after a connector, `(` or `,`.
    Empty,
    /// Only switched-off lines.
    Off,
    /// Code.
    Full,
}

/// Step 2: a page name becomes `ref('x')`, whether it is a condition or a
/// value (the lowering knows by its place in the tree), and a run of `-- `
/// lines becomes one `off(…)` where it stands (Q12), so a run inside a group
/// is an operand of that group. `rows` is false for the text of such a run.
fn rewrite(text: &str, rows: bool, problems: &mut Vec<(Range<usize>, Diagnostic)>) -> Sql {
    let mut problem = |at: usize, end: usize, message: String, suggestions: Vec<String>| {
        let diagnostic = Diagnostic::new(DiagnosticKind::Syntax, message);
        let diagnostic = Diagnostic {
            suggestions,
            ..diagnostic
        };
        problems.push((at..end, diagnostic));
    };
    let mut out = Sql {
        text: String::with_capacity(text.len()),
        origins: vec![0],
    };
    let mut scan = Scan::new(text);
    let mut slot = Slot::Empty;
    // The latest connector of every open group.
    let mut joins: Vec<Option<&str>> = vec![None];
    // The first token below the switched-off lines the pass is among.
    let mut below = (0usize, "");
    let mut at = 0usize;
    while at < text.len() {
        let (piece, mut end) = scan.piece(at);
        let token = &text[at..end];
        match piece {
            // The filter has no place for a note: the line is kept as typed.
            Piece::Comment if !rows => {
                problem(at, end, "a note in a switched-off line".into(), vec![]);
            }
            Piece::Comment => {
                let (lines, last_end) = switched_off(text, at);
                if lines.is_empty() {
                    out.copy(token, at);
                    at = end;
                    continue;
                }
                end = last_end;
                if below.0 < end {
                    below = scan.clone().next_token(end);
                }
                let (own, off) = off_row(text, &lines);
                let (last, next_join) = (joins.pop().flatten(), connector(below.1));
                // Where the line stands for a condition, its own connector
                // joins nothing: taking it would regroup the active ones.
                let join = match slot {
                    Slot::Full => own.or(next_join).or(last),
                    Slot::Empty | Slot::Off => last.or(own).or(next_join),
                };
                let join = join.unwrap_or("and");
                // Its own line may have been the first of the group: then the
                // condition after it has no connector of its own.
                let follows =
                    slot != Slot::Full && next_join.is_none() && !matches!(below.1, "" | ")" | ",");
                joins.push(if follows || slot != Slot::Empty {
                    Some(join)
                } else {
                    last
                });
                if slot != Slot::Empty {
                    out.write(&format!("{join} "), at, at);
                }
                out.append(off);
                if follows {
                    out.write(&format!(" {join} "), end, end);
                } else if slot == Slot::Empty {
                    slot = Slot::Off;
                }
            }
            Piece::Link | Piece::Tag => {
                let has_end = !token.contains("[[") || token.contains("]]");
                let name = match piece {
                    _ if !has_end => None,
                    Piece::Link => Some(token[2..token.len() - 2].to_string()),
                    // `[[]]` alone is the text of a tag, and no name.
                    _ => tine_text::tags::tag_name(token).filter(|name| !name.contains("[[")),
                };
                if let Some(name) = name.filter(|name| names_page(name)) {
                    let name = crate::print::sql_string(&name);
                    out.write(&format!("ref({name})"), at, end);
                } else {
                    let message = if has_end {
                        format!("`{token}` names no page")
                    } else {
                        "a page reference opened with `[[` is never closed".to_string()
                    };
                    problem(at, end, message, Vec::new());
                    out.copy(token, at);
                }
                slot = Slot::Full;
            }
            Piece::Quoted | Piece::Code => {
                match token {
                    "(" => joins.push(None),
                    ")" => drop(joins.pop()),
                    // The author reaching for an anchor in the wrong place.
                    "@" => problem(at, end, "the anchor goes first".to_string(), Vec::new()),
                    // `today` is a vocabulary identifier; every other relative
                    // date is quoted. `-7d` would be arithmetic on a name.
                    "-" | "+" => {
                        if let Some(end) = unquoted_date(text, at) {
                            let date = &text[at..end];
                            problem(
                                at,
                                end,
                                format!("`{date}` is a relative date and must be quoted"),
                                vec![format!("quote relative dates: '{date}'")],
                            );
                        }
                    }
                    _ => {}
                }
                if let (Some(word), Some(join)) = (connector(token), joins.last_mut()) {
                    *join = Some(word);
                }
                if connector(token).is_some() || matches!(token, "(" | ",") {
                    slot = Slot::Empty;
                } else if !token.trim().is_empty() {
                    slot = Slot::Full;
                }
                out.copy(token, at);
            }
        }
        at = end;
    }
    out
}

/// The connector a run of switched-off lines begins with, and the run as
/// `off(…)`. It is read apart from the text around it: an open quote or
/// bracket in it cannot swallow the next active line (§4.2.1, §4.3.2 R4).
fn off_row(text: &str, lines: &[Range<usize>]) -> (Option<&'static str>, Sql) {
    let authored: Vec<&str> = lines.iter().map(|line| &text[line.clone()]).collect();
    let payload = authored.join("\n");
    let places: Vec<usize> = lines.iter().flat_map(|l| l.start..=l.end).collect();
    let (own, body) = split_connector(&payload);
    let places = &places[payload.len() - body.len()..];
    let (from, to) = (places[0], places[body.len()]);
    let mut problems = Vec::new();
    let mut inner = rewrite(body, false, &mut problems);
    for origin in &mut inner.origins {
        *origin = places[*origin];
    }
    // A forbidden shape (`@page` placeholder, subquery, …) parses but would
    // fail the WHOLE query's shape check, so it counts as malformed too.
    let parses = problems.is_empty()
        && parse_expr_guarded(&inner.text)
            .is_ok_and(|expr| reject_forbidden_shapes(&expr).is_none());
    let mut off = Sql {
        text: String::new(),
        origins: vec![from],
    };
    off.write("off(", from, from);
    if parses {
        off.append(inner);
    } else {
        // **Captured, never `off(false)` (§4.2.1, R4)**: the capsule keeps the
        // exact bytes, so a save and reopen returns the same broken row.
        let kind = DiagnosticKind::Syntax.capsule_name();
        let capsule = format!("raw_hex('{kind}', '{}')", encode_raw_hex(body));
        off.write(&capsule, from, to);
    }
    off.write(")", to, to);
    // The parser names the line of an error: the lines below keep theirs.
    let kept = off.text.matches('\n').count();
    off.write(&"\n".repeat(lines.len().saturating_sub(kept + 1)), to, to);
    (own, off)
}

fn connector(word: &str) -> Option<&'static str> {
    (["and", "or"].into_iter()).find(|known| word.eq_ignore_ascii_case(known))
}

fn split_connector(payload: &str) -> (Option<&'static str>, &str) {
    let split = payload.split_once(|c: char| c.is_ascii_whitespace());
    match split.map(|(word, rest)| (connector(word), rest)) {
        Some((Some(word), rest)) => (Some(word), rest.trim_start()),
        _ => (None, payload),
    }
}

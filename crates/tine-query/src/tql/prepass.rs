//! TQL SPEC §4.2.1 pre-pass: rewrites the three non-SQL surface forms
//! (`@block`/`@page` anchors, `[[x]]`/`#x` page names, `-- ` disabled runs)
//! into SQLite expression text before [`sqlparser`] sees it.

use super::*;
use crate::tql_scan::{
    has_note, names_page, page_ref, switched_off, tag_parts, unquoted_date, Piece, Scan,
};
use std::collections::VecDeque;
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
    /// What is wrong with the text itself, and the authored bytes it is about.
    pub(super) problems: Problems,
}

pub(super) type Problems = VecDeque<(Range<usize>, Diagnostic)>;

pub(super) fn pre_pass(text: &str) -> PrePass {
    let (anchor, rest, offset) = take_anchor(text);
    if rest.trim().is_empty() {
        return PrePass {
            sql: "true".to_string(),
            origins: vec![offset; 5],
            anchor,
            empty: true,
            problems: Problems::new(),
        };
    }
    let mut problems = Problems::new();
    let sql = rewrite(&rest, &mut problems);
    let spanned = Cell::default();
    for (at, diagnostic) in &mut problems {
        *at = offset + at.start..offset + at.end;
        diagnostic.span = Some(Span::counted_from(text, &spanned, at.clone()));
    }
    PrePass {
        sql: sql.text,
        origins: sql.origins.iter().map(|origin| offset + origin).collect(),
        anchor,
        empty: false,
        problems,
    }
}

/// Step 1: a leading `@block` / `@page`, plus one following `and`.
pub(crate) fn take_anchor(text: &str) -> (Anchor, String, usize) {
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
#[derive(Default)]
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

/// What stands before the next token.
#[derive(Clone, Copy, PartialEq)]
enum Slot {
    /// Nothing: the start of the query, of a group or of an argument.
    Start,
    /// A connector.
    Joined,
    /// `not`, which takes the next condition whether it is switched off or not.
    Not,
    /// Switched-off lines only, since the start (`joined` false) or since a
    /// connector the active query still needs for its next condition.
    Off { joined: bool },
    /// A condition.
    Full,
}

/// Step 2: a page name becomes `ref('x')`, whether it is a condition or a
/// value (the lowering knows by its place in the tree), and a run of `-- `
/// lines becomes one `off(…)` where it stands (Q12), so a run inside a group
/// is an operand of that group. A line keeps the connector written on it; one is
/// added where only a line parts two conditions.
fn rewrite(text: &str, problems: &mut Problems) -> Sql {
    let problem = |at: Range<usize>, message: String, suggestions: Vec<String>| {
        let diagnostic = Diagnostic::new(DiagnosticKind::Syntax, message);
        let diagnostic = Diagnostic {
            suggestions,
            ..diagnostic
        };
        (at, diagnostic)
    };
    let mut out = Sql {
        text: String::with_capacity(text.len()),
        origins: vec![0],
    };
    let mut scan = Scan::new(text);
    let mut slot = Slot::Start;
    // The latest connector of every open group.
    let mut joins: Vec<Option<&str>> = vec![None];
    // The first token below the switched-off lines the pass is among.
    let mut below = (0usize, "");
    let mut at = 0usize;
    while at < text.len() {
        let (piece, mut end) = scan.piece(at);
        let token = &text[at..end];
        let code = piece != Piece::Comment && !token.trim().is_empty();
        if code && matches!(slot, Slot::Off { .. }) && begins_condition(token) {
            let join = joins.last().copied().flatten().unwrap_or("and");
            out.write(&format!("{join} "), at, at);
        }
        match piece {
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
                let (own, off) = off_row(text, &lines, problems);
                let (last, next_join) = (joins.pop().flatten(), connector(below.1));
                let join = match slot {
                    // Nothing before it to join.
                    Slot::Start | Slot::Joined | Slot::Not => None,
                    // The next condition has only the connector above the
                    // lines: another one here would regroup the active query.
                    Slot::Off { joined: true } if begins_condition(below.1) => last,
                    _ => own.or(next_join).or(last).or(Some("and")),
                };
                if let Some(join) = join {
                    out.write(&format!("{join} "), at, at);
                }
                joins.push(join.or(last).or(own));
                out.append(off);
                slot = match slot {
                    Slot::Start => Slot::Off { joined: false },
                    Slot::Joined => Slot::Off { joined: true },
                    Slot::Not => Slot::Full,
                    slot => slot,
                };
            }
            Piece::Link | Piece::Tag => {
                // `like[[a]]`: the word before it stays a word.
                let glued = out
                    .text
                    .ends_with(|c: char| c.is_alphanumeric() || c == '_');
                if glued {
                    out.write(" ", at, at);
                }
                match page_named(piece, token) {
                    Ok(name) => {
                        let name = crate::print::sql_string(&name);
                        out.write(&format!("ref({name})"), at, end);
                    }
                    Err(message) => {
                        problems.push_back(problem(at..end, message, vec![]));
                        // Refused wherever it stands, with the condition around it.
                        out.write("unnamed()", at, end);
                    }
                }
                slot = Slot::Full;
            }
            Piece::Quoted | Piece::Code => {
                match token {
                    "(" => joins.push(None),
                    ")" => drop(joins.pop()),
                    // The author reaching for an anchor in the wrong place.
                    "@" => {
                        problems.push_back(problem(at..end, "the anchor goes first".into(), vec![]))
                    }
                    // `today` is a vocabulary identifier; every other relative
                    // date is quoted. `-7d` would be arithmetic on a name.
                    "-" | "+" => {
                        if let Some(end) = unquoted_date(text, at) {
                            let date = &text[at..end];
                            let message = format!("`{date}` is a relative date and must be quoted");
                            let help = vec![format!("quote relative dates: '{date}'")];
                            problems.push_back(problem(at..end, message, help));
                        }
                    }
                    _ => {}
                }
                if let Some(last) = joins.last_mut() {
                    *last = match token {
                        "," => None,
                        _ => connector(token).or(*last),
                    };
                }
                slot = match token {
                    "(" | "," => Slot::Start,
                    _ if connector(token).is_some() => Slot::Joined,
                    _ if token.eq_ignore_ascii_case("not") => Slot::Not,
                    _ if code => Slot::Full,
                    _ => slot,
                };
                if code || token.is_ascii() {
                    out.copy(token, at);
                } else {
                    // SQL knows no other white space.
                    out.write(" ", at, end);
                }
            }
        }
        at = end;
    }
    out
}

/// The connector a run of switched-off lines begins with, and the run as `off(…)`. It is read apart from the text around it: an open quote or
/// bracket in it cannot swallow the next active line (§4.2.1, §4.3.2 R4).
fn off_row(
    text: &str,
    lines: &[Range<usize>],
    problems: &mut Problems,
) -> (Option<&'static str>, Sql) {
    let authored: Vec<&str> = lines.iter().map(|line| &text[line.clone()]).collect();
    let payload = authored.join(" ");
    let places: Vec<usize> = lines.iter().flat_map(|l| l.start..=l.end).collect();
    let (own, body) = split_connector(&payload);
    let places = &places[payload.len() - body.len()..];
    let (from, to) = (places[0], places[body.len()]);
    let mut found = Problems::new();
    let mut inner = rewrite(body, &mut found);
    for origin in &mut inner.origins {
        *origin = places[*origin];
    }
    // A forbidden shape (`@page` placeholder, subquery, …) parses but would
    // fail the WHOLE query's shape check, so it counts as malformed too.
    // The filter has no place for a note either: the line is kept as typed.
    let parses = !has_note(body)
        && parse_expr_guarded(&inner.text)
            .is_ok_and(|(expr, _)| reject_forbidden_shapes(&expr).is_none());
    let mut off = Sql {
        origins: vec![from],
        text: String::new(),
    };
    off.write("off(", from, from);
    if parses {
        off.append(inner);
        let authored = |at: Range<usize>| places[at.start]..places[at.end];
        problems.extend(found.into_iter().map(|(at, what)| (authored(at), what)));
    } else {
        // **Captured, never `off(false)` (§4.2.1, R4)**: the capsule keeps the
        // exact bytes, so a save and reopen returns the same broken row.
        off.write(&capsule(body, DiagnosticKind::Syntax), from, to);
    }
    off.write(")", to, to);
    // The parser names the line of an error: the lines below keep theirs.
    let kept = off.text.matches('\n').count();
    off.write(&"\n".repeat(lines.len().saturating_sub(kept + 1)), to, to);
    (own, off)
}

/// `text`, which cannot stand in a query by itself, as the call that keeps its
/// exact bytes and why it was refused (§4.3.2).
pub(crate) fn capsule(text: &str, kind: DiagnosticKind) -> String {
    let kind = kind.capsule_name();
    format!("raw_hex('{kind}', '{}')", encode_raw_hex(text))
}

/// The whole text of a query that its macro cannot hold as typed: one capsule
/// and nothing else, not even the anchor every printed query begins with.
pub(crate) fn carried(text: &str) -> String {
    capsule(text, DiagnosticKind::Syntax)
}

/// The text that [`carried`] wrote as `form`, or none when `form` is itself the text.
pub(crate) fn as_carried(form: &str) -> Option<String> {
    let hex = form
        .strip_prefix("raw_hex('syntax', '")?
        .strip_suffix("')")?;
    let (_, text) = decode_raw_hex("syntax", hex).ok()?;
    (carried(&text) == form).then_some(text)
}

/// The page a [`Piece::Link`] or [`Piece::Tag`] names, or what is wrong with it.
fn page_named(piece: Piece, token: &str) -> Result<String, String> {
    let read = match piece {
        Piece::Tag => tag_parts(token),
        _ => (token.strip_suffix("]]")).map(|link| (link[2..].to_string(), token.len())),
    };
    let left = match read {
        Some((name, end)) if end == token.len() && names_page(&name) => return Ok(name),
        Some((name, end)) if end < token.len() => Some((name, end)),
        _ if token.contains("[[") && !token.contains("]]") => {
            return Err("a page reference opened with `[[` is never closed".to_string());
        }
        _ => None,
    };
    // The page the author may have meant: all of it is the name.
    let whole = match &left {
        Some((name, end)) if token.starts_with("#[[") => format!("{name}{}", &token[*end..]),
        _ => token.trim_start_matches('#').to_string(),
    };
    let link = page_ref(&whole);
    let link = (link.starts_with("[[") && !whole.contains("[[")).then(|| format!("`#{link}`"));
    Err(match (left, link) {
        (Some((_, end)), link) => {
            let (tag, left) = token.split_at(end);
            let ways = link.map_or(String::new(), |link| format!("{link} or "));
            format!("`{left}` is left over after the tag `{tag}`: write {ways}`{tag}`")
        }
        (None, Some(link)) if piece == Piece::Tag => {
            format!("`{token}` names no page: write {link}")
        }
        _ => format!("`{token}` names no page"),
    })
}

/// Whether a condition begins with `token`, the next one of the query.
fn begins_condition(token: &str) -> bool {
    connector(token).is_none() && !matches!(token, "" | ")" | ",")
}

fn connector(word: &str) -> Option<&'static str> {
    (["and", "or"].into_iter()).find(|known| word.eq_ignore_ascii_case(known))
}

fn split_connector(payload: &str) -> (Option<&'static str>, &str) {
    let split = payload.split_once(char::is_whitespace);
    match split.map(|(word, rest)| (connector(word), rest)) {
        Some((Some(word), rest)) => (Some(word), rest.trim_start()),
        _ => (None, payload),
    }
}

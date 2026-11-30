//! Which id and fold a block claims, read as a reopened page reads them, and
//! what paste does to a pasted block whose id another block holds.
//!
//! The rule is over the block's parsed properties, every `Properties` node's
//! entries in order: the id is the first entry whose key, trimmed as Rust's
//! `str::trim` trims, is `id` (ASCII case-insensitive), none when that entry's
//! value is empty; the block is folded when the first `collapsed` entry's value
//! is exactly `true`. The native reader (the block index's authored id and a
//! document block's fold) asks [`authored_id`] and [`folded`] over the
//! properties it already parsed; [`claim`] parses a raw block the way the
//! reopened page does, with its line endings normalized first. Which bytes are
//! a line and its terminator is `tine_text`'s [`Layout`] answer.
//!
//! A paste ([`plan`]) reads each block's final raw once; when the id it claims
//! is held, the row it came from is removed once and the block is read once
//! more; a block still holding a held id then refuses the whole paste.

use crate::block_text::{text_format, Coords};
use lsdoc::ast::{Block, EntrySyntax};
use std::cell::Cell;
use std::collections::HashSet;
use tine_text::{BlockText, Layout};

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

thread_local! {
    static PARSES: Cell<usize> = const { Cell::new(0) };
}

/// How many raws this thread has parsed to read a claim: the cost counter
/// paste's tests read. O(1).
pub fn parses() -> usize {
    PARSES.with(Cell::get)
}

/// What a block claims, read as reopen reads it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Claim {
    /// The id the block claims; none when it has none.
    pub id: Option<String>,
    /// Whether it is folded.
    pub collapsed: bool,
    /// Where the id's entry sits.
    at: At,
    /// Whether that entry is a drawer entry.
    drawer: bool,
    /// The hash of the raw read, so a claim is reused only on the same bytes.
    raw: u64,
}

/// Where a claimed id's entry sits in the raw paste was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum At {
    /// Its own line, line `0` of the pasted raw.
    Line(usize),
    /// A line a kernel step added (the reused host's metadata).
    Added,
    /// A line shared with another entry or a drawer delimiter, or a line no
    /// step reports: no one removal drops exactly this entry.
    Unknown,
}

/// FNV-1a over `raw`'s bytes. O(bytes).
fn hash(raw: &str) -> u64 {
    raw.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A raw built from a pasted raw `P` by the kernel's steps, and for each of its
/// lines the line of `P` it came from (none for a line a step added); `from`
/// is none when the steps did not keep every line of `P`.
pub struct Built {
    pub raw: String,
    from: Option<Vec<Option<usize>>>,
}

impl Built {
    /// `p` itself. O(bytes).
    pub fn same(p: &str, org: bool) -> Self {
        let lines = Layout::preamble_only(p, text_format(org)).lines().len();
        Built {
            raw: p.to_string(),
            from: Some((0..lines).map(Some).collect()),
        }
    }

    /// `raw`, built from `p` by steps that only add whole lines (the reused
    /// host's metadata, the inherited list type): `p`'s lines are `raw`'s
    /// longest common prefix of lines and then its common suffix, the lines
    /// between them added. O(bytes).
    pub fn from_steps(p: &str, raw: String, org: bool) -> Self {
        let format = text_format(org);
        let (a, b) = (
            Layout::preamble_only(p, format),
            Layout::preamble_only(&raw, format),
        );
        let (n, m) = (a.lines().len(), b.lines().len());
        let same =
            |i: usize, j: usize| p[a.line(i).start..a.end(i)] == raw[b.line(j).start..b.end(j)];
        let mut prefix = 0;
        while prefix < n.min(m) && same(prefix, prefix) {
            prefix += 1;
        }
        let mut suffix = 0;
        while suffix < (n - prefix).min(m - prefix) && same(n - 1 - suffix, m - 1 - suffix) {
            suffix += 1;
        }
        let from = (prefix + suffix == n).then(|| {
            (0..m)
                .map(|j| match j {
                    j if j < prefix => Some(j),
                    j if j >= m - suffix => Some(j + n - m),
                    _ => None,
                })
                .collect()
        });
        Built { raw, from }
    }
}

/// Whether `raw` holds `word` in any ASCII case. O(bytes).
fn mentions(raw: &str, word: &str) -> bool {
    raw.as_bytes()
        .windows(word.len())
        .any(|w| w.eq_ignore_ascii_case(word.as_bytes()))
}

/// What `built` claims, with where its id's entry sits in the raw it was built
/// from: the parse of the raw's [`tine_text::lf_form`], whose line indices
/// ([`Layout::line_at`]) are the raw's. One parse ([`parses`]) plus O(bytes);
/// none when the raw holds neither `id` nor `collapsed` in any case.
fn read(built: &Built, org: bool) -> Claim {
    let raw = hash(&built.raw);
    let mut claim = Claim {
        id: None,
        collapsed: false,
        at: At::Unknown,
        drawer: false,
        raw,
    };
    if !mentions(&built.raw, "id") && !mentions(&built.raw, "collapsed") {
        return claim;
    }
    PARSES.with(|n| n.set(n.get() + 1));
    let text = tine_text::lf_form(&built.raw);
    let parsed = BlockText::titled(&text, text_format(org));
    let tree = parsed.tree();
    let props = || {
        tree.iter()
            .flat_map(|block| match block {
                Block::Properties { props, entries, .. } => Some(props.iter().zip(entries)),
                _ => None,
            })
            .flatten()
    };
    claim.collapsed = folded(props().map(|(p, _)| (p.0.as_str(), p.1.as_str())));
    let Some((index, id)) = id_entry(props().map(|(p, _)| (p.0.as_str(), p.1.as_str()))) else {
        return claim;
    };
    claim.id = Some(id.to_string());
    let Some((_, span)) = props().nth(index) else {
        return claim;
    };
    claim.drawer = span.syntax == EntrySyntax::Drawer;
    let layout = Layout::preamble_only(&text, text_format(org));
    let coords = Coords::Block(parsed.positions());
    let line_of = |span| coords.part(&text, span).map(|r| layout.line_at(r.0));
    let Some(line) = line_of(span.line) else {
        return claim;
    };
    // The entry is alone on its line: no other entry or drawer delimiter.
    let on = |l: Option<usize>| usize::from(l == Some(line));
    let shared = props().map(|(_, e)| on(line_of(e.line))).sum::<usize>()
        + tree
            .iter()
            .flat_map(|block| match block {
                Block::Properties { drawers, .. } => Some(drawers),
                _ => None,
            })
            .flatten()
            .map(|d| on(line_of(d.open)) + on(line_of(d.close)))
            .sum::<usize>();
    if shared == 1 {
        claim.at = built
            .from
            .as_ref()
            .and_then(|from| from.get(line))
            .map_or(At::Unknown, |p| p.map_or(At::Added, At::Line));
    }
    claim
}

/// The block's id and fold as reopen reads them. One parse, O(block bytes).
pub fn claim(raw: &str, org: bool) -> Claim {
    read(&Built::same(raw, org), org)
}

/// `p` without line `line` and its terminator (the one before it when it is
/// the last line and has none), and without the drawer frame it leaves empty
/// when `drawer` and the lines around it are exactly `:PROPERTIES:` and
/// `:END:` (ASCII whitespace around them allowed). O(bytes).
fn without_line(p: &str, line: usize, drawer: bool, org: bool) -> String {
    let layout = Layout::preamble_only(p, text_format(org));
    let n = layout.lines().len();
    let exact = |i: usize, frame: &str| {
        p[layout.line(i).start..layout.end(i)].trim_matches(|c: char| c.is_ascii_whitespace())
            == frame
    };
    let framed = drawer
        && line > 0
        && line + 1 < n
        && exact(line - 1, ":PROPERTIES:")
        && exact(line + 1, ":END:");
    let (first, last) = if framed {
        (line - 1, line + 1)
    } else {
        (line, line)
    };
    let mut range = layout.line(first).start..layout.line(last).end;
    if layout.end(last) == range.end && first > 0 {
        range.start = layout.end(first - 1);
    }
    let mut out = p.to_string();
    out.replace_range(range, "");
    out
}

/// One paste's ids between its asks: the ids known to be held and those
/// already asked (both lower case), and each block's claims read so far, kept
/// so that no block is read twice. A caller fills `held` and `asked`; the
/// rest is [`plan`]'s.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Lookups {
    #[serde(default)]
    pub held: Vec<String>,
    #[serde(default)]
    pub asked: Vec<String>,
    #[serde(default)]
    first: Vec<Claim>,
    #[serde(default)]
    second: Vec<Option<Claim>>,
}

/// One pasted block as paste writes it: its raw before the kernel's steps
/// (`P` with at most one row removed), the raw the steps built from it, what
/// it claims, and whether a row was removed.
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct Pasted {
    pub raw: String,
    pub built: String,
    pub id: Option<String>,
    pub collapsed: bool,
    pub removed: bool,
}

/// What [`plan`] answers.
#[derive(Debug, PartialEq)]
pub enum Plan {
    /// Ask whether these ids (lower case, each once) are held, add the answer
    /// to [`Lookups`] and plan again.
    Lookup(Vec<String>),
    /// A block still claims a held id after its one removal (or its held row
    /// cannot be removed alone): nothing may be pasted.
    Refused,
    /// Every block, in the order given.
    Pasted(Vec<Pasted>),
}

/// The id a claim read from a pasted line (not from a line a step added).
fn pasted_id(c: &Claim) -> Option<&str> {
    c.id.as_deref().filter(|_| c.at != At::Added)
}

/// Paste's rule for the blocks `raws` of one paste, in document order (a block
/// before its children). Block `i`'s final raw is `build(i, raw)` (the raw as
/// it is, or the kernel's steps). An id is held when `holds` says so (holders
/// the caller knows, lower case), `lookups.held` lists it, or an earlier block
/// of the paste claims it. When a block's id is held, the row it came from is
/// removed from the raw (never a line a step added: an id read from one is the
/// block's claim), the raw is built and read again; a held id again refuses
/// the paste. With `asks`, an id neither held nor in `lookups.asked` is asked
/// about first: once for the blocks' first claims, once more only for ids that
/// first appear in a second read. None when a build fails. Cost: at most two reads per block over all
/// the asks ([`parses`]); per call, one build of each raw and one more of a
/// raw whose row is removed, each O(block bytes); O(blocks) set lookups.
pub fn plan(
    raws: &[&str],
    org: bool,
    build: &mut dyn FnMut(usize, &str) -> Option<Built>,
    holds: &mut dyn FnMut(&str) -> bool,
    lookups: &mut Lookups,
    asks: bool,
) -> Option<Plan> {
    let mut built = Vec::with_capacity(raws.len());
    let fresh = lookups.first.len() != raws.len();
    if fresh {
        lookups.first.clear();
        lookups.second = vec![None; raws.len()];
    }
    for (i, raw) in raws.iter().enumerate() {
        let b = build(i, raw)?;
        if fresh {
            lookups.first.push(read(&b, org));
        } else if lookups.first[i].raw != hash(&b.raw) {
            lookups.first[i] = read(&b, org);
            lookups.second[i] = None;
        }
        built.push(b.raw);
    }
    let held: HashSet<String> = lookups.held.iter().cloned().collect();
    let asked: HashSet<String> = lookups.asked.iter().cloned().collect();
    let mut known = |id: &str| held.contains(id) || holds(id);
    let mut ask: Vec<String> = Vec::new();
    for c in &lookups.first {
        if let Some(id) = pasted_id(c).map(str::to_lowercase) {
            if asks && !asked.contains(&id) && !ask.contains(&id) && !known(&id) {
                ask.push(id);
            }
        }
    }
    if !ask.is_empty() {
        return Some(Plan::Lookup(ask));
    }
    let mut claims = HashSet::new();
    let mut out = Vec::with_capacity(raws.len());
    for (i, (raw, built)) in raws.iter().zip(built).enumerate() {
        let first = lookups.first[i].clone();
        let held_first = pasted_id(&first)
            .map(str::to_lowercase)
            .is_some_and(|id| claims.contains(&id) || known(&id));
        if !held_first {
            claims.extend(first.id.as_ref().map(|id| id.to_lowercase()));
            out.push(Pasted {
                raw: raw.to_string(),
                built,
                id: first.id,
                collapsed: first.collapsed,
                removed: false,
            });
            continue;
        }
        let At::Line(line) = first.at else {
            return Some(Plan::Refused);
        };
        let shorter = without_line(raw, line, first.drawer, org);
        let again = build(i, &shorter)?;
        let second = match &lookups.second[i] {
            Some(c) if c.raw == hash(&again.raw) => c.clone(),
            _ => read(&again, org),
        };
        lookups.second[i] = Some(second.clone());
        if let Some(id) = pasted_id(&second).map(str::to_lowercase) {
            if claims.contains(&id) || known(&id) {
                return Some(Plan::Refused);
            }
            if asks && !asked.contains(&id) && !ask.contains(&id) {
                ask.push(id);
            }
        }
        claims.extend(second.id.as_ref().map(|id| id.to_lowercase()));
        out.push(Pasted {
            raw: shorter,
            built: again.raw,
            id: second.id,
            collapsed: second.collapsed,
            removed: true,
        });
    }
    Some(if ask.is_empty() {
        Plan::Pasted(out)
    } else {
        Plan::Lookup(ask)
    })
}

//! Where mathematics stands in a text (chapter 03), as Logseq shows it: `$…$`, `$$…$$`, `\(…\)`, `\[…\]`, `\begin{…}` … and
//! Org's export block for LaTeX. The parser says what is one; so a formula in code, or a price in dollars, is none. The
//! formulas of a table's columns (chapter 09) are another thing.
use crate::meaning::own;
use crate::slots::{Met, Slot, SlotKind};
use lsdoc::ast::{self, Inline, Span};
use std::ops::Range;

/// What the walk has met, if it is a formula.
pub(crate) fn formula(met: Met<'_>, text: &str) -> Option<Slot> {
    match met {
        // within a sentence it has the size of the sentence, also between `$$`: so does Logseq
        Met::Words(Inline::Latex { body, span: Some(span), .. }) => part(text, *span, body, false),
        // with words beside it on its line it stands within a sentence
        Met::Block(ast::Block::DisplayedMath { text: tex, span: Some(span), .. }) => {
            part(text, *span, tex, true).map(|slot| if is_alone(text, &slot) { slot } else { within(slot) })
        }
        Met::Block(ast::Block::LatexEnv { content, span: Some(span), .. }) => environment(text, *span, content),
        Met::Block(ast::Block::Export { name, content, span: Some(span), .. })
            if name.eq_ignore_ascii_case("latex") =>
        {
            part(text, *span, content, true)
        }
        _ => None,
    }
}

/// No words on its lines: before it only what begins a line of a quote or a list.
fn is_alone(text: &str, slot: &Slot) -> bool {
    let ahead = text.get(..slot.from).and_then(|t| t.rsplit('\n').next()).unwrap_or_default();
    let behind = text.get(slot.to..).and_then(|t| t.split('\n').next()).unwrap_or_default();
    let ahead = ahead.trim_matches(|c: char| c == '>' || c.is_whitespace());
    // the sign of an entry of a list, and its box
    let ahead = ["[ ]", "[x]", "[X]"].iter().find_map(|tick| ahead.strip_suffix(tick)).unwrap_or(ahead).trim_end();
    let number = ahead.trim_start_matches(|c: char| c.is_ascii_digit());
    let is_entry = ["-", "*", "+"].contains(&ahead) || number.len() < ahead.len() && [".", ")"].contains(&number);
    (ahead.is_empty() || is_entry) && behind.trim().is_empty()
}

fn within(mut slot: Slot) -> Slot {
    if let SlotKind::Formula { display, .. } = &mut slot.what {
        *display = false;
    }
    slot
}

/// The parser gives the name in small letters, and `Bmatrix` is not `bmatrix`: it is read from the text. What stands between
/// is the parser's, which has taken the signs of a quote away.
fn environment(text: &str, span: Span, content: &str) -> Option<Slot> {
    let written = text.get(own(span)).unwrap_or_default();
    let (name, _) = written.split_once("\\begin{")?.1.split_once('}')?;
    part(text, span, &format!("\\begin{{{name}}}\n{content}\\end{{{name}}}"), true)
}

/// Without the blanks and line ends that the parser counts to it.
fn part(text: &str, span: Span, tex: &str, display: bool) -> Option<Slot> {
    let Range { start, end } = own(span);
    let written = text.get(start..end)?;
    let from = end - written.trim_start().len();
    let to = start + written.trim_end().len();
    let tex = tex.trim();
    (from < to && !tex.is_empty()).then(|| {
        let (opens, closes) = signs(&text[from..to]);
        Slot { from, to, what: SlotKind::Formula { tex: tex.to_owned(), display, opens, closes } }
    })
}

/// How long the signs at both ends are, with the blanks, line ends and signs of a quote that stand by them inside.
fn signs(written: &str) -> (usize, usize) {
    let (open, close) = if written.starts_with("\\begin{") {
        (written.find('}').map_or(0, |at| at + 1), written.rfind("\\end{").unwrap_or(written.len()))
    } else if written.starts_with("#+") {
        (written.find('\n').unwrap_or(written.len()), written.rfind('\n').unwrap_or(0))
    } else {
        let sign = if ["$$", "\\(", "\\["].iter().any(|two| written.starts_with(two)) { 2 } else { 1 };
        (sign, written.len().saturating_sub(sign))
    };
    let close = close.max(open);
    let mut words = written[open..close].trim_start();
    // a `>` at the beginning of a further line is a quote's
    while words.starts_with('>') && written[..close - words.len()].trim_end_matches([' ', '\t']).ends_with('\n') {
        words = words[1..].trim_start();
    }
    let opens = close - words.len();
    words = words.trim_end();
    while let Some(before) = words.strip_suffix('>').map(|w| w.trim_end_matches([' ', '\t', '>']))
        && before.ends_with('\n')
    {
        words = before.trim_end();
    }
    (opens, written.len() - opens - words.len())
}

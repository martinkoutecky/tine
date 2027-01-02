//! Where Enter adds a line to the block and does not begin another one (chapter 02, Typing). For lists see `lists`.
use crate::code_lines::blanks;
use crate::meaning::{Standing, standing};
use crate::{Kind, Property, PropertyName, Quiet, meaning};
use lsdoc::Thing;
use rules::Block;
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnEnter {
    /// Another line, which begins with this.
    Line(String),
    /// Another line, and behind it one with this, which closes what was just opened.
    Opens(&'static str),
    /// The cursor is in an empty last line of code and the like: this goes, and one writes on in another block.
    Leaves(Range<usize>),
    /// The same in the words of a block.
    Trails(Range<usize>),
}

/// In code, a formula, a quote, a box or among properties; also an empty line at the end of any other block. `None`:
/// anywhere else.
pub fn on_enter(block: &Block, kind: Kind, at: usize, quiet: &Quiet) -> Option<OnEnter> {
    let text = block.text();
    let said = meaning(block, kind);
    let from = text[..at].rfind('\n').map_or(0, |n| n + 1);
    let to = text[at..].find('\n').map_or(text.len(), |n| at + n);
    let line = &text[from..to];
    let quote = &line[..line.len() - line.trim_start_matches(['>', ' ', '\t']).len()];

    const LINES: &[Thing] = &[Thing::CodeBlock, Thing::Raw, Thing::Box, Thing::FormulaBlock, Thing::Environment];
    let around = standing(block, kind, at, LINES);
    // in a quote each line has its sign, also one of code
    let is_quoted =
        |s: &Standing| text[..s.span.start].rsplit('\n').next().is_some_and(|l| l.trim_start().starts_with('>'));
    let within = around.iter().rev().filter(|s| !is_quoted(s)).find_map(|s| Some((s, lines_in(text, s, at)?)));
    let own = said.own_lines(text);
    let is_own = |at: usize| own.iter().any(|l| l.contains(&at));
    // what nothing closes yet goes to the end, and the block's own lines may stand there
    let is_empty = |part: Range<usize>| {
        text[part.clone()].char_indices().all(|(i, c)| c.is_whitespace() || is_own(part.start + i))
    };
    if let Some((thing, body)) = within {
        if !thing.is_closed && line.trim() == "$$" && at == to && is_empty(to..text.len()) {
            return Some(OnEnter::Opens("$$")); // code gets its end from the menu of languages
        }
        let is_code = thing.thing == Thing::CodeBlock;
        let begins = if is_code && from >= body.start { blanks(&text[from..at]) } else { "" };
        let is_last = line.trim().is_empty() && is_empty(to..body.end.max(to));
        return Some(if is_last && from > body.start { leaves(from, to) } else { OnEnter::Line(begins.to_owned()) });
    }
    if quote.contains('>') && at >= from + quote.len() {
        let is_quote = |line: &str| line.trim_start().starts_with('>');
        let goes_on = text[to..].split('\n').nth(1).is_some_and(is_quote);
        let has_begun = from > 0 && text[..from - 1].rsplit('\n').next().is_some_and(is_quote);
        let is_last = quote.len() == line.len() && !goes_on && has_begun;
        return Some(if is_last { leaves(from, to) } else { OnEnter::Line(quote.to_owned()) });
    }
    // at the beginning of the block nobody writes in a line that isn't seen: one stands before the words there
    let is_written = |p: &Property| at > 0 || !quiet.holds(&p.name);
    if said.properties.iter().any(|p| p.line.start <= at && at <= p.line.end && is_written(p)) {
        return Some(OnEnter::Line(String::new()));
    }
    if let Some(inside) =
        said.drawers.iter().chain(&said.broken).find_map(|d| d.inside(at)).filter(|_| kind == Kind::Org)
    {
        // where nothing below it is seen, the line above is the last one
        let below = text.get(to + 1..inside.end).unwrap_or_default();
        let is_last = line.trim().is_empty() && below.lines().all(|line| is_unseen(line, quiet));
        return Some(if is_last { leaves(from, to) } else { OnEnter::Line(String::new()) });
    }
    (from > 0 && line.trim().is_empty() && is_empty(to..text.len())).then(|| OnEnter::Trails(from - 1..to))
}

/// `:id: x`, or nothing.
fn is_unseen(line: &str, quiet: &Quiet) -> bool {
    let name = line.trim().strip_prefix(':').and_then(|l| l.split_once(':')).map(|(name, _)| PropertyName::of(name));
    line.trim().is_empty() || name.is_some_and(|name| quiet.holds(&name))
}

fn leaves(from: usize, to: usize) -> OnEnter {
    OnEnter::Leaves(from - 1..to)
}

/// The lines between the first and the last of this, if the place is there or at the end of its first line. A formula within a
/// sentence has none, but for one between `$$`.
fn lines_in(text: &str, it: &Standing, at: usize) -> Option<Range<usize>> {
    let has_lines = match it.thing {
        Thing::CodeBlock | Thing::Raw | Thing::Box | Thing::FormulaBlock | Thing::Environment => true,
        Thing::Formula => it.is_closed && text[it.span.start..].starts_with("$$"),
        _ => false,
    };
    let behind = it.body.start;
    // behind the sign, which for some the end of the line belongs to
    let opens = if text[..behind].ends_with('\n') { behind - 1 } else { behind };
    let begins = (behind + usize::from(opens == behind && text[behind..].starts_with('\n'))).min(it.body.end);
    (has_lines && opens <= at && at <= it.body.end).then_some(begins..it.body.end)
}

//! How far the lines of a code block stand in (chapter 03): Tab, and Enter.
use crate::code::code_round;
use crate::{Kind, Patch};
use rules::Block;
use std::collections::BTreeMap;
use std::ops::Range;

/// So many blanks where nothing in the code says how many.
const USUAL: usize = 4;
/// More than that stands in for another reason.
const WIDEST: usize = 8;
/// In these a line that stands in begins with a tab.
const WITH_TABS: [&str; 3] = ["go", "make", "makefile"];

/// Tab, or Shift+Tab (`out`), with the cursor or selected letters in code: each of these lines goes in by one step, or out
/// again. The step is what the lines around have: a tab, or so many blanks. `None`: that is not all in one code block.
pub fn code_nested(block: &Block, kind: Kind, part: Range<usize>, out: bool) -> Option<Vec<Patch>> {
    let text = block.text();
    let code = code_round(text, kind, &part)?;
    let mut from = code.body.clone()?.start;
    // the parser begins a block behind its blanks, or before them
    let first = &text[text[..code.first.start].rfind('\n').map_or(0, |at| at + 1)..code.first.end];
    // where a fence itself stands in, the code goes out no further
    let least = if code.in_quotes == 0 { blanks(first).len() } else { 0 };
    let mut lines = Vec::new();
    for line in text[code.body.clone()?].split('\n') {
        let signs = code.signs(line);
        lines.push((from + signs, &line[signs..]));
        from += line.len() + 1;
    }
    let first = lines.iter().rposition(|(at, _)| *at <= part.start).unwrap_or(0);
    let ends_before = |at: usize| if part.is_empty() { at <= part.end } else { at < part.end };
    let last = lines.iter().rposition(|(at, _)| ends_before(*at)).unwrap_or(first).max(first);
    let step = step(&lines, first, least, &text[code.language]);
    let these = lines[first..=last].iter().filter(|(_, line)| first == last || !line.trim().is_empty());
    let moved = these.filter_map(|(at, line)| {
        if !out {
            return Some(Patch { part: *at..*at, text: step.clone() });
        }
        let has = blanks(line).get(least..)?;
        let long = if has.starts_with('\t') { 1 } else { has.len() - has.trim_start_matches(' ').len() };
        let long = long.min(if step == "\t" { USUAL } else { step.len() });
        (long > 0).then(|| Patch { part: at + least..at + least + long, text: String::new() })
    });
    Some(moved.collect())
}

/// What a new line begins with behind this part of one.
pub(crate) fn blanks(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

fn step(lines: &[(usize, &str)], here: usize, least: usize, language: &str) -> String {
    let stands_in = |(_, line): &&(usize, &str)| blanks(line).len() > least && !line.trim().is_empty();
    let near = lines[..=here].iter().rfind(stands_in).or_else(|| lines[here..].iter().find(stands_in));
    let has_tab = near.map(|(_, line)| blanks(line).contains('\t'));
    if has_tab.unwrap_or_else(|| WITH_TABS.iter().any(|name| name.eq_ignore_ascii_case(language))) {
        return "\t".to_owned();
    }
    let mut steps: BTreeMap<usize, usize> = BTreeMap::new();
    let mut above = least;
    for (_, line) in lines.iter().filter(|(_, line)| !line.trim().is_empty()) {
        let wide = blanks(line).len();
        if (2..=WIDEST).contains(&wide.saturating_sub(above)) {
            *steps.entry(wide - above).or_default() += 1;
        }
        above = wide;
    }
    let most = steps.values().max();
    let usual = steps.iter().find(|(_, times)| Some(*times) == most).map_or(USUAL, |(wide, _)| *wide);
    " ".repeat(usual)
}

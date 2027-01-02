//! Lists inside a block: `* one`, `1. two`, `* [ ] three` (chapter 02, Typing). What a line is, the signs it begins with say.
use crate::opening::is_plain;
use crate::{Kind, Patch};
use rules::Block;
use std::ops::Range;

/// A line of a list. All places are in the block's text.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Item {
    line: Range<usize>,
    /// Behind the blanks with which the line begins.
    sign: usize,
    /// So wide are these blanks.
    indent: usize,
    number: Option<(u32, Range<usize>)>,
    /// Behind the sign and its blanks, where a box may stand.
    behind_sign: usize,
    has_box: bool,
    words: usize,
}

const TAB: usize = 4;
/// So many numbers are written anew at once; a longer list keeps them as they are.
const MOST: usize = 300;

/// Enter in a line of a list: another one begins, or the list ends if this one is empty. With it, where the cursor is then.
/// `None`: that is no line of a list.
pub fn next_item(block: &Block, kind: Kind, at: usize) -> Option<(Vec<Patch>, usize)> {
    let text = block.text();
    let items = around(text, kind, at);
    let here = items.iter().position(|i| i.line.start <= at && at <= i.line.end)?;
    let item = &items[here];
    if at < item.words || !is_plain(block, kind, item.words) {
        return None;
    }
    if text[item.words..item.line.end].trim().is_empty() {
        return Some((vec![Patch { part: item.line.clone(), text: String::new() }], item.line.start));
    }
    let sign = match &item.number {
        Some((n, digits)) => format!("{}{}", n + 1, &text[digits.end..item.behind_sign]),
        None => text[item.sign..item.behind_sign].to_owned(),
    };
    let blanks = &text[item.line.start..item.sign];
    let new = format!("\n{blanks}{sign}{}", if item.has_box { "[ ] " } else { "" });
    let rest = &text[at..item.line.end];
    let part = at..at + rest.len() - rest.trim_start().len();
    let to = at + new.len();
    let mut patches = vec![Patch { part, text: new }];
    if let Some((n, _)) = item.number.as_ref().filter(|_| is_counted(&items)) {
        let sisters = items[here + 1..].iter().take_while(|i| i.indent >= item.indent);
        let later = sisters.filter(|i| i.indent == item.indent).map_while(|i| i.number.as_ref());
        let anew = later.zip(n + 2..).map(|((_, digits), n)| Patch { part: digits.clone(), text: n.to_string() });
        let anew: Vec<_> = anew.collect();
        if anew.len() <= MOST {
            patches.extend(anew);
        }
    }
    Some((patches, to))
}

/// Tab, or Shift+Tab (`out`), in a line of a list: it goes below the one above it, or out from there, with what stands
/// below it. Nothing is to be changed if it can't. `None`: that is no such line, or the block begins with it.
pub fn nested(block: &Block, kind: Kind, at: usize, out: bool) -> Option<Vec<Patch>> {
    let text = block.text();
    let items = around(text, kind, at);
    let here = items.iter().position(|i| i.line.start <= at && at <= i.line.end)?;
    let item = &items[here];
    if item.line.start == 0 || !is_plain(block, kind, item.words) {
        return None;
    }
    let has_tabs = items.iter().any(|i| text[i.line.start..i.sign].contains('\t'));
    let above = |is_it: &dyn Fn(&Item) -> bool| items[..here].iter().rfind(|i| is_it(i));
    let by = if out {
        above(&|i| i.indent < item.indent).map(|parent| item.indent - parent.indent)
    } else {
        above(&|i| i.indent <= item.indent)
            .filter(|i| i.indent == item.indent)
            .map(|sister| if has_tabs { TAB } else { sister.behind_sign - sister.sign })
    };
    let Some(by) = by else { return Some(vec![]) };
    let is_star = kind == Kind::Org && text[item.sign..].starts_with('*');
    if out && by == item.indent && is_star {
        return Some(vec![]); // it would begin a block
    }
    let below = items[here + 1..].iter().position(|i| i.indent <= item.indent).map_or(items.len(), |n| here + 1 + n);
    let end = items.get(below).map_or_else(|| end_of_list(text, items.last().unwrap()), |next| next.line.start - 1);

    let mut after = items.clone();
    for moved in &mut after[here..below] {
        moved.indent = if out { moved.indent - by } else { moved.indent + by };
    }
    let was_first: Vec<bool> = (0..items.len()).map(|i| is_first(&items, i)).collect();
    let counts = is_counted(&items) && items.len() <= MOST;
    let numbers = if counts { numbers(&after, |i| was_first[i]) } else { vec![] };

    let mut patches = Vec::new();
    let mut from = items[0].line.start;
    let whole = items[0].line.start..end_of_list(text, items.last().unwrap());
    for line in text[whole].split('\n') {
        let blanks = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]; // others are words, as for `item`
        let is_moved = item.line.start <= from && from < end && !line.trim().is_empty();
        let new = if is_moved { shifted(blanks, by, out, has_tabs) } else { blanks.to_owned() };
        let at = items.iter().position(|i| i.line.start == from);
        let number = at.and_then(|i| Some((items[i].number.clone()?, (*numbers.get(i)?)?)));
        match number.filter(|((old, _), new)| old != new) {
            Some(((_, digits), n)) => patches.push(Patch { part: from..digits.end, text: format!("{new}{n}") }),
            None if new != blanks => patches.push(Patch { part: from..from + blanks.len(), text: new }),
            None => {}
        }
        from += line.len() + 1;
    }
    Some(patches)
}

/// The signs of the list that end at this place: Backspace takes them away whole.
pub fn signs_before(block: &Block, kind: Kind, at: usize) -> Option<Range<usize>> {
    let text = block.text();
    let from = text[..at].rfind('\n').map_or(0, |n| n + 1);
    let to = text[at..].find('\n').map_or(text.len(), |n| at + n);
    let item = item(text, kind, from..to).filter(|i| i.words == at)?;
    is_plain(block, kind, at).then_some(item.line.start..at)
}

fn shifted(blanks: &str, by: usize, out: bool, has_tabs: bool) -> String {
    if !out {
        return blanks.to_owned() + &if has_tabs { "\t".to_owned() } else { " ".repeat(by) };
    }
    let mut left = blanks;
    let to = width(blanks).saturating_sub(by);
    while width(left) > to {
        left = &left[..left.len() - 1];
    }
    format!("{left}{}", " ".repeat(to - width(left)))
}

fn width(blanks: &str) -> usize {
    blanks.chars().map(|c| if c == '\t' { TAB } else { 1 }).sum()
}

/// What the line begins with, if that is the sign of a list.
fn item(text: &str, kind: Kind, line: Range<usize>) -> Option<Item> {
    let said = &text[line.clone()];
    let blanks = &said[..said.len() - said.trim_start_matches([' ', '\t']).len()];
    let rest = &said[blanks.len()..];
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let signs = match kind {
        Kind::Markdown => "*+",
        Kind::Org if blanks.is_empty() => "+-",
        Kind::Org => "+-*",
    };
    let sign = line.start + blanks.len();
    let (number, len) = if digits > 0 && rest[digits..].starts_with('.') {
        (Some((rest[..digits].parse().ok()?, sign..sign + digits)), digits + 1)
    } else if rest.starts_with(|c| signs.contains(c)) {
        (None, 1)
    } else {
        return None;
    };
    let after = &rest[len..];
    let words = after.trim_start_matches([' ', '\t']);
    if words.len() == after.len() {
        return None; // `**bold**`, `1.5`
    }
    let behind_sign = sign + len + after.len() - words.len();
    let has_box = ["[ ]", "[x]", "[X]"].iter().any(|b| words.strip_prefix(b).is_some_and(|w| w.starts_with(' ')));
    let words = behind_sign + if has_box { 4 } else { 0 };
    Some(Item { line, sign, indent: width(blanks), number, behind_sign, has_box, words })
}

/// The list to which the line at this place belongs, if it is one of a list: its lines, without those that only go on with
/// the words of one.
fn around(text: &str, kind: Kind, at: usize) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    let mut from = 0;
    for line in text.split('\n') {
        let to = from + line.len();
        match item(text, kind, from..to) {
            Some(item) => items.push(item),
            None if line.starts_with([' ', '\t']) && !line.trim().is_empty() => {}
            None if from > at => break,
            None => items.clear(),
        }
        from = to + 1;
    }
    let is_in_it = items.first().is_some_and(|i| i.line.start <= at);
    if is_in_it { items } else { vec![] }
}

/// Behind the lines that go on with the words of the last one.
fn end_of_list(text: &str, last: &Item) -> usize {
    let mut end = last.line.end;
    for line in text[end..].split('\n').skip(1) {
        if !line.starts_with([' ', '\t']) || line.trim().is_empty() {
            break;
        }
        end += 1 + line.len();
    }
    end
}

/// No line stands before it on the same level under the same one.
fn is_first(items: &[Item], at: usize) -> bool {
    let above = items[..at].iter().rfind(|i| i.indent <= items[at].indent);
    above.is_none_or(|i| i.indent < items[at].indent || i.number.is_some() != items[at].number.is_some())
}

/// What each line's number is if they count by themselves. `keeps`: that one begins with the number it has, any other first
/// one with 1.
fn numbers(items: &[Item], keeps: impl Fn(usize) -> bool) -> Vec<Option<u32>> {
    let mut found: Vec<Option<u32>> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let number = item.number.as_ref().map(|(own, _)| {
            if is_first(items, i) {
                return if keeps(i) { *own } else { 1 };
            }
            let above = items[..i].iter().rposition(|a| a.indent == item.indent);
            above.and_then(|a| found[a]).map_or(*own, |n| n.saturating_add(1))
        });
        found.push(number);
    }
    found
}

/// Its numbers follow each other. If they don't, somebody wants them so.
fn is_counted(items: &[Item]) -> bool {
    let own = items.iter().map(|i| i.number.as_ref().map(|n| n.0));
    own.eq(numbers(items, |_| true))
}

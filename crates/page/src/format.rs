//! Putting signs of formatting round words, and taking them off again (chapter 02, Typing).
use crate::html::{COLOURED_END, colour_before, coloured};
use crate::paint::paint;
use crate::{GivenId, Kind, Mark, MarkKind, Patch, meaning, words};
use rules::{Block, Fate, Run};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Formatting {
    Bold,
    Italic,
    Strike,
    Highlight,
    Code,
    /// With `None` the address is still to be written.
    Link(Option<String>),
    /// Words in a colour by its name (Markdown only; as HTML, which Logseq shows too); `None` takes it off.
    Colour(Option<String>),
}

/// What makes the text the formatted one, and where the words that were meant stand in it then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Formatted {
    pub patches: Vec<Patch>,
    pub part: Range<usize>,
}

/// The formatting is put on this part of the text, or taken off if all of it has it already. An empty part is a cursor:
/// it gets a pair of signs round it, or goes out of the one it stands in. `None`: here is nothing to format.
pub fn format(block: &Block, kind: Kind, part: Range<usize>, how: &Formatting) -> Option<Formatted> {
    let text = block.text();
    let marks = paint(block, kind);
    let signs = match how {
        Formatting::Link(address) => {
            let label = trimmed(text, part);
            return is_free(&marks, &label).then(|| link(text, kind, &marks, label, address.as_deref()))?;
        }
        Formatting::Colour(name) => return colour(block, kind, &marks, part, name.as_deref()),
        _ => signs_of(how, kind),
    };
    let here = Here { text, marks: &marks, signs, how };
    if part.is_empty() {
        return is_free(&marks, &part).then(|| here.at_cursor(part.start))?;
    }
    let pieces: Vec<_> = pieces(block, kind, &marks, &part).into_iter().map(|p| here.widened(p, false)).collect();
    if pieces.is_empty() {
        return None;
    }
    let is_on = |p: &Range<usize>| here.own().find(|m| m.from <= p.start && p.end <= m.to);
    let mut patches: Vec<Patch> = match pieces.iter().map(is_on).collect::<Option<Vec<_>>>() {
        Some(on) => pieces.iter().zip(on).flat_map(|(piece, mark)| here.off(piece, mark)).collect(),
        None => pieces.iter().filter(|p| is_on(p).is_none()).flat_map(|piece| here.on(piece)).collect(),
    };
    patches.dedup();
    let part = moved(part.start, &patches, true)..moved(part.end, &patches, false);
    Some(Formatted { patches, part })
}

/// The colour a piece stands in, if the tags are right around it: the name and the length of the opening one.
fn colour_round<'a>(text: &'a str, piece: &Range<usize>) -> Option<(&'a str, usize)> {
    colour_before(&text[..piece.start]).filter(|_| text[piece.end..].starts_with(COLOURED_END))
}

/// Words get a colour, another one, or none. A tag glued to a word is read as written (chapter 03), so whole words are
/// taken.
fn colour(block: &Block, kind: Kind, marks: &[Mark], part: Range<usize>, name: Option<&str>) -> Option<Formatted> {
    let text = block.text();
    if part.is_empty() {
        return None;
    }
    let begin = match name {
        Some(name) => coloured(name)?,
        None => String::new(),
    };
    let is_word = |c: char| c.is_alphanumeric();
    let whole = |p: Range<usize>| {
        let start = text[..p.start].trim_end_matches(is_word).len();
        let end = text.len() - text[p.end..].trim_start_matches(is_word).len();
        start..end
    };
    let pieces: Vec<_> = pieces(block, kind, marks, &part).into_iter().map(whole).collect();
    let old: Vec<_> = pieces.iter().map(|p| colour_round(text, p)).collect();
    // the colour they all have already is taken off
    let off = name.is_none_or(|n| old.iter().all(|o| o.as_ref().is_some_and(|o| o.0 == n)));
    let mut patches = Vec::new();
    for (piece, old) in pieces.iter().zip(old) {
        match (old, off) {
            (Some((_, open)), true) => {
                patches.push(take(piece.start - open..piece.start));
                patches.push(take(piece.end..piece.end + COLOURED_END.len()));
            }
            (Some((_, open)), false) => {
                patches.push(Patch { part: piece.start - open..piece.start, text: begin.clone() });
            }
            (None, false) if !text[piece.clone()].contains('<') => {
                patches.push(put(piece.start, &begin));
                patches.push(put(piece.end, COLOURED_END));
            }
            (None, _) => {}
        }
    }
    if patches.is_empty() {
        return None;
    }
    let part = moved(part.start, &patches, true)..moved(part.end, &patches, false);
    Some(Formatted { patches, part })
}

/// From the first to the last of these letters that still stand in the block.
pub fn place_of(block: &Block, runs: &[Run]) -> Option<Range<usize>> {
    let text = block.text();
    let ends = block.those(runs, |fate| *fate == Fate::Stands).into_iter().filter_map(|(from, run)| {
        let mut ends = from + 1..=from + run.len as usize;
        let first = ends.find(|at| text.is_char_boundary(*at))?;
        Some((first, ends.rfind(|at| text.is_char_boundary(*at)).unwrap_or(first)))
    });
    let (first, last) = ends.fold((usize::MAX, 0), |(first, last), (a, b)| (a.min(first), b.max(last)));
    // a letter is a byte, and all of one character stand where its last one does
    let begins = |end: usize| text[..end].char_indices().next_back().map_or(0, |(at, _)| at);
    (last > 0).then(|| begins(first)..last)
}

fn signs_of(how: &Formatting, kind: Kind) -> &'static str {
    match (how, kind) {
        (Formatting::Bold, Kind::Markdown) => "**",
        (Formatting::Bold, Kind::Org) => "*",
        (Formatting::Italic, Kind::Markdown) => "*",
        (Formatting::Italic, Kind::Org) => "/",
        (Formatting::Strike, Kind::Markdown) => "~~",
        (Formatting::Strike, Kind::Org) => "+",
        (Formatting::Highlight, Kind::Markdown) => "==",
        (Formatting::Highlight, Kind::Org) => "^^",
        (Formatting::Code, Kind::Markdown) => "`",
        (Formatting::Code, Kind::Org) => "~",
        (Formatting::Link(_) | Formatting::Colour(_), _) => "",
    }
}

/// Not in a code block or a property.
fn is_free(marks: &[Mark], part: &Range<usize>) -> bool {
    let closed = |m: &&Mark| matches!(m.kind, MarkKind::CodeBlock | MarkKind::Property | MarkKind::Plain);
    marks.iter().filter(closed).all(|m| part.end < m.from || m.to < part.start)
}

/// The words of each line: formatting never goes over a line end, and does not begin or end with a blank.
fn pieces(block: &Block, kind: Kind, marks: &[Mark], part: &Range<usize>) -> Vec<Range<usize>> {
    let text = block.text();
    let title = meaning(block, kind).title;
    let mut at = 0;
    let mut found = Vec::new();
    for line in text.split_inclusive('\n') {
        let begin = if at == 0 { title } else { at + line.len() - behind_list_signs(line).len() };
        let piece = trimmed(text, part.start.max(begin)..part.end.min(at + line.len()));
        at += line.len();
        if !piece.is_empty() && is_free(marks, &piece) {
            found.push(piece);
        }
    }
    found
}

/// A line without the bullet, number, box or quote sign it begins with.
fn behind_list_signs(line: &str) -> &str {
    let rest = line.trim_start();
    let digits = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    let numbered = (digits.len() < rest.len()).then(|| digits.strip_prefix(". ")).flatten();
    let marked = ["- ", "* ", "+ ", "> ", "[ ] ", "[x] ", "[X] "].iter().find_map(|sign| rest.strip_prefix(sign));
    match marked.or(numbered) {
        Some(rest) => behind_list_signs(rest),
        None => line,
    }
}

fn trimmed(text: &str, part: Range<usize>) -> Range<usize> {
    let Some(words) = text.get(part.clone()) else { return part.start..part.start };
    let from = part.start + words.len() - words.trim_start().len();
    from..from + words.trim().len()
}

/// Where a place of the old text is in the new one. `inside`: it goes behind what is put in there.
fn moved(at: usize, patches: &[Patch], inside: bool) -> usize {
    patches.iter().fold(at, |now, Patch { part, text }| {
        if part.end < at || (part.end == at && (inside || !part.is_empty())) {
            now + text.len() - part.len()
        } else if part.start < at {
            now + text.len() - (at - part.start)
        } else {
            now
        }
    })
}

struct Here<'a> {
    text: &'a str,
    marks: &'a [Mark],
    signs: &'static str,
    how: &'a Formatting,
}

impl Here<'_> {
    /// The marks of the formatting that is asked for.
    fn own(&self) -> impl Iterator<Item = &Mark> {
        self.marks.iter().filter(|m| self.is_own(m))
    }
    fn is_own(&self, mark: &Mark) -> bool {
        matches!(
            (&mark.kind, self.how),
            (MarkKind::Bold, Formatting::Bold)
                | (MarkKind::Italic, Formatting::Italic)
                | (MarkKind::Strike, Formatting::Strike)
                | (MarkKind::Highlight, Formatting::Highlight)
                | (MarkKind::Code, Formatting::Code)
        )
    }

    /// Between the signs of a mark. `***` are the signs of two that have the same place: two of them are the bold one's.
    fn inside(&self, mark: &Mark) -> Range<usize> {
        let all = inside(self.marks, mark);
        let is_twin = |m: &Mark| (m.from, m.to) == (mark.from, mark.to) && m.kind != mark.kind && is_whole(m);
        if all.start - mark.from != 3 || !self.marks.iter().any(is_twin) {
            return all;
        }
        let own = if mark.kind == MarkKind::Bold { 2 } else { 1 };
        mark.from + own..mark.to - own
    }
    /// The signs as they are written at this mark: before its words, and behind them.
    fn written(&self, mark: &Mark) -> (&str, &str) {
        let inside = self.inside(mark);
        (&self.text[mark.from..inside.start], &self.text[inside.end..mark.to])
    }

    /// The part grows over what it would cut in two: other formatting, a page's name, code, a link's address. With
    /// `joins` also over the same formatting that it meets.
    fn widened(&self, mut part: Range<usize>, joins: bool) -> Range<usize> {
        loop {
            let before = part.clone();
            for mark in self.marks.iter().filter(|m| is_whole(m)) {
                let inside = self.inside(mark);
                let is_apart = part.end <= mark.from || mark.to <= part.start;
                let touches = joins && self.is_own(mark) && part.end >= mark.from && mark.to >= part.start;
                let holds = part.start <= mark.from && mark.to <= part.end;
                let is_within =
                    inside.start <= part.start && part.end <= inside.end && !is_atom(self.text, mark, &inside);
                let is_mine = self.is_own(mark) && !joins && mark.from <= part.start && part.end <= mark.to;
                if touches || !(is_apart || holds || is_within || is_mine) {
                    part = part.start.min(mark.from)..part.end.max(mark.to);
                }
            }
            if part == before {
                return part;
            }
        }
    }

    fn on(&self, piece: &Range<usize>) -> Vec<Patch> {
        let whole = self.widened(piece.clone(), true);
        if *self.how == Formatting::Code && self.text[whole.clone()].replace(self.signs, "").len() < whole.len() {
            let own = self.own().filter(|m| whole.start <= m.from && m.to <= whole.end).count();
            if self.text[whole.clone()].matches(self.signs).count() > 2 * own {
                return vec![]; // a sign that belongs to the words would end it
            }
        }
        let met: Vec<&Mark> = self.own().filter(|m| whole.start <= m.from && m.to <= whole.end).collect();
        let mut patches = Vec::new();
        // signs that stand at an end already stay, if they are of the kind that comes to the other one
        let is_same = |m: &Mark| self.written(m) == (self.signs, self.signs);
        if met.iter().all(|m| m.from != whole.start || !is_same(m)) {
            patches.push(put(whole.start, self.signs));
        }
        for mark in &met {
            let inside = self.inside(mark);
            if mark.from != whole.start || !is_same(mark) {
                patches.push(take(mark.from..inside.start));
            }
            if mark.to != whole.end || !is_same(mark) {
                patches.push(take(inside.end..mark.to));
            }
        }
        if met.iter().all(|m| m.to != whole.end || !is_same(m)) {
            patches.push(put(whole.end, self.signs));
        }
        patches
    }

    /// Off this piece only: what stands beside it in the same signs keeps them.
    fn off(&self, piece: &Range<usize>, mark: &Mark) -> Vec<Patch> {
        let inside = self.inside(mark);
        let mut piece = piece.start.clamp(inside.start, inside.end)..piece.end.clamp(inside.start, inside.end);
        let is_within = |m: &&Mark| is_whole(m) && !self.is_own(m) && mark.from <= m.from && m.to <= mark.to;
        for other in self.marks.iter().filter(is_within) {
            if other.from <= piece.start && piece.end <= other.to {
                piece = other.from.max(inside.start)..other.to.min(inside.end);
            }
        }
        let left = self.text[inside.start..piece.start].trim_end().len();
        let right = self.text[piece.end..inside.end].trim_start().len();
        let (before, behind) = self.written(mark);
        let opens = if left == 0 { take(mark.from..inside.start) } else { put(inside.start + left, behind) };
        let closes = if right == 0 { take(inside.end..mark.to) } else { put(inside.end - right, before) };
        vec![opens, closes]
    }

    fn at_cursor(&self, at: usize) -> Option<Formatted> {
        let goes = |to: usize| Some(Formatted { patches: vec![], part: to..to });
        if let Some(mark) = self.own().filter(|m| m.from <= at && at <= m.to).last() {
            let inside = self.inside(mark);
            return match at {
                at if at == mark.to => goes(inside.end),
                at if at == mark.from => goes(inside.start),
                at if at >= inside.end => goes(mark.to),
                _ => {
                    let patches = vec![take(mark.from..inside.start), take(inside.end..mark.to)];
                    let to = moved(at, &patches, true);
                    Some(Formatted { patches, part: to..to })
                }
            };
        }
        let is_in = |m: &&Mark| m.from < at && at < m.to && is_atom(self.text, m, &self.inside(m));
        if self.marks.iter().any(|m| is_whole(m) && is_in(&m)) {
            return None;
        }
        let length = self.signs.len();
        if self.is_empty_pair(at) {
            let patches = vec![take(at - length..at), take(at..at + length)];
            return Some(Formatted { patches, part: at - length..at - length });
        }
        if let Some(word) = words(self.text).into_iter().find(|w| w.start < at && at < w.end)
            && self.text[word.clone()].chars().all(char::is_alphanumeric)
        {
            let patches = self.on(&self.widened(word, false));
            let to = moved(at, &patches, true);
            return Some(Formatted { patches, part: to..to });
        }
        Some(Formatted { patches: vec![put(at, &self.signs.repeat(2))], part: at + length..at + length })
    }

    /// As many signs on both sides as this formatting has; three stars are bold and italic.
    fn is_empty_pair(&self, at: usize) -> bool {
        let sign = &self.signs[..1];
        let (before, behind) = (&self.text[..at], &self.text[at..]);
        let left = before.len() - before.trim_end_matches(sign).len();
        let right = behind.len() - behind.trim_start_matches(sign).len();
        left == right && (left == self.signs.len() || (left == 3 && sign == "*" && self.signs != "~"))
    }
}

fn inside(marks: &[Mark], mark: &Mark) -> Range<usize> {
    let mut signs = marks.iter().filter(|m| m.kind == MarkKind::Sign && mark.from <= m.from && m.to <= mark.to);
    let from = signs.clone().find(|s| s.from == mark.from).map_or(mark.from, |s| s.to);
    let to = signs.find(|s| s.to == mark.to && s.from >= from).map_or(mark.to, |s| s.from);
    from..to
}

/// It stands round words, with an end of its own.
fn is_whole(mark: &Mark) -> bool {
    use MarkKind::*;
    !matches!(
        mark.kind,
        Sign | CodeBlock | Heading(_) | State(_) | Priority(_) | Date { .. } | Property | Plain | Path(_)
    )
}

/// Signs within it would change what it means: code, and a link that shows what it leads to.
fn is_atom(text: &str, mark: &Mark, inside: &Range<usize>) -> bool {
    let is_all = *inside == (mark.from..mark.to);
    match &mark.kind {
        MarkKind::Code | MarkKind::Tag(_) => true,
        MarkKind::PageLink(to) | MarkKind::Address(to) => text[inside.clone()] == **to || is_all,
        MarkKind::BlockLink(to) => GivenId::of(&text[inside.clone()]) == *to || is_all,
        _ => false,
    }
}

fn put(at: usize, text: &str) -> Patch {
    Patch { part: at..at, text: text.to_owned() }
}
fn take(part: Range<usize>) -> Patch {
    Patch { part, text: String::new() }
}

/// The words become a link, or a link its words again.
fn link(text: &str, kind: Kind, marks: &[Mark], label: Range<usize>, address: Option<&str>) -> Option<Formatted> {
    let is_link = |m: &&Mark| matches!(m.kind, MarkKind::Address(_));
    let is_in_atom = |m: &Mark| is_atom(text, m, &inside(marks, m));
    let round = |part: &Range<usize>| {
        let part = part.clone();
        marks.iter().filter(move |m| is_whole(m) && m.from <= part.start && part.end <= m.to)
    };
    // the link may lie in other formatting that was selected with it
    let mut words = label.clone();
    while let Some(mark) = marks.iter().find(|m| is_whole(m) && !is_link(m) && (m.from..m.to) == words) {
        let inside = inside(marks, mark);
        if inside == words || is_in_atom(mark) {
            break;
        }
        words = inside;
    }
    if address.is_none()
        && let Some(mark) = round(&words).filter(is_link).find(|m| !is_in_atom(m))
    {
        let inside = inside(marks, mark);
        let patches = vec![take(mark.from..inside.start), take(inside.end..mark.to)];
        let part = moved(label.start, &patches, true)..moved(label.end, &patches, false);
        return Some(Formatted { patches, part });
    }
    if round(&label).any(|m| !is_link(&m) && is_in_atom(m)) {
        return None;
    }
    let words = &text[label.clone()];
    if words.contains('\n') {
        return None;
    }
    let is_address = address.is_none() && is_address(words);
    let (shown, to) = if is_address { ("", words) } else { (words, address.unwrap_or_default()) };
    let link = link_over(kind, shown, to);
    // the cursor goes to what is still missing, else behind the link
    let at = match kind {
        _ if !shown.is_empty() && !to.is_empty() => link.len(),
        Kind::Markdown if shown.is_empty() => "[".len(),
        Kind::Markdown => link.len() - ")".len(),
        Kind::Org if to.is_empty() => "[[".len(),
        Kind::Org => link.len() - "]]".len(),
    };
    let at = label.start + at;
    Some(Formatted { patches: vec![Patch { part: label, text: link }], part: at..at })
}

/// `[words](address)`, in Org `[[address][words]]`.
pub fn link_over(kind: Kind, words: &str, address: &str) -> String {
    let (before, behind) = link_signs(kind, address);
    format!("{before}{words}{behind}")
}
/// What stands before and behind the words of a link.
pub(crate) fn link_signs(kind: Kind, address: &str) -> (String, String) {
    if kind == Kind::Org {
        return (format!("[[{address}]["), "]]".to_owned());
    }
    let mut open = 0_i32;
    let is_even = address.chars().all(|c| {
        open += i32::from(c == '(') - i32::from(c == ')');
        open >= 0
    }) && open == 0;
    let address = address.replace(' ', "%20");
    let address = if is_even { address } else { address.replace('(', "%28").replace(')', "%29") };
    ("[".to_owned(), format!("]({address})"))
}

/// `https://…`, `mailto:…` and the like, and nothing else.
pub fn is_address(text: &str) -> bool {
    let is_scheme = |s: &str| {
        s.len() > 1
            && s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    };
    let has_rest = |rest: &str, scheme: &str| match rest.strip_prefix("//") {
        Some(rest) => !rest.is_empty(),
        None => ["mailto", "tel", "doi", "zotero"].contains(&scheme) && !rest.is_empty(),
    };
    let is_one = !text.contains(|c: char| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '[' | ']'));
    is_one && text.split_once(':').is_some_and(|(s, rest)| is_scheme(s) && has_rest(rest, &s.to_ascii_lowercase()))
}

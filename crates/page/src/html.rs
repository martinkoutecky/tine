//! HTML in a text, also in Logseq's bracket form (chapter 03): tags that say how words look are taken for that; everything
//! else stays as it was written, and nothing of it ever becomes HTML in the window.
use crate::Kind;
use crate::meaning::parts;
use crate::paint::{Mark, MarkKind, Marks};
use crate::slots::Met;
use lsdoc::ast;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

/// Colours as a style sheet writes them; each is a plain one (`is_colour`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Colours {
    pub letters: Option<String>,
    pub ground: Option<Ground>,
    /// Of the line under the words.
    pub line: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct Ground {
    /// As a style sheet writes it.
    pub color: String,
    /// So that letters are read on it; `None`: it goes with the window's look.
    pub is_dark: Option<bool>,
}

/// How many tags may lie in one another before the text is left as written.
const DEEPEST: usize = 30;

/// A blank and a letter before words: so the parser takes them for the middle of a line, whatever they begin with.
const AHEAD: &str = "x ";
/// And something behind them: the parser, as Logseq, sees no tag in the last nine letters of a text.
const BEHIND: &str = " ..........";

/// These words of a text as the parser reads them within a line. Its places are those of the words behind `AHEAD`.
pub(crate) fn words_in_line(text: &str, part: &Range<usize>, kind: Kind) -> (String, Vec<ast::Block>) {
    let words = format!("{AHEAD}{}{BEHIND}", &text[part.clone()]);
    let blocks = parts(&words, kind);
    (words, blocks)
}
/// By so much a place in `words_in_line` is moved from one in the text.
pub(crate) fn moved_by(part: &Range<usize>) -> isize {
    part.start as isize - AHEAD.len() as isize
}

/// What a tag at the beginning of a line begins is a block of HTML only if nothing else stands on that line (chapter 03); else
/// it is text like any other.
pub(crate) fn is_block_of_html(text: &str) -> bool {
    let line = text.trim_start().lines().next().unwrap_or_default().trim_end();
    tag(line).is_none_or(|tag| tag.len == line.len())
}

/// An element that is all of this text: where its words stand. `None`: it is not one of those that say how words look, or
/// what is in it is not in order.
pub(crate) fn words_of_element(text: &str) -> Option<Range<usize>> {
    element(text).map(|(words, _)| words)
}
fn element(text: &str) -> Option<(Range<usize>, Option<MarkKind>)> {
    let mut open: Vec<&str> = Vec::new();
    let mut first = None;
    let mut at = 0;
    while let Some(from) = text[at..].find('<').map(|i| i + at) {
        let Some(tag) = tag(&text[from..]) else {
            at = from + 1;
            continue;
        };
        at = from + tag.len;
        if tag.is_end {
            if !open.pop()?.eq_ignore_ascii_case(tag.name) {
                return None; // crossed, or never ended: as written
            }
            if open.is_empty() {
                let (begins, kind) = first?;
                return (at == text.len()).then_some((begins..from, kind));
            }
        } else {
            let kind = look_of(tag.name, tag.style).filter(|kind| *kind != Some(MarkKind::Quote))?;
            if open.is_empty() && from > 0 || open.len() == DEEPEST {
                return None;
            }
            first.get_or_insert((at, kind));
            open.push(tag.name);
        }
    }
    None
}

impl Marks<'_> {
    /// HTML within a line: its words are formatted like any others (chapter 03).
    pub(crate) fn html_in_line(&mut self, part: Range<usize>) {
        let Some((words, kind)) = self.text.get(part.clone()).and_then(element) else { return };
        let words = part.start + words.start..part.start + words.end;
        self.add(part.start..words.start, MarkKind::Sign);
        self.add(words.end..part.end, MarkKind::Sign);
        if let Some(kind) = kind {
            self.add(part, kind);
        }
        self.words(words);
    }
    /// Words that are formatted like any others.
    pub(crate) fn words(&mut self, part: Range<usize>) {
        if self.within_html == DEEPEST || self.text[part.clone()].trim().is_empty() {
            return;
        }
        let (text, blocks) = words_in_line(self.text, &part, self.kind);
        for Mark { from, to, kind } in self.of_words(&text, &blocks) {
            let place = |at: usize| at.checked_add_signed(moved_by(&part));
            if let (Some(from), Some(to)) = (place(from), place(to)) {
                self.add(from..to, kind);
            }
        }
    }

    pub(crate) fn html(&mut self, part: Range<usize>) {
        if self.text.get(part.clone()).is_some_and(|text| !is_block_of_html(text)) {
            return self.words(part);
        }

        let Some(text) = self.text.get(part.clone()) else { return };
        let mut open: Vec<(&str, usize, Range<usize>, Option<MarkKind>)> = Vec::new();
        let mut found = Vec::new();
        let mut at = 0;
        while let Some(from) = text[at..].find('<').map(|i| i + at) {
            let Some(tag) = tag(&text[from..]) else {
                at = from + 1;
                continue;
            };
            let place = part.start + from..part.start + from + tag.len;
            at = from + tag.len;
            if tag.is_end {
                let Some((name, start, begin, kind)) = open.pop() else { return };
                if !name.eq_ignore_ascii_case(tag.name) {
                    return; // crossed, or never ended: as written
                }
                if let Some(kind) = kind {
                    found.push((start..place.end, kind));
                }
                found.extend([(begin, MarkKind::Sign), (place, MarkKind::Sign)]);
            } else {
                let Some(kind) = look_of(tag.name, tag.style) else { return };
                if open.len() == DEEPEST {
                    return;
                }
                open.push((tag.name, place.start, place, kind));
            }
        }
        if open.is_empty() {
            found.into_iter().for_each(|(part, kind)| self.add(part, kind));
        }
    }

    /// `[:b "words"]`, `[:span {:style "color: red"} "words" [:i "more"]]`.
    pub(crate) fn hiccup(&mut self, part: Range<usize>) {
        let Some(text) = self.text.get(part.clone()) else { return };
        let mut found = Vec::new();
        let read = Reader { text, base: part.start }.vector(0, 0, &mut found);
        if read.is_some_and(|end| text[end..].trim().is_empty()) {
            found.into_iter().for_each(|(part, kind)| self.add(part, kind));
        }
    }
}

struct Tag<'a> {
    name: &'a str,
    style: &'a str,
    is_end: bool,
    len: usize,
}

/// The tag at the beginning of `text`. Of what it says besides, only the style is taken.
fn tag(text: &str) -> Option<Tag<'_>> {
    let end = text.find('>')?;
    let inside = &text[1..end];
    let is_end = inside.starts_with('/');
    let inside = inside.trim_start_matches('/');
    let name = inside.split(|c: char| !c.is_ascii_alphanumeric()).next()?;
    let style = ["style=\"", "style='"].iter().find_map(|sign| {
        let from = inside.find(sign)? + sign.len();
        let quote = sign.chars().last()?;
        Some(&inside[from..from + inside[from..].find(quote)?])
    });
    (!name.is_empty()).then_some(Tag { name, style: style.unwrap_or_default(), is_end, len: end + 1 })
}

/// What a tag makes of its words; `Some(None)`: nothing that is seen. `None`: it is not one of these.
fn look_of(tag: &str, style: &str) -> Option<Option<MarkKind>> {
    let colours = colours_of(style);
    let kind = match tag.to_ascii_lowercase().as_str() {
        "b" | "strong" => Some(MarkKind::Bold),
        "i" | "em" | "cite" | "var" => Some(MarkKind::Italic),
        "u" | "ins" => Some(MarkKind::Underline),
        "s" | "del" | "strike" => Some(MarkKind::Strike),
        "code" | "samp" | "tt" => Some(MarkKind::Code),
        "kbd" => Some(MarkKind::Keys),
        "sup" => Some(MarkKind::Raised),
        "sub" => Some(MarkKind::Lowered),
        "mark" if colours.is_none() => Some(MarkKind::Highlight),
        "mark" | "span" | "font" | "div" | "p" | "small" => colours.map(MarkKind::Colored),
        "blockquote" => Some(MarkKind::Quote), // of whole lines
        _ => return None,
    };
    Some(kind)
}

fn colours_of(style: &str) -> Option<Colours> {
    let mut colours = Colours::default();
    for rule in style.split(';') {
        let Some((name, value)) = rule.split_once(':') else { continue };
        let value = value.trim();
        let color = Some(value.to_owned()).filter(|v| is_colour(v));
        match name.trim().to_ascii_lowercase().as_str() {
            "color" => colours.letters = color,
            "background-color" | "background" => colours.ground = Ground::of_style(value),
            "text-decoration-color" => colours.line = color,
            _ => {}
        }
    }
    (colours != Colours::default()).then_some(colours)
}

impl Ground {
    /// One that a style gives.
    fn of_style(value: &str) -> Option<Ground> {
        is_colour(value).then(|| Ground { color: value.to_owned(), is_dark: is_dark(value) })
    }
    /// One that a block's property gives: by Logseq's name, or as in a style.
    pub(crate) fn of_block(value: &str) -> Option<Ground> {
        let color = || format!("var(--ls-highlight-color-{value})");
        let named = NAMED.iter().any(|(name, _)| *name == value).then(|| Ground { color: color(), is_dark: None });
        named.or_else(|| Ground::of_style(value))
    }
}

/// Logseq's own colours, and what each is where a program doesn't know its name. The window gives each a tone for its
/// light and its dark look.
const NAMED: [(&str, &str); 7] = [
    ("yellow", "#fef3ac"),
    ("red", "#fdc5c0"),
    ("pink", "#fbc6e2"),
    ("green", "#bfeecb"),
    ("blue", "#bfdefc"),
    ("purple", "#dccbfa"),
    ("gray", "#dcdee2"),
];

/// What stands before words in one of these colours, as Tine writes it (chapter 03), and what behind them.
pub(crate) fn coloured(name: &str) -> Option<String> {
    let (name, other) = NAMED.iter().find(|(n, _)| *n == name)?;
    Some(format!("{COLOURED}{name}, {other})\">"))
}
const COLOURED: &str = "<mark style=\"background-color: var(--ls-highlight-color-";
pub(crate) const COLOURED_END: &str = "</mark>";

/// If `before` ends with such a beginning, whoever wrote it: the colour's name and the length of the beginning.
pub(crate) fn colour_before(before: &str) -> Option<(&str, usize)> {
    let tag = &before[before.rfind('<')?..];
    let value = tag.strip_prefix(COLOURED)?.strip_suffix(")\">")?;
    let name = value.split(',').next()?.trim();
    NAMED.iter().any(|(n, _)| *n == name).then_some((name, tag.len()))
}

fn inside_call(value: &str) -> Option<&str> {
    ["rgb(", "rgba(", "hsl(", "hsla("].iter().find_map(|f| value.strip_prefix(f))?.strip_suffix(')')
}

/// A name, `#ff0`, `rgb(…)`, or one of Logseq's own colours with another in its place. Nothing that could lead out of the
/// rule or fetch anything.
fn is_colour(value: &str) -> bool {
    let is_name = |v: &str| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphabetic());
    let is_number = |v: &str| v.strip_prefix('#').is_some_and(|h| h.chars().all(|c| c.is_ascii_hexdigit()));
    let is_call =
        |v: &str| inside_call(v).is_some_and(|i| i.chars().all(|c| c.is_ascii_digit() || " ,.%/".contains(c)));
    let is_plain = |v: &str| is_name(v) || is_number(v) || is_call(v);
    let of_logseq = value.strip_prefix("var(--ls-highlight-color-").and_then(|v| v.strip_suffix(')'));
    value.len() <= 100
        && match of_logseq {
            Some(inside) => match inside.split_once(',') {
                Some((name, other)) => is_name(name.trim()) && is_plain(other.trim()),
                None => is_name(inside),
            },
            None => is_plain(value),
        }
}

/// The names of CSS that are dark, by the measure below; most are light.
const DARK: [&str; 48] = [
    "black",
    "blue",
    "blueviolet",
    "brown",
    "crimson",
    "darkblue",
    "darkcyan",
    "darkgreen",
    "darkmagenta",
    "darkolivegreen",
    "darkorchid",
    "darkred",
    "darkslateblue",
    "darkslategray",
    "darkslategrey",
    "darkviolet",
    "deeppink",
    "dimgray",
    "dimgrey",
    "dodgerblue",
    "firebrick",
    "forestgreen",
    "fuchsia",
    "green",
    "indianred",
    "indigo",
    "magenta",
    "maroon",
    "mediumblue",
    "mediumslateblue",
    "mediumvioletred",
    "midnightblue",
    "navy",
    "olive",
    "olivedrab",
    "orangered",
    "purple",
    "rebeccapurple",
    "red",
    "royalblue",
    "saddlebrown",
    "seagreen",
    "sienna",
    "slateblue",
    "slategray",
    "slategrey",
    "steelblue",
    "teal",
];

fn is_dark(color: &str) -> Option<bool> {
    let hex = |h: &str| match h.len() {
        3 | 4 => (0..3).map(|i| u32::from_str_radix(&h[i..i + 1], 16).ok().map(|n| n * 17)).collect(),
        6 | 8 => (0..3).map(|i| u32::from_str_radix(&h[2 * i..2 * i + 2], 16).ok()).collect(),
        _ => None,
    };
    let numbers = |i: &str| {
        let parts = i.split([' ', ',', '/']).filter(|p| !p.is_empty());
        parts.map(|p| p.parse().ok()).take(3).collect()
    };
    let parts: Option<Vec<u32>> = match color.strip_prefix('#') {
        Some(h) => hex(h),
        None if color.starts_with("rgb") => numbers(inside_call(color)?),
        None if color.starts_with("var(") => None,
        None if color.starts_with("hsl") => {
            // light enough by the third number; a name a program doesn't know gives no ground at all
            let light = inside_call(color)?.split([' ', ',', '/']).filter(|p| !p.is_empty()).nth(2)?;
            return light.trim_end_matches('%').parse::<u32>().ok().map(|light| light < 50);
        }
        None => return Some(DARK.contains(&color.to_ascii_lowercase().as_str())),
    };
    let &[red, green, blue] = parts?.as_slice() else { return None };
    Some(red * 30 + green * 59 + blue * 11 < 12_800)
}

/// Reads the bracket form. What stands between the words is a sign.
struct Reader<'a> {
    text: &'a str,
    base: usize,
}

impl Reader<'_> {
    /// The vector at `from`; answers where it ends.
    fn vector(&self, from: usize, depth: usize, found: &mut Vec<(Range<usize>, MarkKind)>) -> Option<usize> {
        let name_from = from + self.text[from..].strip_prefix("[:").map(|_| 2)?;
        let len = self.text[name_from..].find(|c: char| !c.is_ascii_alphanumeric())?;
        // `[:span.mine#one "words"]`: names for one's own styles
        let names = self.text[name_from + len..].find(|c: char| !(c.is_alphanumeric() || ".#-_".contains(c)))?;
        let mut at = self.blanks(name_from + len + names);
        let mut style = "";
        if self.text[at..].starts_with('{') {
            let end = at + self.map_end(&self.text[at..])?;
            let map = &self.text[at..end];
            if let Some(i) = map.find(":style") {
                let from = i + map[i..].find('"')? + 1;
                style = &map[from..from + map[from..].find('"')?];
            }
            at = self.blanks(end);
        }
        let name = &self.text[name_from..name_from + len];
        if name.eq_ignore_ascii_case("br") && self.text[at..].starts_with(']') {
            found.push((self.place(from..at + 1), MarkKind::Shown("\n".into()))); // a new line, also in the cell of a table
            return Some(at + 1);
        }
        let kind = look_of(name, style)?;
        if kind == Some(MarkKind::Quote) && depth > 0 {
            return None;
        }
        let mut sign = from;
        loop {
            let next = self.text[at..].chars().next()?;
            let (words, end) = match next {
                '"' => {
                    let len = self.text[at + 1..].find('"')?;
                    if self.text[at + 1..at + 1 + len].contains('\\') {
                        return None;
                    }
                    (at + 1..at + 1 + len, at + len + 2)
                }
                '[' if depth < DEEPEST => {
                    let end = self.vector(at, depth + 1, found)?;
                    (at..end, end)
                }
                ']' => {
                    found.push((self.place(sign..at + 1), MarkKind::Sign));
                    found.extend(kind.map(|kind| (self.place(from..at + 1), kind)));
                    return Some(at + 1);
                }
                _ => return None,
            };
            found.push((self.place(sign..words.start), MarkKind::Sign));
            sign = words.end;
            at = self.blanks(end);
        }
    }

    fn map_end(&self, text: &str) -> Option<usize> {
        let mut quoted = false;
        text.char_indices().find_map(|(i, c)| {
            quoted ^= c == '"';
            (c == '}' && !quoted).then_some(i + 1)
        })
    }
    fn blanks(&self, at: usize) -> usize {
        self.text.len() - self.text[at..].trim_start().len()
    }
    fn place(&self, part: Range<usize>) -> Range<usize> {
        self.base + part.start..self.base + part.end
    }
}

/// Only a quoted source on the opening tag. Other attributes are never passed to the renderer.
pub(crate) fn source(text: &str) -> Option<(&str, &str)> {
    text.strip_prefix('<')?;
    let outer = tag(text)?;
    // A player's layout wrapper belongs to it only when it holds nothing else.
    let (text, tag) = if outer.name.eq_ignore_ascii_case("div") && !outer.is_end {
        let body = text[outer.len..].trim().strip_suffix("</div>")?.trim();
        body.strip_prefix('<')?;
        let inner = tag(body)?;
        if inner.is_end
            || !inner.name.eq_ignore_ascii_case("iframe")
            || !body[inner.len..].trim().eq_ignore_ascii_case("</iframe>")
        {
            return None;
        }
        (body, inner)
    } else {
        (text, outer)
    };
    let inside = &text[..tag.len];
    let (_, value) = inside.split_once(" src=")?;
    let quote = value.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    Some((tag.name, value[1..].split_once(quote)?.0))
}

/// HTML in a text that a page outside of Tine may show as such (chapter 15). `is_meant`: written for that, and unseen in Tine;
/// else it stands in the text as HTML does, and some of it says only how words look, or is a player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenHtml {
    pub part: Range<usize>,
    pub html: String,
    pub is_meant: bool,
}

/// In order.
pub fn written_html(block: &rules::Block, kind: Kind) -> Vec<WrittenHtml> {
    let text = block.text();
    let has_any = text.contains('<') || text.contains("@@") || text.contains("#+");
    if text.len() > crate::paint::LONGEST || !has_any {
        return vec![];
    }
    let mut found = Vec::new();
    crate::slots::walk(&crate::meaning::parts_of(block, kind), &mut |met| {
        let (html, span, is_meant) = match met {
            Met::Block(ast::Block::Export { name, content, span: Some(span), .. })
            | Met::Words(ast::Inline::ExportSnippet { name, content, span: Some(span) })
                if name.eq_ignore_ascii_case("html") =>
            {
                (content.clone(), span, true)
            }
            Met::Block(ast::Block::RawHtml { text, span: Some(span) }) if is_block_of_html(text) => {
                (text.clone(), span, false)
            }
            Met::Words(ast::Inline::InlineHtml { text, span: Some(span) }) => (text.clone(), span, false),
            _ => return,
        };
        found.push(WrittenHtml { part: crate::meaning::own(*span), html, is_meant });
    });
    found.sort_by_key(|one| one.part.start);
    found
}

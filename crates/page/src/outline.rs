//! The blocks of a text as they lie in it: the one place that asks lsdoc where a block begins.
use crate::Kind;
use crate::card::head_in_first;
use lsdoc::OutlineHeaderKind;
use std::ops::Range;

/// What makes a line the beginning of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bullet {
    /// The head has none.
    Head,
    Dash,
    /// A Markdown heading that stands without a dash.
    Heading,
    Stars,
}

/// A line of a block: what belongs to the outline and not to the text, the text, the line end. Ranges of the source.
#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub(crate) prefix: Range<usize>,
    pub(crate) text: Range<usize>,
    pub(crate) end: Range<usize>,
}

#[derive(Clone, Debug)]
pub(crate) struct Part {
    pub(crate) bullet: Bullet,
    pub(crate) depth: u16,
    /// Of the blanks before the bullet, in bytes; in Org the number of stars.
    pub(crate) indent: usize,
    /// All lines, also blank ones at the end, which are not of the text.
    pub(crate) lines: Vec<Line>,
    /// How many lines are of the text.
    pub(crate) said: usize,
}

impl Part {
    pub(crate) fn text(&self, source: &str) -> String {
        let mut text = String::new();
        for (i, line) in self.lines[..self.said].iter().enumerate() {
            if i > 0 {
                text.push('\n');
            }
            text.push_str(&source[line.text.clone()]);
        }
        text
    }
    /// Where the text ends in the source.
    pub(crate) fn end_of_said(&self) -> usize {
        self.said.checked_sub(1).map_or(self.range().start, |last| self.lines[last].text.end)
    }
    pub(crate) fn range(&self) -> Range<usize> {
        match (self.lines.first(), self.lines.last()) {
            (Some(first), Some(last)) => first.prefix.start..last.end.end,
            _ => 0..0,
        }
    }
}

/// The head and the blocks of a text.
pub(crate) fn outline(source: &str, kind: Kind) -> Vec<Part> {
    let headers = lsdoc::parse_outline(source, kind.name()).map(|o| o.headers).unwrap_or_default();
    let begins = headers.first().map_or(source.len(), |h| h.line.start);
    let mut parts = vec![part(source, 0..begins, Bullet::Head, 0, 0, 0)];
    let mut above: Vec<u32> = Vec::new(); // the levels of the blocks this one may be under
    for (i, header) in headers.iter().enumerate() {
        let to = headers.get(i + 1).map_or(source.len(), |next| next.line.start);
        while above.last().is_some_and(|&level| level >= header.level) {
            above.pop();
        }
        let depth = above.len() as u16;
        above.push(header.level);
        let bullet = match header.kind {
            OutlineHeaderKind::MarkdownDashBullet => Bullet::Dash,
            OutlineHeaderKind::MarkdownUnbulletedAtxHeading => Bullet::Heading,
            OutlineHeaderKind::OrgHeadline => Bullet::Stars,
        };
        let line = &source[header.line.as_range()];
        let blanks: &[char] = if bullet == Bullet::Stars { &['*'] } else { &[' ', '\t'] };
        let indent = line.len() - line.trim_start_matches(blanks).len();
        let prefix = if bullet == Bullet::Heading { indent } else { header.structural_prefix.end - header.line.start };
        parts.push(part(source, header.line.start..to, bullet, depth, indent, prefix));
    }
    parts
}

/// The same of a whole file, where the head has one more form: a first bullet that says nothing but properties of the page
/// (chapter 13). It is what stands before the text of the head, with the blank lines before it.
pub(crate) fn outline_of_file(source: &str, kind: Kind) -> Vec<Part> {
    let mut parts = outline(source, kind);
    let [head, first, rest @ ..] = &parts[..] else { return parts };
    if head.said > 0 || first.bullet == Bullet::Heading || rest.first().is_some_and(|below| below.depth > 0) {
        return parts;
    }
    let text = first.text(source);
    if let Some(Range { start: from, .. }) = head_in_first(&text, kind) {
        let line = &first.lines[text[..from].matches('\n').count()].text;
        let begins = line.end - text[from..].find('\n').unwrap_or(text.len() - from);
        let head = part(source, 0..first.range().end, first.bullet, 0, first.indent, begins);
        parts.splice(0..2, [head]);
    }
    parts
}

/// Reads one block of a text again, of which is known how it begins.
pub(crate) fn part(
    source: &str,
    range: Range<usize>,
    bullet: Bullet,
    depth: u16,
    indent: usize,
    prefix: usize,
) -> Part {
    let mut lines = Vec::new();
    let mut at = range.start;
    let indented = &from_bullet(&source[range.clone()])[..indent];
    while at < range.end {
        let rest = &source[at..range.end];
        // the head may have line ends before its text
        let before = if lines.is_empty() && prefix <= rest.len() { prefix } else { 0 };
        let len = rest[before..].find(['\n', '\r']).map_or(rest.len(), |len| before + len);
        let end = if rest[len..].starts_with("\r\n") { 2 } else { usize::from(len < rest.len()) };
        let own = match (lines.is_empty(), bullet) {
            (true, _) => prefix.min(len),
            (false, Bullet::Dash) => own_blanks(indented, &rest[..len], 2),
            (false, Bullet::Heading) => own_blanks(indented, &rest[..len], 0),
            (false, Bullet::Head | Bullet::Stars) => 0,
        };
        lines.push(Line { prefix: at..at + own, text: at + own..at + len, end: at + len..at + len + end });
        at += len + end;
    }
    let mut said = lines.len();
    let least = usize::from(bullet != Bullet::Head);
    while said > least && source[lines[said - 1].text.clone()].trim().is_empty() {
        said -= 1;
    }
    Part { bullet, depth, indent, lines, said }
}

/// Without the blank lines before a bullet.
pub(crate) fn from_bullet(source: &str) -> &str {
    let blank = source.len() - source.trim_start().len();
    &source[source[..blank].rfind('\n').map_or(0, |end| end + 1)..]
}

/// How much of a further line is the indentation of its block: that of the bullet, and `more` blanks to stand under the
/// text. Of a line that is indented less, all.
fn own_blanks(indent: &str, line: &str, more: usize) -> usize {
    let same = if line.starts_with(indent) {
        indent.len()
    } else {
        line.bytes().take(indent.len()).take_while(|b| matches!(b, b' ' | b'\t')).count()
    };
    same + line[same..].bytes().take(more).take_while(|&b| b == b' ').count()
}

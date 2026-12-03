//! Block text, the physical layer: which bytes of a page file are which
//! block's header, layout, text and line break.
//!
//! lsdoc decides where a block starts ([`bound::parse_outline_bounded`]); this
//! crate owns no Markdown or Org grammar. A line ends at LF, CRLF or any other
//! CR, where lsdoc's source scanner ends it. A page whose outline puts two
//! blocks on one line is refused, so each block owns whole lines: its header
//! line after the structural prefix, then each later line after its removed
//! indent. A block's content is those texts joined by `"\n"`. The lines after
//! the last content line (an Org file's final empty lines; a Markdown file
//! that is one empty line) are not read: the trailer.
//!
//! Cost of [`Layout::read`]: one outline parse plus O(bytes); one record per
//! line and per block, no text copied.

pub mod block;
pub mod bound;

pub use block::{BlockText, Positions};

use std::ops::Range;

/// Task-marker words recognized by the block reader, in query vocabulary order.
pub const MARKERS: &[&str] = &[
    "TODO",
    "DOING",
    "DONE",
    "NOW",
    "LATER",
    "WAITING",
    "WAIT",
    "CANCELED",
    "CANCELLED",
    "STARTED",
    "IN-PROGRESS",
];

/// Finished task markers omitted from the open-tasks query and carry-over.
pub const DONE_MARKERS: &[&str] = &["DONE", "CANCELED", "CANCELLED"];

/// Whether a tag name can use the preferred bare spelling. An unfinished
/// name may be empty or end in a dot. O(name bytes), no parse or allocation.
pub fn is_bare_tag(name: &str, prefix: bool) -> bool {
    (prefix || (!name.is_empty() && !name.ends_with('.')))
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '/' | '.'))
}

/// Preferred spelling of an inserted tag. The rename writer additionally
/// checks the spelling in its context and may escape it or retain brackets.
pub fn tag_token(name: &str) -> String {
    if is_bare_tag(name, false) {
        format!("#{name}")
    } else {
        format!("#[[{name}]]")
    }
}

/// Which outline grammar the page is read with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    Markdown,
    Org,
}

/// Why a page has no blocks: the reader shows it as its unparsed text, which
/// a save writes back verbatim.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// lsdoc did not take ownership of the text, or its quote staircase is
    /// deeper than [`bound::SOURCE_QUOTE_DEPTH_MAX`].
    Unowned,
    /// An outline event has ranges, kind or level outside the parser's
    /// contract.
    Invalid,
    /// A header starts inside a line, or two share one: accepting it would
    /// give two blocks the same line, and a save would duplicate or drop text.
    SharedLine,
}

/// How many leading bytes of `line` the reader removes as layout when it
/// dedents by up to `dedent` bytes: spaces, tabs and form feeds (mldoc's
/// layout whitespace). The one answer for a continuation line's removed
/// indent and a header line's indentation (`usize::MAX`). O(min(dedent, line)).
pub fn removed_indent(line: &[u8], dedent: usize) -> usize {
    line.iter()
        .take(dedent)
        .take_while(|b| matches!(b, b' ' | b'\t' | 0x0c))
        .count()
}

/// `text` with every break (CRLF, LF, CR) written as one `"\n"`: what lsdoc
/// reads the outline from. Line indices and columns are the same in both.
/// O(bytes), a copy only when `text` has a CR.
pub fn lf_form(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains('\r') {
        std::borrow::Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

/// One block's header line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Slot {
    /// Index of the physical line.
    pub line: usize,
    /// lsdoc's structural level: a block nests under the nearest earlier
    /// block of a smaller level.
    pub level: u32,
    /// Leading bytes of the line that are structure, not block text:
    /// indentation plus `-` (and one space) for a dash bullet, the star run
    /// (and one space) for an Org headline, nothing for an unbulleted heading.
    pub prefix: usize,
    /// Leading layout bytes removed from each later line, at most: the
    /// bullet's content column, else 0.
    pub dedent: usize,
    /// Leading layout bytes of the header line.
    pub indent: usize,
}

/// One physical line: layout `start..layout_end`, text `..text_end`, break
/// `..end`; `at` is the text's offset in its owner's content.
#[derive(Clone, Copy, Debug)]
struct Line {
    start: usize,
    layout_end: usize,
    text_end: usize,
    end: usize,
    at: usize,
}

fn common_prefix(left: &[u8], right: &[u8]) -> usize {
    left.iter().zip(right).take_while(|(a, b)| a == b).count()
}

fn shared_indent<'a>(text: &'a [u8], lines: &[Line], end: usize, cap: usize) -> &'a [u8] {
    let mut shared: Option<&[u8]> = None;
    for line in lines.iter().take_while(|line| line.start < end) {
        let bytes = &text[line.start..line.text_end];
        let indent = removed_indent(bytes, usize::MAX);
        if indent == bytes.len() {
            continue;
        }
        let indent = &bytes[..indent.min(cap)];
        shared =
            Some(&indent[..shared.map_or(indent.len(), |prefix| common_prefix(prefix, indent))]);
        if shared == Some(&[]) {
            break;
        }
    }
    shared.unwrap_or_default()
}

/// The physical layer of one page file without its text.
#[derive(Clone, Debug)]
pub struct Layout {
    len: usize,
    lines: Vec<Line>,
    slots: Vec<Slot>,
    /// First trailer line.
    tail: usize,
}

impl Layout {
    /// Read `text`, whose [`lf_form`] is `lf` (lsdoc reads the outline from
    /// it), as a page in `format`. One bounded outline parse, O(bytes).
    pub fn read(text: &str, lf: &str, format: Format) -> Result<Self, Refusal> {
        let events =
            bound::parse_outline_bounded(lf, format == Format::Org).ok_or(Refusal::Unowned)?;
        Self::outlined(text, lf, format, &events)
    }

    /// Read LF clipboard text with the native header and continuation rules.
    /// Where a dash body owns a multiline literal, only a physical indent
    /// shared by its lines is layout. The literal reader supplies source
    /// ranges in order when the clipboard can contain a dedented literal.
    pub fn read_clipboard(
        text: &str,
        format: Format,
        literal_ranges: fn(&str) -> Vec<Range<usize>>,
    ) -> Result<Self, Refusal> {
        let mut layout = Self::read(text, text, format)?;
        if layout
            .slots
            .iter()
            .enumerate()
            .any(|(i, slot)| slot.dedent > 0 && layout.block(i).len() > 1)
        {
            let literals = literal_ranges(text);
            if !literals.is_empty() {
                layout.retain_literal_indent(text, &literals);
            }
        }
        Ok(layout)
    }

    /// The page of `text` from lsdoc's outline `events` of its LF form `lf`.
    fn outlined(
        text: &str,
        lf: &str,
        format: Format,
        events: &[lsdoc::OutlineHeader],
    ) -> Result<Self, Refusal> {
        use lsdoc::OutlineHeaderKind as K;
        let mut layout = Self::lexed(text, format);
        // Events come in source order: walk the lines once, with each line's
        // start in `lf`.
        let (mut line, mut lf_start, mut shared) = (0, 0, false);
        for header in events {
            while line < layout.lines.len() && lf_start < header.line.start {
                let l = layout.lines[line];
                lf_start += l.text_end - l.start + usize::from(l.end > l.text_end);
                line += 1;
            }
            let (prefix, content, at) = (header.structural_prefix, header.line_content, lf_start);
            let valid = matches!(
                (format, header.kind),
                (
                    Format::Markdown,
                    K::MarkdownUnbulletedAtxHeading | K::MarkdownDashBullet
                ) | (Format::Org, K::OrgHeadline)
            ) && header.level > 0
                && line < layout.lines.len()
                && at == header.line.start
                && content.slice(lf).is_some()
                && prefix.slice(lf).is_some()
                && prefix.start == at
                && prefix.end <= content.end
                && content.start == at
                && (at..=content.end).contains(&header.header_start);
            if !valid {
                return Err(Refusal::Invalid);
            }
            shared |=
                header.header_start != at || layout.slots.last().is_some_and(|s| s.line == line);
            let (physical, prefix_len) = (&mut layout.lines[line], prefix.end - at);
            physical.layout_end = physical.start + prefix_len;
            let dedent = match header.kind {
                K::MarkdownDashBullet if lf[..prefix.end].ends_with("- ") => prefix_len,
                K::MarkdownDashBullet => prefix_len + 1,
                _ => 0,
            };
            let indent = &text.as_bytes()[physical.start..physical.text_end];
            layout.slots.push(Slot {
                line,
                level: header.level,
                prefix: prefix_len,
                dedent,
                indent: removed_indent(indent, usize::MAX),
            });
        }
        if shared {
            return Err(Refusal::SharedLine);
        }
        layout.number(text);
        Ok(layout)
    }

    /// `text` with no blocks: every line is the preamble's (the reading of a
    /// page whose outline is refused). O(bytes).
    pub fn preamble_only(text: &str, format: Format) -> Self {
        let mut layout = Self::lexed(text, format);
        layout.number(text);
        layout
    }

    /// The lines of `text` and its trailer, nothing numbered. O(bytes).
    fn lexed(text: &str, format: Format) -> Self {
        let bytes = text.as_bytes();
        let (mut lines, mut start) = (Vec::new(), 0);
        while start < bytes.len() {
            let text_end =
                memchr::memchr2(b'\n', b'\r', &bytes[start..]).map_or(bytes.len(), |at| start + at);
            let end = match bytes.get(text_end) {
                None => text_end,
                Some(b'\r') if bytes.get(text_end + 1) == Some(&b'\n') => text_end + 2,
                Some(_) => text_end + 1,
            };
            lines.push(Line {
                start,
                layout_end: start,
                text_end,
                end,
                at: 0,
            });
            start = end;
        }
        let empty = |l: &Line| l.text_end == l.start;
        let tail = match format {
            Format::Org => lines.len() - lines.iter().rev().take_while(|l| empty(l)).count(),
            Format::Markdown if lines.len() == 1 && empty(&lines[0]) => 0,
            Format::Markdown => lines.len(),
        };
        Layout {
            len: text.len(),
            lines,
            slots: Vec::new(),
            tail,
        }
    }

    /// Remove each read line's indent and give its text its content offset.
    /// O(bytes).
    fn number(&mut self, text: &str) {
        let mut slots = self.slots.iter().peekable();
        let (mut dedent, mut at) = (0, 0);
        for (i, line) in self.lines[..self.tail].iter_mut().enumerate() {
            if let Some(slot) = slots.next_if(|s| s.line == i) {
                (dedent, at) = (slot.dedent, 0);
            } else {
                let bytes = &text.as_bytes()[line.start..line.text_end];
                line.layout_end = line.start + removed_indent(bytes, dedent);
            }
            line.at = at;
            at += line.text_end - line.layout_end + 1;
        }
    }

    fn retain_literal_indent(&mut self, text: &str, literals: &[Range<usize>]) {
        let mut slots = self.slots.iter().peekable();
        let mut literals = literals.iter().peekable();
        let (mut dedent, mut restored) = (0, 0);
        let (mut literal_end, mut literal_indent) = (0, &[][..]);
        let text = text.as_bytes();
        for i in 0..self.tail {
            let header = slots.next_if(|s| s.line == i);
            if let Some(slot) = header {
                (dedent, restored) = (slot.dedent, 0);
                literal_end = 0;
            }
            while let Some(range) = literals.next_if(|r| r.start < self.lines[i].end) {
                if range.start < literal_end || dedent == 0 {
                    continue;
                }
                let end = slots.peek().map_or(self.tail, |next| next.line);
                literal_end = range.end;
                literal_indent = shared_indent(
                    text,
                    &self.lines[i + usize::from(header.is_some())..end],
                    literal_end,
                    dedent,
                );
            }
            let line = &mut self.lines[i];
            line.at += restored;
            if header.is_none() && line.start < literal_end {
                let bytes = &text[line.start..line.text_end];
                let layout_end = line.start + common_prefix(bytes, literal_indent);
                restored += line.layout_end - layout_end;
                line.layout_end = layout_end;
            }
        }
    }

    /// The texts of `lines` of `text`, the text this layout was read from,
    /// joined by `"\n"`: a block's content for [`Layout::block`]. O(their bytes).
    pub fn content(&self, text: &str, lines: Range<usize>) -> String {
        let mut out = String::new();
        for (k, i) in lines.enumerate() {
            if k > 0 {
                out.push('\n');
            }
            out.push_str(&text[self.payload(i)]);
        }
        out
    }

    /// The blocks' header lines, in source order.
    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }
    /// The physical lines, in order.
    pub fn lines(&self) -> Range<usize> {
        0..self.lines.len()
    }
    /// Physical line `i`, its break included.
    pub fn line(&self, i: usize) -> Range<usize> {
        self.lines[i].start..self.lines[i].end
    }
    /// Where physical line `i`'s break starts.
    pub fn end(&self, i: usize) -> usize {
        self.lines[i].text_end
    }
    /// Bytes removed in front of line `i`: a header's structural prefix or a
    /// continuation's indent (none on a line nobody reads).
    pub fn removed(&self, i: usize) -> usize {
        self.lines[i].layout_end - self.lines[i].start
    }
    /// The text of line `i`: after what was removed, before the break.
    pub fn payload(&self, i: usize) -> Range<usize> {
        self.lines[i].layout_end..self.lines[i].text_end
    }
    /// Offset of line `i`'s text in its owner's content (0 on the trailer).
    pub fn offset(&self, i: usize) -> usize {
        self.lines[i].at
    }
    /// The line holding file byte `at`; the line count for the end of the
    /// file. O(log lines).
    pub fn line_at(&self, at: usize) -> usize {
        let before = self.lines.partition_point(|l| l.start <= at);
        (before + usize::from(at >= self.len)).saturating_sub(1)
    }
    /// The lines that are some owner's content (before the trailer).
    pub fn read_lines(&self) -> usize {
        self.tail
    }
    /// The first byte of the trailer (the file's length when there is none).
    pub fn read_end(&self) -> usize {
        self.lines.get(self.tail).map_or(self.len, |l| l.start)
    }
    /// The lines of block `n`'s content.
    pub fn block(&self, n: usize) -> Range<usize> {
        let end = self.slots.get(n + 1).map_or(self.tail, |s| s.line);
        self.slots[n].line..end
    }
    /// File byte of block `n`'s header line, if there is such a block.
    pub fn block_start(&self, n: usize) -> Option<usize> {
        Some(self.lines[self.slots.get(n)?.line].start)
    }
    /// File byte of offset `at` in the content of `lines` (an owner's lines):
    /// a `"\n"` maps to the end of the text before it, an offset past the end
    /// to the end of the last text. O(log lines).
    pub fn to_file(&self, lines: Range<usize>, at: usize) -> usize {
        let Some(first) = lines.clone().next() else {
            return 0;
        };
        let i = first + self.lines[first + 1..lines.end].partition_point(|l| l.at <= at);
        let line = self.lines[i];
        line.layout_end + (at - line.at).min(line.text_end - line.layout_end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsdoc::{OutlineHeader, OutlineHeaderKind, SourceRange};

    fn header(level: u32, header_start: usize, prefix: Range<usize>) -> OutlineHeader {
        let range = |start, end| SourceRange { start, end };
        OutlineHeader {
            kind: OutlineHeaderKind::MarkdownDashBullet,
            level,
            header_start,
            structural_prefix: range(prefix.start, prefix.end),
            line_content: range(0, 5),
            line: range(0, 6),
        }
    }

    /// lsdoc v0.5.14 gives every header its own bytes; two headers reported
    /// on one line, or one that starts inside its line, refuse the page.
    #[test]
    fn headers_sharing_a_line_refuse_the_page() {
        let text = "- - a\nb";
        let read =
            |events: &[OutlineHeader]| Layout::outlined(text, text, Format::Markdown, events);
        assert_eq!(read(&[header(1, 0, 0..2)]).unwrap().slots().len(), 1);
        for events in [
            vec![header(1, 0, 0..2), header(2, 0, 0..4)],
            vec![header(1, 2, 0..4)],
        ] {
            assert_eq!(read(&events).unwrap_err(), Refusal::SharedLine);
        }
    }

    #[test]
    fn an_event_off_its_line_is_invalid() {
        let text = "- a\n";
        let mut event = header(1, 0, 0..2);
        event.line = SourceRange { start: 1, end: 4 };
        let refusal = Layout::outlined(text, text, Format::Markdown, &[event]).unwrap_err();
        assert_eq!(refusal, Refusal::Invalid);
    }
}

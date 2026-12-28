//! The one reading of TQL text: which characters are a string, a page name, a
//! comment, a switched-off line, a date without quotes, or code. The pre-pass,
//! the printer and the places of errors all step through [`Scan`]; none of them
//! looks for a quote or a bracket itself.
//! Left to right, O(text), no I/O.
use super::macro_extent::sql_quoted_end;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Piece {
    /// `'…'` or `"…"`, SQL's doubled quote included. It may never close.
    Quoted,
    /// `[[name]]`. It may never close.
    Link,
    /// `#word` or `#[[name]]`, with all that is glued to it. [`tag_parts`]
    /// says which page it names and what is left over.
    Tag,
    /// `-- …` to the end of its line, or `/* … */`. Whether it switches a line
    /// off, [`switched_off`] answers.
    Comment,
    /// A word, or any other single character. [`unquoted_date`] knows a date.
    Code,
}

/// One pass over a text. The caller holds the position and goes from the end
/// of one piece to the next.
#[derive(Clone)]
pub(crate) struct Scan<'a> {
    text: &'a str,
    /// Open parentheses in the code read so far.
    pub(crate) groups: usize,
}

impl<'a> Scan<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Self { text, groups: 0 }
    }

    /// The piece that begins at `at`, and where it ends.
    pub(crate) fn piece(&mut self, at: usize) -> (Piece, usize) {
        let rest = &self.text.as_bytes()[at..];
        match rest[0] {
            quote @ (b'\'' | b'"') => (Piece::Quoted, sql_quoted_end(self.text, at, quote)),
            b'-' if rest.get(1) == Some(&b'-') => (Piece::Comment, line_end(self.text, at)),
            b'/' if rest.get(1) == Some(&b'*') => {
                let end = self.text[at + 2..].find("*/");
                (Piece::Comment, end.map_or(self.text.len(), |n| at + n + 4))
            }
            b'[' if rest.get(1) == Some(&b'[') => (Piece::Link, link_end(self.text, at)),
            b'#' => self.tag(at),
            first => {
                match first {
                    b'(' => self.groups += 1,
                    b')' => self.groups = self.groups.saturating_sub(1),
                    _ => {}
                }
                let in_word = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.');
                // The rest of the word, or of a character of several bytes.
                let goes_on = |b: &&u8| (**b & 0xC0) == 0x80 || in_word(first) && in_word(**b);
                (
                    Piece::Code,
                    at + 1 + rest[1..].iter().take_while(goes_on).count(),
                )
            }
        }
    }

    /// The next token of the query from `at` on and where it begins, past
    /// comments and switched-off lines; empty at the end of the text.
    pub(crate) fn next_token(mut self, mut at: usize) -> (usize, &'a str) {
        while at < self.text.len() {
            let (piece, end) = self.piece(at);
            let token = &self.text[at..end];
            match piece {
                Piece::Comment => {}
                _ if token.trim().is_empty() => {}
                _ => return (at, token),
            }
            at = end;
        }
        (at, "")
    }

    /// The word a tag stands in: to the next white space or comma, or to a `)`
    /// that closes a group of the query around it. Only a link directly behind
    /// the `#` may hold those.
    fn tag(&mut self, at: usize) -> (Piece, usize) {
        let mut parens = 0usize;
        let mut i = tag_link_end(self.text, at).unwrap_or(at + 1);
        while let Some(c) = self.text[i..].chars().next() {
            match c {
                ',' => break,
                space if space.is_whitespace() => break,
                '(' => parens += 1,
                ')' if parens > 0 => parens -= 1,
                ')' if self.groups > 0 => break,
                _ => {}
            }
            i += c.len_utf8();
        }
        (Piece::Tag, i)
    }
}

/// Where the link of the tag at `at` ends, when one stands directly behind the
/// `#`. A link holds no other link and no line break.
fn tag_link_end(text: &str, at: usize) -> Option<usize> {
    let name = text[at + 1..].strip_prefix("[[")?;
    let is_stop = |two: &[u8]| matches!(two, b"[[" | b"]]" | [b'\n' | b'\r', _]);
    let stop = name.as_bytes().windows(2).position(is_stop)?;
    name[stop..].starts_with("]]").then_some(at + 3 + stop + 2)
}

/// The page the tag at the start of `token`, a [`Piece::Tag`], names, and where
/// that tag ends; any text after it is left over. The block parser reads a word;
/// more than 64 punctuation marks in a row are not given to it, its cost is
/// quadratic in them and a query is outside content.
pub(crate) fn tag_parts(token: &str) -> Option<(String, usize)> {
    if let Some(end) = tag_link_end(token, 0) {
        return Some((token[3..end - 2].to_string(), end));
    }
    // A link further on is never part of the name.
    let word = token.split("[[").next()?;
    let mut runs = word.as_bytes().split(|byte| !byte.is_ascii_punctuation());
    if runs.any(|run| run.len() > 64) {
        return None;
    }
    tine_text::tags::tag_name(word)
}

/// Where the link at `at` ends: behind the first `]]`. A switched-off line is
/// no part of it, so a link that is still open there never closes.
fn link_end(text: &str, at: usize) -> usize {
    let mut end = at + 2;
    for line in text[end..].split_inclusive('\n') {
        if end > at + 2 && line.trim().starts_with("-- ") {
            break;
        }
        if let Some(close) = line.find("]]") {
            return end + close + 2;
        }
        end += line.len();
    }
    end
}

/// The run of switched-off lines whose first comment is at `at`: what each
/// line switches off, and where the last one ends. Empty for any other
/// comment: after other text, or a bare `--`, which separates two runs.
pub(crate) fn switched_off(text: &str, mut at: usize) -> (Vec<Range<usize>>, usize) {
    let is_indent = |c: char| c != '\n' && c.is_whitespace();
    let (mut lines, mut end) = (Vec::new(), at);
    let before = text[..at].trim_end_matches(is_indent);
    if !before.is_empty() && !before.ends_with('\n') {
        return (lines, end);
    }
    while text[at..].starts_with("-- ") {
        let line = &text[at + 3..line_end(text, at)];
        let payload = line.trim();
        if payload.is_empty() {
            break;
        }
        let start = at + 3 + (line.len() - line.trim_start().len());
        lines.push(start..start + payload.len());
        end = line_end(text, at);
        let below = text.get(end + 1..).unwrap_or("");
        at = text.len() - below.trim_start_matches(is_indent).len();
    }
    (lines, end)
}

pub(crate) fn has_note(text: &str) -> bool {
    let (mut scan, mut at) = (Scan::new(text), 0);
    while at < text.len() {
        let (piece, end) = scan.piece(at);
        if piece == Piece::Comment {
            return true;
        }
        at = end;
    }
    false
}

/// The end of the line `at` is in, before its line break.
fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |n| at + n)
}

/// Where the relative date (`-7d`, `+2w`) ends that begins at `at`, a place in
/// code. A query spells one as a string.
pub(crate) fn unquoted_date(text: &str, at: usize) -> Option<usize> {
    let digits = text[at..].strip_prefix(['-', '+'])?;
    let after = digits.trim_start_matches(|c: char| c.is_ascii_digit());
    let tail = after.strip_prefix(['d', 'w', 'm', 'y'])?;
    let whole = !tail.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
    (after.len() < digits.len() && whole).then(|| text.len() - tail.len())
}

/// Whether a page can have this name.
pub(crate) fn names_page(name: &str) -> bool {
    !tine_base::key_fold::page_key(name).is_empty() && !name.contains(['\n', '\r'])
}

/// `name` as a query refers to the page: `[[name]]` when that reads back as
/// the same name, else `ref('…')`.
pub(crate) fn page_ref(name: &str) -> String {
    let link = format!("[[{name}]]");
    if names_page(name) && Scan::new(&link).piece(0) == (Piece::Link, link.len()) {
        link
    } else {
        format!("ref({})", crate::print::sql_string(name))
    }
}

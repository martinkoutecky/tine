//! The one reading of TQL text: which characters are a string, a page name, a
//! comment, a switched-off line, a date without quotes, or code. The pre-pass,
//! a macro's options map, the printer and the places of errors all step
//! through [`Scan`]; none of them looks for a quote or a bracket itself.
//! Left to right, O(text), no I/O.
use super::macro_extent::{line_end, page_ref_end, past, sql_quoted_end};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Piece {
    /// `'…'` or `"…"`, SQL's doubled quote included. It may never close.
    Quoted,
    /// `[[name]]`. It may never close, nor may one inside a tag.
    Link,
    /// `#word`. Which page it names is the block parser's answer.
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
            b'/' if rest.get(1) == Some(&b'*') => (Piece::Comment, past(self.text, at + 2, "*/")),
            b'[' if rest.get(1) == Some(&b'[') => (Piece::Link, page_ref_end(self.text, at)),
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

    /// The word a tag stands in: to the next space or comma, or to a `)` that
    /// closes a group of the query around it. `[[…]]` inside it is whole.
    fn tag(&mut self, at: usize) -> (Piece, usize) {
        let bytes = self.text.as_bytes();
        let mut parens = 0usize;
        let mut i = at + 1;
        while i < bytes.len() {
            match bytes[i] {
                b',' => break,
                space if space.is_ascii_whitespace() => break,
                b'[' if bytes.get(i + 1) == Some(&b'[') => i = page_ref_end(self.text, i) - 1,
                b'(' => parens += 1,
                b')' if parens > 0 => parens -= 1,
                b')' if self.groups > 0 => break,
                _ => {}
            }
            i += 1;
        }
        (Piece::Tag, i)
    }
}

/// Where the options map begins that a macro's argument ends with: the first
/// `{` outside a link and a `'…'` from which an EDN map closes with the last
/// character. `Ok(None)` without one; `Err` when the argument ends inside a
/// string, a link or a `{:…` map, as it does when a `}}` in one cut it short.
pub(crate) fn options_map(text: &str) -> Result<Option<usize>, ()> {
    let bytes = text.as_bytes();
    let ends = map_ends(bytes);
    let (mut scan, mut at, mut cut) = (Scan::new(text), 0usize, false);
    while at < text.len() {
        let (piece, end) = scan.piece(at);
        let token = &text[at..end];
        cut |= match piece {
            Piece::Quoted => token.matches(bytes[at] as char).count() % 2 == 1,
            Piece::Link | Piece::Tag => token.contains("[[") && !token.contains("]]"),
            Piece::Comment | Piece::Code => false,
        };
        let hides = piece == Piece::Link || bytes[at] == b'\'';
        while at < end && !hides {
            if piece == Piece::Tag && bytes[at..].starts_with(b"[[") {
                at = page_ref_end(text, at);
                continue;
            }
            if bytes[at] == b'{' {
                if ends[at + 1] == text.len() {
                    return Ok(Some(at));
                }
                cut |= ends[at + 1] > text.len() && opens_map(&text[at..]);
            }
            at += 1;
        }
        at = end;
    }
    match cut {
        true => Err(()),
        false => Ok(None),
    }
}

/// Whether the `{` that `text` begins with opens a map of keywords.
pub(crate) fn opens_map(text: &str) -> bool {
    text[1..].trim_start().starts_with(':')
}

/// For every place, read as EDN from there on, the end of the map around it;
/// past the end of the text when it never closes. Right to left, so that
/// every place is read once, however many `{` might begin the map.
fn map_ends(bytes: &[u8]) -> Vec<usize> {
    let len = bytes.len();
    let mut maps = vec![len + 1; len + 2];
    // The same for the string around a place, and the next line break and `]]`.
    let mut strings = vec![len; len + 2];
    let (mut line, mut link) = (len, len);
    for at in (0..len).rev() {
        strings[at] = match bytes[at] {
            b'"' => at + 1,
            b'\\' => strings[at + 2],
            _ => strings[at + 1],
        };
        if bytes[at] == b'\n' {
            line = at;
        }
        if bytes[at..].starts_with(b"]]") {
            link = at + 2;
        }
        maps[at] = match bytes[at] {
            b'"' => maps[strings[at + 1]],
            b';' => maps[line],
            b'[' if bytes[at..].starts_with(b"[[") => maps[link],
            b'{' => maps[maps[at + 1]],
            b'}' => at + 1,
            _ => maps[at + 1],
        };
    }
    maps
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

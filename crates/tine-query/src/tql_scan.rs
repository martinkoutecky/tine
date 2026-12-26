//! The one reading of TQL text: which characters are a string, a page name, a
//! comment, a switched-off line, a date without quotes, or code. The pre-pass,
//! the macro's end, its options map, the printer and the places of errors all
//! step through [`Scan`]; none of them looks for a quote or a bracket itself.
//! Left to right, O(text), no I/O.
use super::macro_extent::{line_end, map_end, page_ref_end, past, sql_quoted_end};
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

    /// Where the form of a macro ends that is read from `at` on, and where the
    /// options map after it does: a `{` opens that map only when the map is the
    /// last thing in the macro (`is_last` of the text after it). Any other `{`,
    /// and what it encloses, is text, and the form ends at the first `}}`, as
    /// for the document parser. A lone `}` ends it too, with no macro there.
    /// Links and `'…'` hide a brace. A comment does not, for the macro closes
    /// before its line ends, nor does `"…"`: left open, it would run on into
    /// the text below. One look ahead per brace that none encloses.
    pub(crate) fn form_end(
        mut self,
        mut at: usize,
        is_last: impl Fn(&str) -> bool,
    ) -> Option<(usize, usize)> {
        let text = self.text;
        let bytes = text.as_bytes();
        // The ends of the comment, `"…"` or tag being read, and of the last braces
        // that hold no options map.
        let (mut exposed, mut enclosed, mut in_tag) = (0usize, 0usize, false);
        while at < text.len() {
            if at >= exposed {
                let (piece, end) = self.piece(at);
                match piece {
                    Piece::Quoted if bytes[at] == b'"' => (exposed, in_tag) = (end, false),
                    Piece::Comment | Piece::Tag => {
                        (exposed, in_tag) = (end, piece == Piece::Tag);
                    }
                    _ if !matches!(bytes[at], b'{' | b'}') => {
                        at = end;
                        continue;
                    }
                    _ => {}
                }
            }
            match bytes[at] {
                b'[' if at < exposed && in_tag && bytes.get(at + 1) == Some(&b'[') => {
                    at = page_ref_end(text, at);
                    continue;
                }
                b'}' if at >= enclosed || bytes.get(at + 1) == Some(&b'}') => {
                    return Some((at, at))
                }
                b'{' if at >= enclosed => {
                    let (closed, end) = map_end(text, at);
                    if closed && is_last(&text[end..]) {
                        return Some((at, end));
                    }
                    enclosed = end;
                }
                _ => {}
            }
            at += 1;
        }
        None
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

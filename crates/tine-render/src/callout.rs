//! The callout rule: a quote whose first paragraph opens with `[!KIND]` is a callout.

use std::ops::Range;

/// A callout's lead in its text: the bytes of the kind and where the title starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalloutLead {
    pub kind: Range<usize>,
    pub title: usize,
}

/// The lead of a quote's first plain text: `[!KIND]` (ASCII letters, digits, `_`), then
/// blanks, then a title on one line. `None` when `text` does not open a callout. O(text bytes).
pub fn callout_lead(text: &str) -> Option<CalloutLead> {
    let rest = text.strip_prefix("[!")?;
    let n = rest
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count();
    if n == 0 || rest.as_bytes().get(n) != Some(&b']') {
        return None;
    }
    let after = n + 3;
    let title = after
        + text[after..]
            .find(|c| !is_blank(c))
            .unwrap_or(text.len() - after);
    let one_line = !text[title..].contains(['\n', '\r', '\u{2028}', '\u{2029}']);
    one_line.then_some(CalloutLead {
        kind: 2..2 + n,
        title,
    })
}

/// The blanks a script's `\s` matches: Unicode white space and U+FEFF, not U+0085.
fn is_blank(c: char) -> bool {
    c == '\u{feff}' || c != '\u{85}' && c.is_whitespace()
}

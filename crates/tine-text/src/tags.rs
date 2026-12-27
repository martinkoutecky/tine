//! Visible tag membership for facets and sheet edits, and how a tag is written.
//!
//! Distinct from page identity (`tine_base::key_fold::PageKey`): keeps the
//! first spelling under trimmed lowercase without NFC normalization or slash
//! stripping. Native candidates carry Rust whitespace trimming; window callers
//! pass JS-trimmed candidates in one batch.

use lsdoc::ast::Inline;
use std::collections::HashSet;

/// Fold a pre-trimmed tag spelling for facet and sheet membership.
/// Lowercase only: no NFC normalization and no slash removal.
pub fn fold(trimmed: &str) -> String {
    trimmed.to_lowercase()
}

fn push(out: &mut Vec<String>, seen: &mut HashSet<String>, trimmed: &str) {
    if !trimmed.is_empty() && seen.insert(fold(trimmed)) {
        out.push(trimmed.to_owned());
    }
}

/// Ordered unique tag spellings from pre-trimmed candidates, keeping the first
/// non-empty spelling for each [`fold`] key.
pub fn members<'a>(candidates: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    for name in candidates {
        push(&mut out, &mut seen, name);
    }
    out
}

/// `#name` when the parser reads that as one tag with nothing left over, else `#[[name]]`: the ONE
/// rule, for a rename and (through `lsdoc-wasm`) for a tag the window inserts. A name with a
/// space or a bracket is always bracketed, as in Logseq (`handler/page.cljs`, `\s`), and so are
/// `+name` (at the start of a line, `#+name` is an Org directive) and `$name` (after an earlier
/// `$` on the line, `#$` closes the math). O(name).
pub fn tag_for(name: &str) -> String {
    let bare = format!("#{name}");
    let breaks = |c| crate::editor_text::is_js_whitespace(c) || matches!(c, '[' | ']');
    // Before the parse: completion asks about everything typed after a `#`, a whole heading included.
    if name.starts_with(['+', '$']) || name.contains(breaks) {
        return format!("#[[{name}]]");
    }
    match tag_name(&bare) {
        Some((_, end)) if end == bare.len() => bare,
        _ => format!("#[[{name}]]"),
    }
}

/// The page named by the plain tag that `word` begins with, and the byte where that tag ends: the
/// whole word is a tag when nothing is left over (`#it's` is `#it` and `'s`). O(word), but
/// quadratic in a run of punctuation.
pub fn tag_name(word: &str) -> Option<(String, usize)> {
    let nodes = crate::bound::parse_inline_bounded(word, "md")?;
    let [Inline::Tag { children, .. }, ..] = &nodes[..] else {
        return None;
    };
    match &children[..] {
        [Inline::Plain { text, span, .. }, ..] => Some((text.clone(), (*span)?.1)),
        _ => None,
    }
}

/// Ordered unique visible tags from parsed AST blocks (Rust-trimmed).
pub fn from_blocks(blocks: &[lsdoc::ast::Block]) -> Vec<String> {
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    crate::render::visit_visible_tags(blocks, false, |name, _| {
        push(&mut out, &mut seen, name.trim());
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_first_spelling_without_nfc_or_slash_stripping() {
        let got = members(["", "Alpha", "alpha", "Café", "Cafe\u{0301}", "/a/b/", "a/b"]);
        assert_eq!(got, vec!["Alpha", "Café", "Cafe\u{0301}", "/a/b/", "a/b"]);
    }

    #[test]
    fn fold_matches_case_without_nfc() {
        assert_eq!(fold("Task"), fold("task"));
        assert_ne!(fold("Café"), fold("Cafe\u{0301}"));
        assert_ne!(fold("/tag/"), fold("tag"));
    }

    #[test]
    fn tag_name_says_where_the_plain_tag_ends() {
        for (word, read) in [
            ("#foo.", Some(("foo", 4))),
            ("#foo.bar", Some(("foo.bar", 8))),
            ("#it's", Some(("it", 3))),
            ("#a#b", Some(("a", 2))),
            ("#\u{4e2d}:b", Some(("\u{4e2d}", 4))),
            ("#work[plan](private)", Some(("work", 5))),
            ("#[[a b]]", None),
            ("#", None),
            ("foo", None),
        ] {
            let read = read.map(|(name, end)| (name.to_owned(), end));
            assert_eq!(tag_name(word), read, "{word}");
        }
    }

    #[test]
    fn tag_for_brackets_leading_dollar() {
        assert_eq!(tag_for("$ABC"), "#[[$ABC]]");
    }
}

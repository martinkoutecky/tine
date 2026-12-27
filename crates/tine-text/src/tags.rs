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
    match crate::bound::parse_inline_bounded(&bare, "md").as_deref() {
        Some([Inline::Tag { children, .. }]) if matches!(children[..], [Inline::Plain { .. }]) => {
            bare
        }
        _ => format!("#[[{name}]]"),
    }
}

/// The page the `#word` that is `word` names in a block, `None` when the parser
/// reads no tag there, or two: `#foo.` names foo, `#[[a b]]` names "a b".
/// Also `None` with more than 64 punctuation marks in a row: the parser's cost
/// is quadratic in such a run, and a query is outside content.
pub fn tag_name(word: &str) -> Option<String> {
    let mut runs = word.as_bytes().split(|byte| !byte.is_ascii_punctuation());
    if runs.any(|run| run.len() > 64) {
        return None;
    }
    let nodes = crate::bound::parse_inline_bounded(word, "md")?;
    let mut tags = nodes.iter().filter_map(|node| match node {
        Inline::Tag { children, .. } => Some(crate::render::tag_text(children)),
        _ => None,
    });
    tags.next().filter(|_| tags.next().is_none())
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
    fn tag_name_is_the_name_the_block_shows() {
        for (word, name) in [
            ("#foo.", Some("foo")),
            ("#foo.bar", Some("foo.bar")),
            ("#[[a b]].", Some("a b")),
            ("#it's", Some("it")),
            ("#a#b", None),
            ("#", None),
            ("foo", None),
        ] {
            assert_eq!(tag_name(word).as_deref(), name, "{word}");
        }
        let long = "\u{4e2d}a-b".repeat(10_000);
        assert_eq!(tag_name(&format!("#{long}")), Some(long));
        // Text from outside cannot make the parser take seconds.
        for run in ["#", "#.", "#'"] {
            assert_eq!(tag_name(&run.repeat(32_000)), None);
        }
    }

    #[test]
    fn tag_for_brackets_leading_dollar() {
        assert_eq!(tag_for("$ABC"), "#[[$ABC]]");
    }
}

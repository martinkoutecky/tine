//! Visible tag membership for facets and sheet edits.
//!
//! Distinct from page identity (`tine_base::key_fold::PageKey`): keeps the
//! first spelling under trimmed lowercase without NFC normalization or slash
//! stripping. Native candidates carry Rust whitespace trimming; window callers
//! pass JS-trimmed candidates in one batch.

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
}

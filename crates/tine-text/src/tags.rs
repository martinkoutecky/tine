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

/// Stateful collector keeping ordered unique tag spellings by [`fold`].
struct Collector {
    out: Vec<String>,
    seen: HashSet<String>,
}

impl Collector {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            seen: HashSet::new(),
        }
    }

    fn push(&mut self, trimmed: &str) {
        if !trimmed.is_empty() && self.seen.insert(fold(trimmed)) {
            self.out.push(trimmed.to_owned());
        }
    }

    fn finish(self) -> Vec<String> {
        self.out
    }
}

/// Ordered unique tag spellings from pre-trimmed candidates, keeping the first
/// non-empty spelling for each [`fold`] key.
pub fn members<'a>(candidates: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut collector = Collector::new();
    for name in candidates {
        collector.push(name);
    }
    collector.finish()
}

/// Ordered unique visible tags from parsed AST blocks (Rust-trimmed).
pub fn from_blocks(blocks: &[lsdoc::ast::Block]) -> Vec<String> {
    let mut collector = Collector::new();
    crate::render::visit_visible_tags(blocks, false, |name, _| {
        collector.push(name.trim());
    });
    collector.finish()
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

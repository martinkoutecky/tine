//! Page-name identity shared by every native caller and the synchronous WASM adapter.
//! O(name bytes), no I/O or failure. Rust Unicode whitespace, contextual lowercase,
//! one slash at each boundary, then NFC; display spellings are never changed.

use unicode_normalization::UnicodeNormalization;

/// The ONE page-name identity key: trimmed + **Unicode** lowercase + NFC (the
/// OG/Logseq fold). Use this — never a bare
/// `to_ascii_lowercase`/`eq_ignore_ascii_case` on a
/// page name — so the ref/backlink index and the file/cache resolution agree on
/// identity (a non-ASCII name like `Über` must resolve the same everywhere). Display
/// uses the original casing.
pub fn page_key(name: &str) -> String {
    // Preserve Tine's historical surrounding-whitespace tolerance. Otherwise
    // this is OG page-name-sanity-lc: lowercase, remove one slash at each
    // boundary, then NFC (never NFKC or accent folding).
    fold_case(key_boundary(name))
}

/// Unicode lowercase followed by NFC, preserving whitespace and slashes.
/// Linear in the input bytes. ASCII is already NFC.
pub fn fold_case(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.to_lowercase().nfc().collect()
}

/// What [`page_key`] keeps of a name's boundary: surrounding whitespace and
/// then one slash at each end go. The written date reader reads this, so a
/// date reading factors through the key. Borrows a subslice without allocating.
pub fn key_boundary(name: &str) -> &str {
    let trimmed = name.trim();
    let without_leading = trimmed.strip_prefix('/').unwrap_or(trimmed);
    without_leading.strip_suffix('/').unwrap_or(without_leading)
}

#[cfg(test)]
#[path = "../tests/support/fold_inputs.rs"]
mod fold_inputs;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_key_preserves_boundary_and_case_order() {
        fn original(name: &str) -> String {
            let kept = key_boundary(name);
            if kept.is_ascii() {
                return kept.to_ascii_lowercase();
            }
            kept.to_lowercase().nfc().collect()
        }

        for name in fold_inputs::fold_inputs() {
            assert_eq!(page_key(&name), original(&name), "{name:?}");
        }
    }
}

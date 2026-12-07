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
    let kept = key_boundary(name);
    // ASCII is already NFC; boundary slashes cannot affect case folding.
    // Allocate only the returned key, including on hot namespace lookups.
    if kept.is_ascii() {
        return kept.to_ascii_lowercase();
    }
    kept.to_lowercase().nfc().collect()
}

/// What [`page_key`] keeps of a name's boundary: surrounding whitespace and
/// then one slash at each end go. The written date reader reads this, so a
/// date reading factors through the key. O(1), no allocation.
pub(crate) fn key_boundary(name: &str) -> &str {
    let trimmed = name.trim();
    let without_leading = trimmed.strip_prefix('/').unwrap_or(trimmed);
    without_leading.strip_suffix('/').unwrap_or(without_leading)
}

/// A file name folded for collision tests: [`page_key`], then upper and lower
/// again (so `ß` and `SS` meet), then NFC. Coarser than any filesystem's name
/// equivalence, never finer: two names some volume treats as one entry fold
/// alike. O(name bytes).
pub fn fold_file_name(name: &str) -> String {
    let key = page_key(name);
    // ASCII is already folded and NFC.
    if key.is_ascii() {
        return key;
    }
    key.to_uppercase().to_lowercase().nfc().collect()
}

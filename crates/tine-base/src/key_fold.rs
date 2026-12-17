//! Page-name identity shared by every native caller and the synchronous WASM adapter.
//! O(name bytes), no I/O or failure. Rust Unicode whitespace, contextual lowercase,
//! one slash at each boundary, then NFC; display spellings are never changed.

use serde::Serialize;
use unicode_normalization::UnicodeNormalization;

/// The ONE page-name identity key: trimmed + **Unicode** lowercase + NFC (the
/// OG/Logseq fold). Constructed only by [`page_key`]; fields stay private and
/// there is no unchecked string conversion or `Deref` to `str`.
///
/// Fabricating a key directly or converting from a raw string is rejected:
///
/// ```compile_fail,E0423
/// let _ = tine_base::key_fold::PageKey("alpha".to_owned());
/// ```
///
/// ```compile_fail,E0277
/// let _: tine_base::key_fold::PageKey = "alpha".into();
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "string"))]
pub struct PageKey(String);

impl PageKey {
    /// Borrow the folded key bytes for display, wire output or indexed lookup.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consume the key into its folded string at an explicit wire/storage boundary.
    pub fn into_string(self) -> String {
        self.0
    }

    /// Whether the folded key is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether every byte of the folded key is ASCII.
    pub fn is_ascii(&self) -> bool {
        self.0.is_ascii()
    }

    /// Byte length of the folded key.
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

impl std::fmt::Display for PageKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::borrow::Borrow<str> for PageKey {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for PageKey {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// The ONE page-name identity key: trimmed + **Unicode** lowercase + NFC (the
/// OG/Logseq fold). Use this — never a bare
/// `to_ascii_lowercase`/`eq_ignore_ascii_case` on a
/// page name — so the ref/backlink index and the file/cache resolution agree on
/// identity (a non-ASCII name like `Über` must resolve the same everywhere). Display
/// uses the original casing.
pub fn page_key(name: &str) -> PageKey {
    // Preserve Tine's historical surrounding-whitespace tolerance. Otherwise
    // this is OG page-name-sanity-lc: lowercase, remove one slash at each
    // boundary, then NFC (never NFKC or accent folding).
    PageKey(fold_case(key_boundary(name)))
}

/// Unicode lowercase followed by NFC, preserving whitespace and slashes.
/// Linear in the input bytes. ASCII is already NFC.
pub fn fold_case(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.to_lowercase().nfc().collect()
}

/// Borrow the folded page key of `name`, writing ASCII into `scratch` without allocating.
pub fn fold_into<'a>(name: &str, scratch: &'a mut String) -> std::borrow::Cow<'a, str> {
    let kept = key_boundary(name);
    if kept.is_ascii() {
        scratch.clear();
        scratch.extend(kept.bytes().map(|b| b.to_ascii_lowercase() as char));
        std::borrow::Cow::Borrowed(scratch.as_str())
    } else {
        std::borrow::Cow::Owned(fold_case(kept))
    }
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
            assert_eq!(page_key(&name).as_str(), original(&name), "{name:?}");
        }
    }
}

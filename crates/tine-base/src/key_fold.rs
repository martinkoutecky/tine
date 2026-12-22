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
    /// A page name's own text: `name` without the whitespace and byte marks
    /// (U+FEFF, which shows nothing) at its edges, as Logseq trims it.
    pub fn trim(name: &str) -> &str {
        name.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
    }

    /// Folded page key for `name` (same rule as [`page_key`]).
    pub fn of(name: &str) -> Self {
        page_key(name)
    }

    /// Boundary-trimmed spelling for `name` (same rule as [`key_boundary`]).
    pub fn boundary(name: &str) -> &str {
        key_boundary(name)
    }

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
    PageKey(match fold_page_key_into(name, &mut []) {
        Ok(0) => String::new(),
        Ok(_) => unreachable!(),
        Err(folded) => folded,
    })
}

/// Unicode lowercase followed by NFC, preserving whitespace and slashes.
/// Linear in the input bytes. ASCII is already NFC.
pub fn fold_case(text: &str) -> String {
    match fold_case_into(text, &mut []) {
        Ok(0) => String::new(),
        Ok(_) => unreachable!(),
        Err(folded) => folded,
    }
}

/// Full Unicode case-fold followed by NFC, preserving whitespace and slashes:
/// lowercase, then uppercase and lowercase again (so `ß` and `SS` meet), then
/// NFC. Coarser than any filesystem's case or normalization equivalence, never
/// finer. Linear in the input bytes; ASCII uses lowercase directly.
pub fn fold_case_full(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    fold_case(&fold_case(text).to_uppercase())
}

/// Folded page key without heap allocation for ASCII inputs up to 128 bytes.
/// Constructed only through [`page_key`]'s single fold body.
pub struct FoldedKey(FoldedKeyInner);

enum FoldedKeyInner {
    Inline([u8; 128], u8),
    Heap(PageKey),
}

impl FoldedKey {
    /// Fold `name` through the one [`page_key`] computation, storing ASCII keys
    /// up to 128 bytes inline without allocating.
    #[inline(never)]
    pub fn new(name: &str) -> Self {
        let mut buf = [0u8; 128];
        match fold_page_key_into(name, &mut buf) {
            Ok(len) => Self(FoldedKeyInner::Inline(buf, len as u8)),
            Err(folded) => Self(FoldedKeyInner::Heap(PageKey(folded))),
        }
    }

    /// Borrow the folded key bytes for indexed lookup.
    #[inline]
    pub fn as_str(&self) -> &str {
        match &self.0 {
            FoldedKeyInner::Inline(buf, len) => {
                std::str::from_utf8(&buf[..usize::from(*len)]).expect("ASCII is valid UTF-8")
            }
            FoldedKeyInner::Heap(key) => key.as_str(),
        }
    }

    /// Consume into an owned [`PageKey`] (allocates only for inline keys).
    pub fn into_page_key(self) -> PageKey {
        match self.0 {
            FoldedKeyInner::Inline(buf, len) => PageKey(
                String::from_utf8(buf[..usize::from(len)].to_vec()).expect("ASCII is valid UTF-8"),
            ),
            FoldedKeyInner::Heap(key) => key,
        }
    }
}

#[inline]
fn fold_page_key_into(name: &str, stack: &mut [u8]) -> Result<usize, String> {
    fold_case_into(key_boundary(name), stack)
}

#[inline]
fn fold_ascii_into(src: &[u8], dst: &mut [u8]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        *d = s.to_ascii_lowercase();
    }
}

#[inline]
fn fold_case_into(text: &str, stack: &mut [u8]) -> Result<usize, String> {
    if text.is_ascii() {
        if text.len() <= stack.len() {
            fold_ascii_into(text.as_bytes(), stack);
            return Ok(text.len());
        }
        return Err(text.to_ascii_lowercase());
    }
    Err(text.to_lowercase().nfc().collect())
}

/// What [`page_key`] keeps of a name's boundary: what [`PageKey::trim`] drops and
/// then one slash at each end go. The written date reader reads this, so a
/// date reading factors through the key. Borrows a subslice without allocating.
pub fn key_boundary(name: &str) -> &str {
    let trimmed = PageKey::trim(name);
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
            assert_eq!(
                FoldedKey::new(&name).as_str(),
                page_key(&name).as_str(),
                "{name:?}"
            );
        }
        let long = "A".repeat(200);
        assert_eq!(FoldedKey::new(&long).as_str(), page_key(&long).as_str());
        assert_eq!(FoldedKey::new(&long).into_page_key(), page_key(&long));
    }

    #[test]
    fn fold_case_full_folds_sharp_s_and_nfc_without_trimming() {
        for name in fold_inputs::fold_inputs() {
            let expected: String = name
                .to_lowercase()
                .nfc()
                .collect::<String>()
                .to_uppercase()
                .to_lowercase()
                .nfc()
                .collect();
            assert_eq!(fold_case_full(&name), expected, "{name:?}");
        }
        assert_eq!(fold_case_full("straße.md"), fold_case_full("STRASSE.md"));
        assert_eq!(
            fold_case_full("caf\u{00E9}.md"),
            fold_case_full("cafe\u{0301}.md")
        );
        assert_ne!(fold_case_full(" a.md"), fold_case_full("a.md"));
    }
}

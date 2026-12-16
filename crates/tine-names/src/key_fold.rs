//! File-name comparison for collision checks.

use tine_base::key_fold::page_key;
use unicode_normalization::UnicodeNormalization;

/// A file name folded for collision tests: [`page_key`], then upper and lower
/// again (so `ß` and `SS` meet), then NFC. Coarser than any filesystem's name
/// equivalence, never finer: two names some volume treats as one entry fold
/// alike. O(name bytes).
pub fn fold_file_name(name: &str) -> String {
    let key = page_key(name);
    // ASCII is already folded and NFC.
    if key.is_ascii() {
        return key.into_string();
    }
    key.as_str().to_uppercase().to_lowercase().nfc().collect()
}

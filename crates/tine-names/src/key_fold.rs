//! File-name comparison for collision checks.

use tine_base::key_fold::{fold_case_full, key_boundary};

/// A file name folded for collision tests: [`key_boundary`], then
/// [`fold_case_full`] (so `ß` and `SS` meet, NFC). Coarser than any
/// filesystem's name equivalence, never finer: two names some volume treats
/// as one entry fold alike, and no [`crate::page_key`] class is split.
/// O(name bytes).
pub fn fold_file_name(name: &str) -> String {
    fold_case_full(key_boundary(name))
}

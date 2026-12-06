//! Logseq built-in property membership and comparison of parsed property keys.
//! These answers work on one key at a time and need no graph or parser state.

use std::collections::HashSet;
use std::sync::OnceLock;

/// Logseq's hidden built-ins, including the registered SRS keys
/// (graph-parser/property.cljs and extensions/srs.cljs at 6e7afa8eb).
/// Each entry is in folded form, which also admits the legacy underscore names.
pub const HIDDEN_BUILT_IN_PROPERTY_KEYS: &[&str] = &[
    "id",
    "custom-id",
    "background-color",
    "heading",
    "collapsed",
    "created-at",
    "updated-at",
    "last-modified-at",
    "query-table",
    "query-properties",
    "query-sort-by",
    "query-sort-desc",
    "ls-type",
    "hl-type",
    "hl-page",
    "hl-stamp",
    "hl-color",
    "logseq.macro-name",
    "logseq.macro-arguments",
    "logseq.order-list-type",
    "logseq.tldraw.page",
    "logseq.tldraw.shape",
    "todo",
    "doing",
    "now",
    "later",
    "done",
    "card-last-interval",
    "card-repeats",
    "card-last-reviewed",
    "card-next-schedule",
    "card-ease-factor",
    "card-last-score",
];

const ALIAS: &str = "alias";
const ALIASES: &str = "aliases";

/// Logseq's editable built-ins that accept comma-separated links, in query
/// presentation order (graph-parser/property.cljs at 6e7afa8eb).
pub const LINKABLE_BUILT_IN_PROPERTY_KEYS: &[&str] = &[ALIAS, ALIASES, "tags"];

const OTHER_EDITABLE_BUILT_IN_PROPERTY_KEYS: &[&str] = &[
    "title",
    "icon",
    "template",
    "template-including-parent",
    "public",
    "filters",
    "exclude-from-graph-view",
    "logseq.query/nlp-date",
    "macro",
    "filetags",
    "logseq.color",
    "logseq.table.version",
    "logseq.table.compact",
    "logseq.table.headers",
    "logseq.table.hover",
    "logseq.table.borders",
    "logseq.table.stripes",
    "logseq.table.max-width",
];

/// Whether a raw key is a linkable built-in, ignoring case and edge padding.
pub fn is_og_linkable_property_key(key: &str) -> bool {
    is_untrimmed_og_linkable_property_key(key.trim())
}

/// Whether a parsed key is a linkable built-in, ignoring ASCII case.
pub fn is_untrimmed_og_linkable_property_key(key: &str) -> bool {
    LINKABLE_BUILT_IN_PROPERTY_KEYS
        .iter()
        .any(|built_in| key.eq_ignore_ascii_case(built_in))
}

/// Whether a header key declares aliases in Tine. Logseq's
/// graph-parser/extract.cljc reads only `alias` as a declaration.
pub fn is_page_alias_property_key(key: &str) -> bool {
    let key = key.trim();
    key.eq_ignore_ascii_case(ALIAS) || key.eq_ignore_ascii_case(ALIASES)
}

/// Whether a raw key is a hidden or editable Logseq built-in. O(key bytes).
pub fn is_og_built_in_property_key(key: &str) -> bool {
    is_folded_og_built_in_property_key(&fold_property_key(key))
}

/// The same membership test for a key the caller has already folded.
/// O(key bytes), with one shared set initialized on first use.
pub fn is_folded_og_built_in_property_key(key: &str) -> bool {
    static BUILT_IN: OnceLock<HashSet<&'static str>> = OnceLock::new();
    BUILT_IN
        .get_or_init(|| {
            HIDDEN_BUILT_IN_PROPERTY_KEYS
                .iter()
                .chain(OTHER_EDITABLE_BUILT_IN_PROPERTY_KEYS)
                .chain(LINKABLE_BUILT_IN_PROPERTY_KEYS)
                .copied()
                .collect()
        })
        .contains(key)
}

/// A key's comparison form. Trim Unicode whitespace, lowercase ASCII and
/// replace spaces and underscores with hyphens. O(key bytes).
pub fn fold_property_key(key: &str) -> String {
    key.trim()
        .chars()
        .map(|ch| {
            if ch.is_ascii() {
                char::from(fold_key_byte(ch as u8))
            } else {
                ch
            }
        })
        .collect()
}

/// The same folded key as UTF-8 bytes, without allocating.
pub fn folded_property_key_bytes(key: &str) -> impl ExactSizeIterator<Item = u8> + Clone + '_ {
    key.trim().bytes().map(fold_key_byte)
}

/// Compare a raw key with an already folded key, without allocating.
pub fn normalized_property_key_eq(key: &str, folded: &str) -> bool {
    let key = key.trim();
    key.len() == folded.len()
        && key
            .bytes()
            .zip(folded.bytes())
            .all(|(byte, expected)| fold_key_byte(byte) == expected)
}

fn fold_key_byte(byte: u8) -> u8 {
    match byte {
        b' ' | b'_' => b'-',
        _ => byte.to_ascii_lowercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owned_and_borrowed_folds_agree_on_property_spellings() {
        for (raw, folded) in [
            ("Id", "id"),
            (" Hl_Color ", "hl-color"),
            ("A B_c", "a-b-c"),
            ("\u{c9}COLE_x", "\u{c9}cole-x"),
            ("", ""),
            ("tine.View", "tine.view"),
        ] {
            assert_eq!(fold_property_key(raw), folded, "{raw:?}");
            assert!(normalized_property_key_eq(raw, folded), "{raw:?}");
        }
    }

    #[test]
    fn every_hidden_builtin_key_is_already_folded() {
        for key in HIDDEN_BUILT_IN_PROPERTY_KEYS {
            assert_eq!(fold_property_key(key), *key);
        }
    }
}

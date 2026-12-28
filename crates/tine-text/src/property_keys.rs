//! Logseq built-in property membership and comparison of parsed property keys.
//! These answers work on one key at a time and need no graph or parser state.

use std::collections::HashSet;
use std::sync::OnceLock;
use tine_base::property_key::{fold_property_key, folded_property_key_bytes};
use tine_config::ParseConfig;

/// Logseq's hidden built-ins, including the registered SRS keys
/// (graph-parser/property.cljs and extensions/srs.cljs at 6e7afa8eb).
/// Each entry is in folded form, which also admits the legacy underscore names.
/// Unparsed literal-value keys come first (`..HIDDEN_UNPARSED_END`), followed
/// by typed and SRS-extended keys.
pub const HIDDEN_BUILT_IN_PROPERTY_KEYS: &[&str] = &[
    // unparsed (OG `gp-property/unparsed-built-in-properties`)
    "id",
    "custom-id",
    "background-color",
    "query-properties",
    "query-sort-by",
    "ls-type",
    "hl-type",
    "hl-color",
    "logseq.macro-name",
    "logseq.macro-arguments",
    "logseq.order-list-type",
    "logseq.tldraw.page",
    "logseq.tldraw.shape",
    // typed (`built-in-property-types`) and SRS-extended
    "heading",
    "collapsed",
    "created-at",
    "updated-at",
    "last-modified-at",
    "query-table",
    "query-sort-desc",
    "hl-page",
    "hl-stamp",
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

const HIDDEN_UNPARSED_END: usize = 13;

const ALIAS: &str = "alias";
const ALIASES: &str = "aliases";

/// Logseq's editable built-ins that accept comma-separated links, in query
/// presentation order (graph-parser/property.cljs at 6e7afa8eb).
pub const LINKABLE_BUILT_IN_PROPERTY_KEYS: &[&str] = &[ALIAS, ALIASES, "tags"];

/// Non-linkable editable built-ins, partitioned so `..EDITABLE_UNPARSED_END`
/// holds the unparsed keys and `RENDER_HIDDEN_EDITABLE_RANGE` holds the block
/// render-hidden view, table and nlp-date keys.
const OTHER_EDITABLE_BUILT_IN_PROPERTY_KEYS: &[&str] = &[
    // unparsed, render-visible
    "title",
    "icon",
    "template",
    "filters",
    "macro",
    "filetags",
    // unparsed, block render-hidden (view + table)
    "logseq.color",
    "logseq.table.version",
    "logseq.table.compact",
    "logseq.table.headers",
    "logseq.table.hover",
    "logseq.table.borders",
    "logseq.table.stripes",
    "logseq.table.max-width",
    // typed, block render-hidden
    "logseq.query/nlp-date",
    // typed, render-visible
    "template-including-parent",
    "public",
    "exclude-from-graph-view",
];

const EDITABLE_UNPARSED_END: usize = 14;
const RENDER_HIDDEN_EDITABLE_RANGE: std::ops::Range<usize> = 6..15;

/// Keys stripped on block copy (`[0]`, R16 / OG `editor.cljs:1980`) and template apply (`[1]`).
/// Compared with [`same_field`]: `custom_id`, `:CUSTOM_ID:` and `custom-id` are one field.
pub(crate) const STRIP_COPY_KEYS: [&[&str]; 2] = [
    &["id", "custom_id"],
    &["id", "custom_id", "template", "template-including-parent"],
];

/// Whether a folded key is a built-in hidden from rendered block chips
/// (OG hidden built-ins plus view/table and `logseq.query/nlp-date` settings).
pub fn is_render_hidden_built_in_property_key(key: &str) -> bool {
    HIDDEN_BUILT_IN_PROPERTY_KEYS.contains(&key)
        || OTHER_EDITABLE_BUILT_IN_PROPERTY_KEYS[RENDER_HIDDEN_EDITABLE_RANGE].contains(&key)
}

/// Whether a raw key is a linkable built-in, ignoring case and edge padding.
pub fn is_og_linkable_property_key(key: &str) -> bool {
    is_untrimmed_og_linkable_property_key(key.trim())
}

/// Whether a parsed key is a linkable built-in, ignoring ASCII case.
pub(crate) fn is_untrimmed_og_linkable_property_key(key: &str) -> bool {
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
pub(crate) fn is_folded_og_built_in_property_key(key: &str) -> bool {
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

/// Shared field-equality predicate for property writers (Q09):
/// an invisible character beside `a` makes it another key; zero-alloc folded compare.
pub(crate) fn same_field(a: &str, b: &str) -> bool {
    let ok = |s: &str| {
        s.as_bytes().first().is_some_and(u8::is_ascii_graphic)
            && s.as_bytes().last().is_some_and(u8::is_ascii_graphic)
    };
    let b = if ok(b) { b } else { b.trim() };
    a.len() == b.len()
        && (ok(a) || a.trim().len() == a.len())
        && folded_property_key_bytes(a).eq(folded_property_key_bytes(b))
}

/// Formats that can carry a new row under this spelling. Bit 0 is Markdown and bit 1 is Org.
/// O(key bytes), with no allocation or parse.
#[inline(never)]
pub fn block_property_key_formats(key: &str) -> u8 {
    // Logseq's valid-property-name? checks an EDN keyword after mldoc's row grammar.
    let bytes = key.as_bytes();
    if bytes.is_empty()
        || bytes[0] == b'#'
        || key.contains(char::is_whitespace)
        || bytes
            .iter()
            .any(|byte| b":\"|^()[]{}\\;,@`~".contains(byte))
    {
        return 0;
    }
    if let Some(slash) = bytes.iter().position(|&byte| byte == b'/') {
        let name = &bytes[slash + 1..];
        if bytes != b"/"
            && (slash == 0
                || name.is_empty()
                || name != b"/" && (name[0].is_ascii_digit() || name.contains(&b'/')))
        {
            return 0;
        }
    }
    if key.eq_ignore_ascii_case("end") {
        1
    } else {
        3
    }
}

/// Formats accepting `identity` in place of a space-named sheet column's `key`.
/// None when that is a built-in name: the column is the user's own. The caller
/// supplies the shared fold. O(key bytes), with no allocation or parse.
pub fn sheet_property_key_fallback_formats(key: &str, identity: &str) -> u8 {
    if !key.contains(' ') || key.trim() != key || is_folded_og_built_in_property_key(identity) {
        return 0;
    }
    block_property_key_formats(identity)
}

fn contains_config_key(list: &[String], key: &str) -> bool {
    list.iter()
        .any(|candidate| fold_property_key(candidate.trim_start_matches(':')) == key)
}

/// OG `separated-by-commas?` (`text.cljs:141-146`).
pub fn separated_by_commas(key: &str, config: &ParseConfig) -> bool {
    is_untrimmed_og_linkable_property_key(key)
        || contains_config_key(&config.separated_by_commas, key)
}

/// Step 1's key test: OG `parse-property`'s first `cond` branch
/// (`text.cljs:169-176`), reading the unparsed partitions of
/// [`HIDDEN_BUILT_IN_PROPERTY_KEYS`] and `OTHER_EDITABLE_BUILT_IN_PROPERTY_KEYS`.
pub(crate) fn reference_parsing_suppressed(key: &str, config: &ParseConfig) -> bool {
    HIDDEN_BUILT_IN_PROPERTY_KEYS[..HIDDEN_UNPARSED_END].contains(&key)
        || OTHER_EDITABLE_BUILT_IN_PROPERTY_KEYS[..EDITABLE_UNPARSED_END].contains(&key)
        || contains_config_key(&config.ignored_page_references_keywords, key)
}

/// The normalized keys whose value shows each comma item as a page link on
/// screen: [`separated_by_commas`] keys that [`reference_parsing_suppressed`]
/// does not exclude (OG `property-cp` renders a ref set only for a parsed
/// value). Built-ins first, then configured keys in config order, no repeats.
/// O(configured keys).
pub fn linkable_property_keys(config: &ParseConfig) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for key in LINKABLE_BUILT_IN_PROPERTY_KEYS.iter().copied().chain(
        config
            .separated_by_commas
            .iter()
            .map(|key| key.trim_start_matches(':')),
    ) {
        let key = fold_property_key(key);
        if !reference_parsing_suppressed(&key, config) && !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

/// Whether `key` is hidden from the user: a built-in, a `tine.*` key of Tine's
/// own, or one of `configured` (`:block-hidden-properties`).
pub fn hidden(key: &str, configured: &[String]) -> bool {
    let key = fold_property_key(key);
    // OG 6e7afa8eb: util/property.cljs built-in-properties aliases the HIDDEN
    // set, not editable-built-in-properties. Tine additionally hides tine.*.
    key.starts_with("tine.")
        || HIDDEN_BUILT_IN_PROPERTY_KEYS.contains(&key.as_str())
        || configured
            .iter()
            .any(|k| fold_property_key(k.trim_start_matches(':')) == key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tine_base::property_key::normalized_property_key_eq;

    #[test]
    fn new_block_property_rows_read_back_under_the_supplied_key() {
        let long = "a".repeat(8192);
        for (key, md, org) in [
            ("rank", true, true),
            ("Due Date", false, false),
            ("due_date", true, true),
            ("due-date", true, true),
            ("a.b", true, true),
            ("a/b", true, true),
            ("a/b/c", false, false),
            ("a/2", false, false),
            ("a/", false, false),
            ("/a", false, false),
            ("RANK", true, true),
            ("a:b", false, false),
            (" rank", false, false),
            ("rank ", false, false),
            ("", false, false),
            ("bad#key", true, true),
            ("bad[[key", false, false),
            ("équipe", true, true),
            (&long, true, true),
            ("id", true, true),
            ("collapsed", true, true),
            ("tine.view", true, true),
            ("tine.fields", true, true),
            ("---", true, true),
            ("end", true, false),
            ("END", true, false),
            ("#+name", false, false),
            ("bad=key", true, true),
            ("bad;key", false, false),
            ("two\twords", false, false),
            ("two\u{a0}words", false, false),
            ("bad((key", false, false),
            ("bad{{key", false, false),
            ("bad`key", false, false),
            ("state", true, true),
        ] {
            for (org, readable) in [(false, md), (true, org)] {
                assert_eq!(
                    block_property_key_formats(key) & (if org { 2 } else { 1 }) != 0,
                    readable,
                    "{key:?} {org}"
                );
            }
        }
    }

    #[test]
    fn new_sheet_property_keys_use_the_fold_only_for_writable_space_names() {
        for (key, expected) in [
            ("Due Date", Some("due-date")),
            ("Mixed Name_Key", Some("mixed-name-key")),
            ("Révision élève", Some("révision-élève")),
            ("Two  Words", Some("two--words")),
            ("Ready", None),
            ("due_date", None),
            ("due-date", None),
            ("", None),
            ("  ", None),
            (" rank ", None),
            ("bad:key", None),
            ("bad : key", None),
            ("bad [key]", None),
            ("bad| key", None),
            ("# summary", None),
            ("two\t words", None),
            ("two\u{a0} words", None),
            ("END", None),
        ] {
            let identity = fold_property_key(key);
            let formats = sheet_property_key_fallback_formats(key, &identity);
            for format in [1, 2] {
                assert_eq!(
                    (formats & format != 0).then_some(identity.as_str()),
                    expected,
                    "{key:?}"
                );
            }
        }
    }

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

    #[test]
    fn same_field_matches_folded_without_allocating() {
        let cases = [
            ("created_at", "created-at", true),
            ("Created_At", "created at", true),
            ("due-date", "  Due_Date ", true),
            (" id", "id", false),
            ("\u{00a0}id", "id", false),
            ("\u{feff}id", "id", false),
            ("a", "ab", false),
            ("\u{c9}COLE_x", "\u{c9}cole-x", true),
        ];
        for (a, b, want) in cases {
            assert_eq!(same_field(a, b), want, "{a:?} vs {b:?}");
            assert_eq!(
                same_field(a, b),
                a == a.trim() && normalized_property_key_eq(a, &fold_property_key(b)),
                "{a:?} vs {b:?}"
            );
        }
    }

    #[test]
    fn builtin_partitions_match_og_property_sets() {
        let cfg = ParseConfig::default();
        let srs: HashSet<&str> = [
            "card-last-interval",
            "card-repeats",
            "card-last-reviewed",
            "card-next-schedule",
            "card-ease-factor",
            "card-last-score",
        ]
        .into_iter()
        .collect();
        let typed: HashSet<&str> = [
            "template-including-parent",
            "public",
            "exclude-from-graph-view",
            "logseq.query/nlp-date",
            "heading",
            "collapsed",
            "created-at",
            "updated-at",
            "last-modified-at",
            "query-table",
            "query-sort-desc",
            "hl-page",
            "hl-stamp",
            "todo",
            "doing",
            "now",
            "later",
            "done",
        ]
        .into_iter()
        .collect();
        let all: HashSet<&str> = HIDDEN_BUILT_IN_PROPERTY_KEYS
            .iter()
            .chain(OTHER_EDITABLE_BUILT_IN_PROPERTY_KEYS)
            .chain(LINKABLE_BUILT_IN_PROPERTY_KEYS)
            .copied()
            .collect();
        let want_unparsed: HashSet<&str> = all
            .iter()
            .copied()
            .filter(|k| {
                !srs.contains(k)
                    && !LINKABLE_BUILT_IN_PROPERTY_KEYS.contains(k)
                    && !typed.contains(k)
            })
            .collect();
        let got_unparsed: HashSet<&str> = all
            .iter()
            .copied()
            .filter(|k| reference_parsing_suppressed(k, &cfg))
            .collect();
        assert_eq!(got_unparsed, want_unparsed);
        assert_eq!(got_unparsed.len(), 27);
        let want_render_hidden: HashSet<&str> = HIDDEN_BUILT_IN_PROPERTY_KEYS
            .iter()
            .copied()
            .chain([
                "logseq.color",
                "logseq.query/nlp-date",
                "logseq.table.version",
                "logseq.table.compact",
                "logseq.table.headers",
                "logseq.table.hover",
                "logseq.table.borders",
                "logseq.table.stripes",
                "logseq.table.max-width",
            ])
            .collect();
        let got_render_hidden: HashSet<&str> = all
            .iter()
            .copied()
            .filter(|k| is_render_hidden_built_in_property_key(k))
            .collect();
        assert_eq!(got_render_hidden, want_render_hidden);
    }
}

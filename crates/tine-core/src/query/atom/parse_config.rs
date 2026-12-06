//! The parse-relevant config slice and the two key tests the reference
//! walker reads (moved out of `query/atom.rs` unchanged, conceptual model
//! step 2 batch 6).

use tine_text::property_keys::{fold_property_key, is_untrimmed_og_linkable_property_key};

/// The parse-relevant slice of the graph config the atomizer and registry
/// read (master `config::ParseConfig`, SPEC §5.8), filled from `config.edn`
/// by [`ParseConfig::from_config`].
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ParseConfig {
    pub separated_by_commas: Vec<String>,
    pub ignored_page_references_keywords: Vec<String>,
    pub hidden_properties: Vec<String>,
    pub journal_page_title_format: Option<String>,
    pub journal_file_name_format: Option<String>,
}

impl ParseConfig {
    pub fn default_ref() -> &'static Self {
        static DEFAULT: std::sync::OnceLock<ParseConfig> = std::sync::OnceLock::new();
        DEFAULT.get_or_init(Self::default)
    }
}

/// OG `gp-property/unparsed-built-in-properties` (`property.cljs:110-121`):
/// `(hidden-built-in ∪ editable-built-in) − built-in-extended(∅) −
/// editable-linkable − keys(built-in-property-types)`. The literal-value
/// subset is listed in folded spelling.
const UNPARSED_BUILT_IN_PROPERTIES: &[&str] = &[
    // from hidden-built-in-properties (`property.cljs:68-79`)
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
    // from editable-built-in-properties (`property.cljs:58-66`)
    "title",
    "icon",
    "template",
    "filters",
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

fn contains_config_key(list: &[String], key: &str) -> bool {
    list.iter()
        .any(|candidate| fold_property_key(candidate.trim_start_matches(':')) == key)
}

/// OG `separated-by-commas?` (`text.cljs:141-146`).
pub(crate) fn separated_by_commas(key: &str, config: &ParseConfig) -> bool {
    is_untrimmed_og_linkable_property_key(key)
        || contains_config_key(&config.separated_by_commas, key)
}

/// Step 1's key test: OG `parse-property`'s first `cond` branch
/// (`text.cljs:169-176`).
pub(crate) fn reference_parsing_suppressed(key: &str, config: &ParseConfig) -> bool {
    UNPARSED_BUILT_IN_PROPERTIES.contains(&key)
        || contains_config_key(&config.ignored_page_references_keywords, key)
}

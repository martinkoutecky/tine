//! The parse-relevant slice of the graph configuration.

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

    /// The graph's journal date answerer, as [`crate::Config::journal_format`].
    pub fn journal_format(&self) -> crate::date::JournalFormat {
        crate::date::JournalFormat::new(
            self.journal_file_name_format.as_deref(),
            self.journal_page_title_format.as_deref(),
        )
    }

    /// Parse `s` against the effective journal title format alone (never the
    /// filename format or fallback parse list).
    pub fn parse_title(&self, s: &str) -> Option<crate::date::JournalDate> {
        crate::date::parse_title_with(self.journal_page_title_format.as_deref(), s)
    }

    /// The parse-relevant slice of `config`. O(configured keys).
    pub fn from_config(config: &crate::Config) -> ParseConfig {
        ParseConfig {
            separated_by_commas: config.separated_by_commas.clone(),
            ignored_page_references_keywords: config.ignored_page_references_keywords.clone(),
            hidden_properties: config.block_hidden_properties.clone(),
            journal_page_title_format: config.journal_page_title_format.clone(),
            journal_file_name_format: config.journal_file_name_format.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ParseConfig`'s derived default (it compiles into wasm, without
    /// `Config`) is the slice of `Config::default()`.
    #[test]
    fn the_default_parse_config_is_the_default_configs_slice() {
        assert_eq!(
            ParseConfig::default(),
            ParseConfig::from_config(&crate::Config::default())
        );
    }
}

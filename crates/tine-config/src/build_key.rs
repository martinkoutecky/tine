//! The build key: which settings the page build and its indexes read.
use crate::Config;
use sha2::{Digest, Sha256};

impl Config {
    /// The key of the config a generation was built under: exactly the settings
    /// the build and index path reads (parsing, page identity and the file set,
    /// journals, search folding, reference exclusions, property pages), by value.
    /// A config edited while Tine was closed falls the launch back to the
    /// initial build only when it moves one of these; an edit to any other
    /// setting (UI, shortcuts, macros, favorites) keeps the checkpoint, because
    /// nothing it holds was derived from that setting.
    ///
    /// The pattern names every field (no `..`), so a new `Config` field does not
    /// compile until it is classified here, and tine-store's
    /// `the_config_key_is_exactly_what_the_build_reads` scans tine-store and
    /// every tine-core and tine-config function that receives a `Config`: a
    /// field read there that is bound `_` below fails it, as does a keyed field
    /// no longer read.
    pub fn build_key(&self) -> [u8; 32] {
        let Config {
            journals_dir,
            pages_dir,
            hidden,
            hidden_parse_failed_closed,
            block_hidden_properties,
            separated_by_commas,
            ignored_page_references_keywords,
            property_pages_enabled,
            property_pages_excludelist,
            favorites_page,
            journal_file_name_format,
            journal_page_title_format,
            journal_stem_title_format,
            preferred_format,
            file_name_format,
            enable_search_remove_accents,
            // Read only by the app and by display metadata (`GraphMeta`), which
            // the generation does not hold.
            preferred_workflow: _,
            shortcuts: _,
            all_pages_public: _,
            start_of_week: _,
            linked_references_collapsed_threshold: _,
            ref_default_open_blocks_level: _,
            default_journal_template: _,
            default_journal_queries: _,
            disable_scheduled_and_deadline_query: _,
            scheduled_future_days: _,
            journal_config_diagnostics: _,
            journal_title_format_missing_year: _,
            default_home: _,
            favorites: _,
            mobile_gestures_disabled_in_block_with_tags: _,
            quick_capture_template_text: _,
            quick_capture_template_media: _,
            quick_capture_default_page: _,
            quick_capture_insert_today: _,
            quick_capture_redirect_page: _,
            macros: _,
            enable_timetracking: _,
            show_brackets: _,
            enable_tooltip: _,
            enable_journals: _,
            doc_mode_enter_for_new_block: _,
            logical_outdenting: _,
            logbook: _,
            guide_announced: _,
        } = self;
        let fields: [(&str, String); 16] = [
            ("journals_dir", format!("{journals_dir:?}")),
            ("pages_dir", format!("{pages_dir:?}")),
            ("hidden", format!("{hidden:?}")),
            (
                "hidden_parse_failed_closed",
                format!("{hidden_parse_failed_closed:?}"),
            ),
            (
                "block_hidden_properties",
                format!("{block_hidden_properties:?}"),
            ),
            ("separated_by_commas", format!("{separated_by_commas:?}")),
            (
                "ignored_page_references_keywords",
                format!("{ignored_page_references_keywords:?}"),
            ),
            (
                "property_pages_enabled",
                format!("{property_pages_enabled:?}"),
            ),
            (
                "property_pages_excludelist",
                format!("{property_pages_excludelist:?}"),
            ),
            ("favorites_page", format!("{favorites_page:?}")),
            (
                "journal_file_name_format",
                format!("{journal_file_name_format:?}"),
            ),
            (
                "journal_page_title_format",
                format!("{journal_page_title_format:?}"),
            ),
            (
                "journal_stem_title_format",
                format!("{journal_stem_title_format:?}"),
            ),
            ("preferred_format", format!("{preferred_format:?}")),
            ("file_name_format", format!("{file_name_format:?}")),
            (
                "enable_search_remove_accents",
                format!("{enable_search_remove_accents:?}"),
            ),
        ];
        let mut hash = Sha256::new();
        for (name, value) in fields {
            // Length-prefixed, so no two field lists encode alike.
            for part in [name.as_bytes(), value.as_bytes()] {
                hash.update((part.len() as u64).to_le_bytes());
                hash.update(part);
            }
        }
        hash.finalize().into()
    }
}

//! Pure rename decision owner: name substitution (T12), single-site spelling
//! and tag emission (T12, Q35), K33 header member union & alias release,
//! source selection (T1/K33), and rename/merge effect preview (T13).

use std::borrow::Cow;
use std::collections::HashMap;

use tine_base::key_fold::page_key;
use tine_base::property_key::fold_property_key;
use tine_config::date::JournalFormat;
use tine_config::FileNameFormat;

use crate::identity::{ancestors, persisted_page, PageId};
use crate::target::Inventory;

mod members;
mod query;
mod spelling;

pub use members::{merge_members, release_alias_line, AliasLineEdit, TagUnion};
#[cfg(test)]
pub(crate) use query::test_query_macros::TestQueryMacros;
pub use query::{QueryMacroPages, QueryMacros};
pub(crate) use spelling::propose_query_macro;
pub use spelling::{
    bracket_name, emit_tag, file_stem_spelling, headline_tag_ok, markdown_page_link,
    member_spelling, propose, reads_reference, reference_spelling, retained_inner, FileLabel,
    ProposedEdit, QueryTokenEdit, SiteKind, SiteRefusal, SiteSpec, TagForm,
};

/// Single-owner rename substitution map: maps old page keys to new display
/// names, carries the property-key fold map for property-key sites, and pins
/// journal days under the captured [`JournalFormat`] (O1, O2).
#[derive(Clone)]
pub struct Substitution<'a> {
    pages: Cow<'a, HashMap<String, String>>,
    keys: HashMap<String, String>,
    file_name_format: FileNameFormat,
    days: Option<&'a JournalFormat>,
}

impl<'a> Substitution<'a> {
    /// Construct a substitution from a pre-keyed map (`page_key(old) -> new`).
    pub fn from_keyed(
        pages: HashMap<String, String>,
        file_name_format: FileNameFormat,
        days: Option<&'a JournalFormat>,
    ) -> Self {
        let keys = pages
            .iter()
            .map(|(old, to)| (fold_property_key(old), to.clone()))
            .collect();
        Self {
            pages: Cow::Owned(pages),
            keys,
            file_name_format,
            days,
        }
    }

    /// Borrow a pre-keyed substitution map without building property-key folds.
    pub fn from_borrowed(
        pages: &'a HashMap<String, String>,
        days: Option<&'a JournalFormat>,
    ) -> Self {
        Self {
            pages: Cow::Borrowed(pages),
            keys: HashMap::new(),
            file_name_format: FileNameFormat::TripleLowbar,
            days,
        }
    }

    /// Build the keyed namespace map (`page_key(old) -> new`) for `old -> new`
    /// over the owned ordinary page names at or under `old`.
    pub fn namespace_map<'n>(
        old: &str,
        new: &str,
        owned_ordinary_names: impl IntoIterator<Item = &'n str>,
    ) -> HashMap<String, String> {
        let old_key = page_key(old).into_string();
        let mut pages = HashMap::new();
        for name in owned_ordinary_names {
            let suffix = namespace_suffix(name, &old_key);
            pages.insert(page_key(name).into_string(), format!("{new}{suffix}"));
        }
        pages.insert(old_key, new.to_owned());
        pages
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    pub fn file_name_format(&self) -> FileNameFormat {
        self.file_name_format
    }

    pub fn days(&self) -> Option<&'a JournalFormat> {
        self.days
    }

    /// Map `name` (exact or namespace prefix) without the day pin.
    pub fn map_name<'s>(&'s self, name: &str) -> Option<Cow<'s, str>> {
        map_page_name(name, &self.pages)
    }

    /// Map one site `name`, keeping any day spelling pinned (O2).
    pub fn map_site<'s>(&'s self, name: &str) -> Option<Cow<'s, str>> {
        self.pin(name, || self.map_name(name))
    }

    /// Byte length of the substituted prefix of `name`, or 0 when unmapped or
    /// pinned as a day (shared by title parts and retained inner sites).
    pub fn map_prefix(&self, name: &str) -> usize {
        self.pin(name, || map_destination(name, &self.pages))
            .map_or(0, |(_, prefix)| prefix)
    }

    /// Map a property key site (property-key fold boundary, day-pinned).
    pub fn map_property_key<'s>(&'s self, name: &str) -> Option<Cow<'s, str>> {
        self.pin(name, || {
            map_page_name(&fold_property_key(page_key(name).as_str()), &self.keys)
        })
    }

    fn pin<T>(&self, name: &str, rename: impl FnOnce() -> Option<T>) -> Option<T> {
        rename().filter(|_| {
            self.days
                .is_none_or(|days| days.parse_written(name).is_none())
        })
    }
}

fn map_page_name<'a>(name: &str, pages: &'a HashMap<String, String>) -> Option<Cow<'a, str>> {
    map_destination(name, pages).map(|(to, prefix)| {
        if prefix == name.len() {
            Cow::Borrowed(to)
        } else {
            Cow::Owned(format!("{to}{}", &name[prefix..]))
        }
    })
}

fn map_destination<'a>(name: &str, pages: &'a HashMap<String, String>) -> Option<(&'a str, usize)> {
    if let Some(to) = pages.get(page_key(name).as_str()) {
        return Some((to.as_str(), name.len()));
    }
    ancestors(name)
        .filter(|prefix| prefix.len() < name.len())
        .filter_map(|prefix| pages.get(page_key(prefix).as_str()).map(|to| (prefix, to)))
        .last()
        .map(|(prefix, to)| (to.as_str(), prefix.len()))
}

/// Namespace suffix of `name` past `parent_key`, preserving original suffix bytes.
pub fn namespace_suffix<'a>(name: &'a str, parent_key: &str) -> &'a str {
    let trimmed = name.trim();
    let body = trimmed.strip_prefix('/').unwrap_or(trimmed);
    let depth = parent_key.matches('/').count();
    body.match_indices('/')
        .nth(depth)
        .map_or("", |(at, _)| &body[at..])
}

/// Single owner for selecting a rename or offer's physical source file from
/// [`Inventory`] and validating it against `expected_path` (T1, K33).
pub fn select_source(
    inventory: &Inventory<'_>,
    old: &str,
    expected_path: Option<&str>,
) -> Result<Option<PageId>, crate::target::Refusal> {
    let ids = inventory.resolve(&persisted_page(old)).all_claimants();
    crate::target::validate_claimants(&ids, expected_path)?;
    Ok(ids.into_iter().next())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// D-20261220-QA6 IM4: a rename writes a property key only where Logseq's
    /// parser reads it back as one, as adding a property row already requires.
    #[test]
    fn a_property_key_rename_writes_only_keys_logseq_reads_back() {
        for (to, org, want) in [
            ("New Name", false, Some("new-name")),
            ("End", false, Some("end")),
            ("End", true, None),
            ("a(b", false, None),
            ("x,y", true, None),
            ("#x", false, None),
            ("a:b", false, None),
        ] {
            let site = SiteSpec::new(
                SiteKind::PropertyKey,
                "old",
                0..3,
                org,
                "explicit_property_key",
            );
            let got = propose(&site, to, FileNameFormat::TripleLowbar).map(|edit| edit.replacement);
            assert_eq!(got.ok().as_deref(), want, "{to:?} org={org}");
        }
    }

    #[test]
    fn substitution_maps_exact_namespace_and_pins_days() {
        let days = JournalFormat::default();
        let subst = Substitution::from_keyed(
            HashMap::from([(page_key("Old").into_string(), "New".to_owned())]),
            FileNameFormat::TripleLowbar,
            Some(&days),
        );
        assert_eq!(subst.map_site("Old").as_deref(), Some("New"));
        assert_eq!(subst.map_site("old/Child").as_deref(), Some("New/Child"));
        assert_eq!(subst.map_prefix("old/Child"), 3);

        // Day spelling stays pinned even when a page key folds to it.
        let day_subst = Substitution::from_keyed(
            HashMap::from([(page_key("2026 10 26").into_string(), "New".to_owned())]),
            FileNameFormat::TripleLowbar,
            Some(&days),
        );
        assert_eq!(day_subst.map_site("2026 10 26").as_deref(), Some("New"));
        assert_eq!(day_subst.map_property_key("2026-10-26"), None);
    }

    #[test]
    fn a_renamed_tag_is_bare_when_the_parser_reads_it_whole() {
        use tine_text::tags::tag_for;
        for name in [
            "c++",
            "C&C",
            "a@b",
            "\u{1f4da}Books",
            "a/b_c.d-e",
            "\u{10d}e\u{161}tina",
        ] {
            assert_eq!(tag_for(name), format!("#{name}"));
            assert_eq!(emit_tag(name, TagForm::Bare, false), Some(tag_for(name)));
        }
        for name in [
            "",
            "a b",
            "a\u{3000}b",
            "a[b",
            "a]",
            "+TITLE",
            "a,b",
            "c#",
            "why?",
            "v1.",
            "v1;",
            "a\u{1a}b",
        ] {
            assert_eq!(tag_for(name), format!("#[[{name}]]"));
        }
    }

    #[test]
    fn emit_tag_preserves_bracketed_and_promotes_when_needed() {
        assert_eq!(
            emit_tag("Simple", TagForm::Bare, false).as_deref(),
            Some("#Simple")
        );
        assert_eq!(
            emit_tag("Simple", TagForm::Bracketed, false).as_deref(),
            Some("#[[Simple]]")
        );
        assert_eq!(
            emit_tag("Two Words", TagForm::Bare, false).as_deref(),
            Some("#[[Two Words]]")
        );
        assert_eq!(TagForm::of_native("#[[Old]]"), TagForm::Bracketed);
        assert_eq!(TagForm::of_native("#Old"), TagForm::Bare);
        assert_eq!(TagForm::of_native("Old"), TagForm::OrgHeadline);
    }
}

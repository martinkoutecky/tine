//! Pure rename decision owner: name substitution (T12), single-site spelling
//! and tag emission (T12, Q35), K33 header member union & alias release,
//! source selection (T1/K33), and rename/merge effect preview (T13).

use std::borrow::Cow;
use std::collections::HashMap;

use tine_base::key_fold::page_key;
use tine_config::date::JournalFormat;
use tine_config::FileNameFormat;
use tine_text::property_keys::fold_property_key;

use crate::identity::{ancestors, persisted_page, PageId};
use crate::target::Inventory;

mod members;
mod plan;
mod spelling;

pub use members::{merge_members, release_alias_line, AliasLineEdit, TagUnion};
pub use plan::{
    plan_effects, released_alias_retarget, summarize_names, Effect, FileSiteSummary,
    PlanEffectsInput, PlannedIdentity, RenameGraphFacts, Retarget, LISTED_EFFECT_NAMES,
};
pub use spelling::{
    bracket_name, emit_tag, file_stem_spelling, headline_tag_ok, markdown_page_link,
    member_spelling, property_key_spelling, propose, propose_query_macro, reads_reference,
    reference_spelling, retained_inner, tag_for, FileLabel, ProposedEdit, QueryTokenEdit, SiteKind,
    SiteRefusal, SiteSpec, TagForm,
};

/// Single-owner rename substitution map: maps old page keys to new display
/// names, carries the property-key fold map for property-key sites, and pins
/// journal days under the captured [`JournalFormat`] (O1, O2).
#[derive(Clone)]
pub struct Substitution<'a> {
    pages: HashMap<String, String>,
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
            pages,
            keys,
            file_name_format,
            days,
        }
    }

    /// Construct a substitution for one page `old -> destination`.
    pub fn single(
        old: &str,
        destination: &str,
        file_name_format: FileNameFormat,
        days: Option<&'a JournalFormat>,
    ) -> Self {
        let pages = HashMap::from([(page_key(old).into_string(), destination.to_owned())]);
        Self::from_keyed(pages, file_name_format, days)
    }

    /// Construct an empty substitution (e.g. a merge that renames nothing).
    pub fn empty(file_name_format: FileNameFormat, days: Option<&'a JournalFormat>) -> Self {
        Self::from_keyed(HashMap::new(), file_name_format, days)
    }

    /// Construct the namespace substitution for `old -> new` over the owned
    /// ordinary page names at or under `old` (shared by rename planning and
    /// stuck-page text probes).
    pub fn for_namespace<'n>(
        old: &str,
        new: &str,
        owned_ordinary_names: impl IntoIterator<Item = &'n str>,
        file_name_format: FileNameFormat,
        days: Option<&'a JournalFormat>,
    ) -> Self {
        let old_key = page_key(old).into_string();
        let mut pages = HashMap::new();
        for name in owned_ordinary_names {
            let suffix = namespace_suffix(name, &old_key);
            pages.insert(page_key(name).into_string(), format!("{new}{suffix}"));
        }
        pages.insert(old_key, new.to_owned());
        Self::from_keyed(pages, file_name_format, days)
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

    pub fn pages(&self) -> &HashMap<String, String> {
        &self.pages
    }

    /// Map `name` (exact or namespace prefix) without the day pin.
    pub fn map_name<'s>(&'s self, name: &str) -> Option<Cow<'s, str>> {
        map_page_name(name, &self.pages)
    }

    /// Map one site `name`, keeping any day spelling pinned (O2).
    pub fn map_site<'s>(&'s self, name: &str) -> Option<Cow<'s, str>> {
        pinned_site(name, self.days, || self.map_name(name))
    }

    /// Byte length of the substituted prefix of `name`, or 0 when unmapped or
    /// pinned as a day (shared by title parts and retained inner sites).
    pub fn map_prefix(&self, name: &str) -> usize {
        pinned_site(name, self.days, || map_destination(name, &self.pages))
            .map_or(0, |(_, prefix)| prefix)
    }

    /// Map a property key site (property-key fold boundary, day-pinned).
    pub fn map_property_key<'s>(&'s self, name: &str) -> Option<Cow<'s, str>> {
        pinned_site(name, self.days, || {
            map_page_name(&fold_property_key(page_key(name).as_str()), &self.keys)
        })
    }
}

/// The day pin, the single answer for every site a rename writes (O2, O4):
/// a site spelled as a day keeps its spelling.
pub fn pinned_site<T>(
    name: &str,
    days: Option<&JournalFormat>,
    rename: impl FnOnce() -> Option<T>,
) -> Option<T> {
    rename().filter(|_| days.is_none_or(|days| days.parse_stem(name).is_none()))
}

/// Map a page name through `pages` (`page_key(old) -> new`), including
/// unclaimed namespace members. O(namespace depth).
pub fn map_page_name<'a, V: AsRef<str>>(
    name: &str,
    pages: &'a HashMap<String, V>,
) -> Option<Cow<'a, str>> {
    map_destination(name, pages).map(|(to, prefix)| {
        if prefix == name.len() {
            Cow::Borrowed(to)
        } else {
            Cow::Owned(format!("{to}{}", &name[prefix..]))
        }
    })
}

fn map_destination<'a, V: AsRef<str>>(
    name: &str,
    pages: &'a HashMap<String, V>,
) -> Option<(&'a str, usize)> {
    if let Some(to) = pages.get(page_key(name).as_str()) {
        return Some((to.as_ref(), name.len()));
    }
    ancestors(name)
        .filter(|prefix| prefix.len() < name.len())
        .filter_map(|prefix| pages.get(page_key(prefix).as_str()).map(|to| (prefix, to)))
        .last()
        .map(|(prefix, to)| (to.as_ref(), prefix.len()))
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

/// Why [`select_source`] refused a rename source selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceRefusal {
    /// Several physical files claim the source name.
    DuplicateFiles(Vec<String>),
    /// The caller's expected source path no longer owns the name.
    StaleSource(String),
}

/// How [`select_source`] treats an explicitly blank `expected_path` (`Some("")`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlankPathPolicy {
    /// Treat `Some("")` as an explicit reference-only / fileless source (`Ok(None)`).
    Fileless,
    /// Ignore blank `expected_path` as unchecked (`None`).
    Unchecked,
}

/// Single owner for selecting a rename or offer's physical source file from
/// [`Inventory`] and validating it against `expected_path` (T1, K33).
pub fn select_source(
    inventory: &Inventory<'_>,
    old: &str,
    expected_path: Option<&str>,
    blank_policy: BlankPathPolicy,
) -> Result<Option<PageId>, SourceRefusal> {
    if blank_policy == BlankPathPolicy::Fileless
        && expected_path.is_some_and(|path| path.trim().is_empty())
    {
        return Ok(None);
    }
    let ids = inventory.resolve(&persisted_page(old)).all_claimants();
    if ids.len() > 1 {
        let mut files: Vec<String> = ids.iter().map(|id| id.as_str().to_owned()).collect();
        files.sort_unstable();
        return Err(SourceRefusal::DuplicateFiles(files));
    }
    if let Some(expected) = expected_path.filter(|path| !path.trim().is_empty()) {
        if ids.first().is_none_or(|id| id.as_str() != expected) {
            return Err(SourceRefusal::StaleSource(expected.to_owned()));
        }
    }
    Ok(ids.into_iter().next())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substitution_maps_exact_namespace_and_pins_days() {
        let days = JournalFormat::default();
        let subst = Substitution::single("Old", "New", FileNameFormat::TripleLowbar, Some(&days));
        assert_eq!(subst.map_site("Old").as_deref(), Some("New"));
        assert_eq!(subst.map_site("old/Child").as_deref(), Some("New/Child"));
        assert_eq!(subst.map_prefix("old/Child"), 3);

        // Day spelling stays pinned even when a page key folds to it.
        let day_subst = Substitution::single(
            "2026 10 26",
            "New",
            FileNameFormat::TripleLowbar,
            Some(&days),
        );
        assert_eq!(day_subst.map_site("2026 10 26").as_deref(), Some("New"));
        assert_eq!(day_subst.map_property_key("2026-10-26"), None);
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

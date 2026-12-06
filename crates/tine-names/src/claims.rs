//! Which name a file claims, and which claims answer a lookup of a name.
use crate::{PageEntry, PageKind};
use std::borrow::Cow;
use tine_config::date::JournalFormat;

/// The claim a graph text file outside the journals directory makes, from
/// its effective name `name` (its `title::`, else its decoded file name):
/// an accepted date is that day (CM SPEC §2.1: one key per day, no ordinary
/// page named by a date; `pages/2026-11-02.md` is that day's journal and
/// stays where it is), named by the day's configured title; any other name is an ordinary
/// page of that name. A journals-directory file is named by its file name
/// instead (the store's `journal_stem_name`). The one rule every listing, path
/// read and build names such a file by. O(name).
pub fn page_file_claim(format: &JournalFormat, name: String) -> (String, PageKind, Option<i64>) {
    match format.parse(&name) {
        Some(day) => (
            format.title(day),
            PageKind::Journal,
            Some(day.ordinal_key()),
        ),
        None => (name, PageKind::Page, None),
    }
}

/// `entry`, a file outside the journals directory, claiming what its
/// effective name `name` claims ([`page_file_claim`]).
pub fn set_page_file_claim(format: &JournalFormat, entry: &mut PageEntry, name: String) {
    (entry.name, entry.kind, entry.date_key) = page_file_claim(format, name);
}

/// Which name claims answer a lookup of `name`: a date, in any accepted
/// spelling, is claimed by the files of its day, keyed by the day's title
/// (CM SPEC §2.1: no ordinary-date claim ahead of date interpretation); any
/// other name by the files of that name. The one rule behind
/// `WholeGraph::resolve` and the file-listing answer
/// `Store::page_named_from_files`.
pub(crate) struct ClaimLookup<'a> {
    /// The name the claimants are looked up by.
    pub name: Cow<'a, str>,
    /// The kind of those claimants: a journal for a date.
    pub kind: PageKind,
    /// The day `name` parses to (`JournalDate::ordinal_key`).
    pub day: Option<i64>,
}

impl ClaimLookup<'_> {
    /// Whether `entry`, a claimant of [`Self::name`], holds the name looked
    /// up. A date spelling is held by its day's files, even when multiple
    /// days have the same title. Other names match the requested page kind.
    /// O(1) per claimant.
    pub fn holds(&self, entry: &PageEntry) -> bool {
        match self.day {
            Some(day) => entry.date_key == Some(day),
            None => self.kind == PageKind::Journal || entry.date_key.is_none(),
        }
    }
}

/// `kind` is the caller's kind for a name that is no date: a journals-
/// directory file whose name is no date is looked up as a journal.
pub(crate) fn claim_lookup<'a>(
    format: &JournalFormat,
    name: &'a str,
    kind: PageKind,
) -> ClaimLookup<'a> {
    match format.parse(name) {
        Some(day) => ClaimLookup {
            name: format.title(day).into(),
            kind: PageKind::Journal,
            day: Some(day.ordinal_key()),
        },
        None => ClaimLookup {
            name: name.into(),
            kind,
            day: None,
        },
    }
}

/// Whether one discovered row can satisfy a page deep link.
pub fn matches_page_claim(format: &JournalFormat, name: &str, entry: &PageEntry) -> bool {
    let lookup = claim_lookup(format, name, PageKind::Page);
    crate::page_key(&entry.name) == crate::page_key(&lookup.name) && lookup.holds(entry)
}

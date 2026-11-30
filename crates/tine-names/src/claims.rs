//! Which name a file claims, and which claims answer a lookup of a name.
use std::borrow::Cow;
use tine_config::date::JournalFormat;
use tine_core::model::{PageEntry, PageKind};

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
pub struct ClaimLookup<'a> {
    /// The name the claimants are looked up by.
    pub name: Cow<'a, str>,
    /// The kind of those claimants: a journal for a date.
    pub kind: PageKind,
    /// The day `name` parses to (`JournalDate::ordinal_key`).
    pub day: Option<i64>,
}

impl ClaimLookup<'_> {
    /// Whether `entry`, a claimant of [`Self::name`], holds the name looked
    /// up. A spelling that parses to a day is held only by that day's files
    /// (model r6 O3: "a journal holds every accepted spelling of its day"):
    /// a title format without a year (`MM-dd`) gives two days one title, and
    /// they remain distinct days (cm-cut6k SPEC §2.1), so the title's other
    /// files do not hold it. A name that is no day (the shared label `10-26`
    /// itself) asked as a page is the ordinary page of that name: "typing the
    /// ambiguous, non-identifying label cannot select" a day (SPEC §2.1), so
    /// no day's file holds it. Asked as a journal (the app's title handle) it
    /// keeps every claimant of the name. O(1) per claimant.
    pub fn holds(&self, entry: &PageEntry) -> bool {
        match self.day {
            Some(day) => entry.date_key == Some(day),
            None => self.kind == PageKind::Journal || entry.date_key.is_none(),
        }
    }
}

/// `kind` is the caller's kind for a name that is no date: a journals-
/// directory file whose name is no date is looked up as a journal.
pub fn claim_lookup<'a>(format: &JournalFormat, name: &'a str, kind: PageKind) -> ClaimLookup<'a> {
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

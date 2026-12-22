//! Which name a file claims, which claims answer a lookup of a name, and the
//! immutable claim tables ([`Claims`], [`PhysicalClaims`], [`DayIndex`],
//! [`ClaimsOverlay`]).
use crate::identity::{Address, Origin, PageEntry, PageKind};
pub use crate::name_claims::{Claims, ClaimsOverlay, DayIndex, PhysicalClaims};
use std::borrow::Cow;
use tine_base::key_fold::page_key;
use tine_config::date::{JournalDate, JournalFormat};

/// The claim a graph text file outside the journals directory makes, from
/// its effective name `name` (its `title::`, else its decoded file name):
/// an accepted date is that day (CM SPEC §2.1: one key per day, no ordinary
/// page named by a date; `pages/2026-11-02.md` is that day's journal and
/// stays where it is), named by the day's configured title; any other name is an ordinary
/// page of that name. A journals-directory file is named by its file name
/// instead (the store's `journal_stem_name`). The one rule every listing, path
/// read and build names such a file by. O(name).
pub fn page_file_claim(format: &JournalFormat, name: String) -> (String, PageKind, Option<i64>) {
    match format.parse_written(&name) {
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
/// `Inventory::resolve` over a publication and `Listing::probe` over a listing.
pub(crate) struct ClaimLookup<'a> {
    /// The name the claimants are looked up by.
    pub name: Cow<'a, str>,
    /// The kind asked: a journal for a date; `None` for written text, whose
    /// non-date name is one page identity whichever directory holds it.
    pub kind: Option<PageKind>,
    /// The day `name` parses to (`JournalDate::ordinal_key`).
    pub day: Option<i64>,
}

impl ClaimLookup<'_> {
    /// Whether `entry`, a claimant of [`Self::name`], holds the name looked
    /// up. A date spelling is held by its day's files, even when multiple
    /// days have the same title. Other names: a journal request admits the
    /// journals directory's undated files too; otherwise only undated
    /// files. O(1) per claimant.
    pub fn holds(&self, entry: &PageEntry) -> bool {
        match self.day {
            Some(day) => entry.date_key == Some(day),
            None => self.kind == Some(PageKind::Journal) || entry.date_key.is_none(),
        }
    }
}

pub(crate) fn text_lookup<'a>(
    format: &JournalFormat,
    text: &'a str,
    kind: Option<PageKind>,
) -> ClaimLookup<'a> {
    day_lookup(format, format.parse_written(text)).unwrap_or(ClaimLookup {
        name: kind
            .map_or_else(|| crate::PageKey::trim(text), |_| text)
            .into(),
        kind,
        day: None,
    })
}

pub(crate) fn day_lookup(
    format: &JournalFormat,
    day: Option<JournalDate>,
) -> Option<ClaimLookup<'static>> {
    day.map(|day| ClaimLookup {
        name: format.title(day).into(),
        kind: Some(PageKind::Journal),
        day: Some(day.ordinal_key()),
    })
}

/// Decode an [`Address`] into its internal [`ClaimLookup`], asked spelling, and
/// `asks_journal` flag (N1 Operation Table). `None` for direct Day/File.
pub(crate) fn named_lookup<'a>(
    format: &JournalFormat,
    address: &Address<'a>,
) -> Option<(ClaimLookup<'a>, &'a str, bool)> {
    let (name, kind, force_journal) = match address.0 {
        Origin::Written(t) | Origin::CliHandle(t) => (t, None, false),
        Origin::PersistedPage(n) | Origin::GeneratedGuide(n) | Origin::GeneratedPdf(n) => {
            (n, Some(PageKind::Page), false)
        }
        Origin::PersistedJournal(n) => (n, Some(PageKind::Journal), true),
        Origin::ListedSubject(entry) => {
            let lookup = entry
                .date_key
                .and_then(|ord| day_lookup(format, Some(JournalDate::from_ordinal(ord))))
                .unwrap_or(ClaimLookup {
                    name: entry.name.as_str().into(),
                    kind: Some(entry.kind),
                    day: None,
                });
            return Some((lookup, entry.name.as_str(), entry.kind == PageKind::Journal));
        }
        Origin::Day(_) | Origin::File(_) => return None,
    };
    let lookup = text_lookup(format, name, kind);
    let journal = force_journal || lookup.day.is_some();
    Some((lookup, name, journal))
}

/// Whether one discovered row can satisfy a graph-qualified page address
/// (a written name, read as the owner reads it).
pub fn matches_page_claim(format: &JournalFormat, name: &str, entry: &PageEntry) -> bool {
    let lookup = text_lookup(format, name, None);
    page_key(&entry.name) == page_key(&lookup.name) && lookup.holds(entry)
}

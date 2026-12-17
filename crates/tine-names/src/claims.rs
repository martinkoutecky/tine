//! Which name a file claims, which claims answer a lookup of a name, and the
//! immutable claim tables ([`Claims`], [`PhysicalClaims`], [`DayIndex`],
//! [`Claim`], [`ClaimsOverlay`]).
use crate::identity::{Address, Origin, PageEntry, PageKind};
pub use crate::name_claims::{Claim, Claims, ClaimsOverlay, DayIndex, PhysicalClaims};
use std::borrow::Cow;
use tine_base::key_fold::{key_boundary, page_key};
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
    match format.parse_stem(&name) {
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

/// Typed stem-first lookup: `kind` is the operation/route kind for a name that
/// is not a date.
pub(crate) fn claim_lookup<'a>(
    format: &JournalFormat,
    name: &'a str,
    kind: PageKind,
) -> ClaimLookup<'a> {
    day_lookup(format, format.parse_stem(name)).unwrap_or(ClaimLookup {
        name: name.into(),
        kind: Some(kind),
        day: None,
    })
}

/// The lookup of written text: the text reduced to its key's boundary,
/// read by the written reader (the title format first) as a day, else the
/// page the trimmed text names, with no kind.
pub(crate) fn written_lookup<'a>(format: &JournalFormat, text: &'a str) -> ClaimLookup<'a> {
    let day = format.parse_written(key_boundary(text));
    day_lookup(format, day).unwrap_or(ClaimLookup {
        name: text.trim().into(),
        kind: None,
        day: None,
    })
}

fn day_lookup(format: &JournalFormat, day: Option<JournalDate>) -> Option<ClaimLookup<'static>> {
    day.map(|day| ClaimLookup {
        name: format.title(day).into(),
        kind: Some(PageKind::Journal),
        day: Some(day.ordinal_key()),
    })
}

/// Decode an [`Address`] into its internal [`ClaimLookup`], asked spelling, and
/// `asks_journal` flag (N1 Operation Table). `None` for direct Day/File/JournalArg.
pub(crate) fn named_lookup<'a>(
    format: &JournalFormat,
    address: &Address<'a>,
) -> Option<(ClaimLookup<'a>, &'a str, bool)> {
    match address.0 {
        Origin::Written(text) | Origin::CliHandle(text) => {
            let lookup = written_lookup(format, text);
            let journal = lookup.day.is_some();
            Some((lookup, text, journal))
        }
        Origin::PersistedPage(name) | Origin::GeneratedGuide(name) | Origin::GeneratedPdf(name) => {
            let lookup = claim_lookup(format, name, PageKind::Page);
            let asks_journal = lookup.kind == Some(PageKind::Journal);
            Some((lookup, name, asks_journal))
        }
        Origin::PersistedJournal(name) | Origin::StoredShareLabel(name) => {
            Some((claim_lookup(format, name, PageKind::Journal), name, true))
        }
        Origin::ListedSubject(entry) => {
            if let Some(ord) = entry.date_key {
                let d = JournalDate::from_ordinal(ord);
                Some((
                    ClaimLookup {
                        name: format.title(d).into(),
                        kind: Some(PageKind::Journal),
                        day: Some(ord),
                    },
                    entry.name.as_str(),
                    entry.kind == PageKind::Journal,
                ))
            } else {
                Some((
                    claim_lookup(format, &entry.name, entry.kind),
                    entry.name.as_str(),
                    entry.kind == PageKind::Journal,
                ))
            }
        }
        Origin::Day(_) | Origin::File(_) | Origin::JournalArg { .. } => None,
    }
}

pub(crate) fn lookup_for_address<'a>(
    format: &JournalFormat,
    address: &Address<'a>,
) -> Option<ClaimLookup<'a>> {
    named_lookup(format, address).map(|(lookup, _, _)| lookup)
}

/// Whether one discovered row can satisfy a graph-qualified page address
/// (a written name, read as the owner reads it).
pub fn matches_page_claim(format: &JournalFormat, name: &str, entry: &PageEntry) -> bool {
    let lookup = written_lookup(format, name);
    page_key(&entry.name) == page_key(&lookup.name) && lookup.holds(entry)
}

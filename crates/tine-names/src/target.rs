use crate::{
    claims::{claim_lookup, written_lookup, ClaimLookup},
    opening_file, resolve_lookup, NameClaims, PageEntry, PageId, PageKind, Resolved,
};
use std::sync::Arc;
use tine_config::date::{JournalDate, JournalFormat};
use tine_config::Config;

/// The address supplied by the caller.
#[derive(Clone, Copy)]
pub enum Request<'a> {
    /// Text a person wrote (a link, a tag, a copied address): reduced to its
    /// key's boundary, a date the written reader accepts is that day, any
    /// other text the page it names, whatever kind a caller holds.
    Written(&'a str),
    /// Develop's typed request, built only by [`Request::legacy`].
    #[non_exhaustive]
    LegacyTyped {
        name: &'a str,
        kind: PageKind,
    },
    Day(i64),
    File(&'a PageId),
}

impl<'a> Request<'a> {
    /// Develop's typed request, for the callers that do not ask with written
    /// text yet. Develop's rule, spelled out: the stem reader (the file-name
    /// format first); a date is its day whatever `kind` says; any other name
    /// reads the requested kind's bucket, widened to both kinds when that
    /// bucket holds it; no alias step for a non-date journal request; a
    /// non-date journal request proposes `journals/<name>`.
    pub fn legacy(name: &'a str, kind: PageKind) -> Self {
        Self::LegacyTyped { name, kind }
    }

    /// A named request's lookup, the name it was asked by, and whether it
    /// asks a journal (a legacy journal request, or written text read as a
    /// day). `None` for a day or a file.
    pub(crate) fn named(self, format: &JournalFormat) -> Option<(ClaimLookup<'a>, &'a str, bool)> {
        match self {
            Self::Written(text) => {
                let lookup = written_lookup(format, text);
                let journal = lookup.day.is_some();
                Some((lookup, text, journal))
            }
            Self::LegacyTyped { name, kind } => Some((
                claim_lookup(format, name, kind),
                name,
                kind == PageKind::Journal,
            )),
            Self::Day(_) | Self::File(_) => None,
        }
    }
}

/// Direct reads of the publication's physical entries.
pub trait IndexedEntries {
    fn by_day(&self, day: i64) -> Option<&PageEntry>;
    fn by_file(&self, id: &PageId) -> Option<&PageEntry>;
}

/// A borrowed resolver over a publication or cold file listing.
pub enum Inventory<'a> {
    Captured(&'a NameClaims, Option<&'a dyn IndexedEntries>),
    Listing(
        &'a JournalFormat,
        &'a dyn Fn() -> Arc<Config>,
        &'a dyn Fn(&str, PageKind) -> Vec<PageEntry>,
    ),
}

impl<'a> Inventory<'a> {
    /// Named requests read their candidate buckets. Days and files read the
    /// direct index once, when supplied. A day proposal is formatted when
    /// requested.
    #[inline]
    pub fn resolve(&self, request: Request<'_>) -> Target<'a> {
        #[cfg(feature = "test-faults")]
        if let Request::Written(_) = request {
            tine_base::cost_counters::written_name_request();
        }
        Target(match self {
            Self::Captured(read, rows) => match request.named(&read.format) {
                Some((lookup, name, journal)) => {
                    let day = lookup.day;
                    Answer::Named(resolve_lookup(read, lookup, name), day, journal)
                }
                None => match (rows, request) {
                    (Some(rows), Request::Day(day)) => {
                        #[cfg(feature = "test-faults")]
                        tine_base::cost_counters::name_index_read();
                        match rows.by_day(day).filter(|row| row.rel_path.is_some()) {
                            Some(entry) => Answer::Entry(entry),
                            None => Answer::VacantDay(read, day),
                        }
                    }
                    (Some(rows), Request::File(id)) => {
                        #[cfg(feature = "test-faults")]
                        tine_base::cost_counters::name_index_read();
                        rows.by_file(id).map_or(Answer::Missing, Answer::Entry)
                    }
                    _ => Answer::Missing,
                },
            },
            Self::Listing(format, config, discover) => match request.named(format) {
                Some((lookup, _, journal)) => {
                    let file = opening_file(config().journals_dir(), &lookup, discover);
                    Answer::Listed(file, journal)
                }
                None => Answer::Missing,
            },
        })
    }
}

/// An answer selected by the inventory.
pub struct Target<'a>(Answer<'a>);

enum Answer<'a> {
    /// The answer, the day the name reads as, and whether it asks a journal.
    Named(Resolved, Option<i64>, bool),
    Listed(Option<PageId>, bool),
    Entry(&'a PageEntry),
    VacantDay(&'a NameClaims, i64),
    Missing,
}

impl<'a> Target<'a> {
    pub fn into_named(self) -> Option<(Resolved, Option<i64>)> {
        match self.0 {
            Answer::Named(answer, day, _) => Some((answer, day)),
            _ => None,
        }
    }

    /// The file this answer opens: the least claimant, else the alias owner
    /// that opens the name. `None` when nothing exists. O(1).
    pub fn file(&self) -> Option<&PageId> {
        match &self.0 {
            Answer::Named(answer, _, _) => answer.page_owner(),
            Answer::Listed(file, _) => file.as_ref(),
            Answer::Entry(entry) => entry.rel_path.as_ref(),
            Answer::VacantDay(..) | Answer::Missing => None,
        }
    }

    /// Whether the request asked a journal: a legacy journal request, or
    /// written text read as a day.
    pub fn asks_journal(&self) -> bool {
        matches!(self.0, Answer::Named(_, _, true) | Answer::Listed(_, true))
    }

    /// The day a read may look for on disk: an absent answer to a request
    /// that asks a journal and reads as a day.
    pub fn unindexed_day(&self) -> Option<JournalDate> {
        match &self.0 {
            Answer::Named(Resolved::Absent { .. }, Some(day), true) => {
                Some(JournalDate::from_ordinal(*day))
            }
            _ => None,
        }
    }

    pub fn day_proposal(self) -> Option<PageId> {
        match self.0 {
            Answer::VacantDay(read, day) => Some(crate::proposed_day_file(
                &read.config,
                &read.format,
                JournalDate::from_ordinal(day),
            )),
            _ => None,
        }
    }

    #[inline]
    pub fn entry(&self) -> Option<&'a PageEntry> {
        match self.0 {
            Answer::Entry(entry) => Some(entry),
            _ => None,
        }
    }
}

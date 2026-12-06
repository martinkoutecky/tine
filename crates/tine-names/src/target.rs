use crate::{
    claims::claim_lookup, opening_file, resolve_lookup, NameClaims, PageEntry, PageId, PageKind,
    Resolved,
};
use std::sync::Arc;
use tine_config::date::{JournalDate, JournalFormat};
use tine_config::Config;

/// The address supplied by the caller.
pub enum Request<'a> {
    Typed { name: &'a str, kind: PageKind },
    Day(i64),
    File(&'a PageId),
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
    /// Typed names read their candidate buckets. Days and files read the direct
    /// index once, when supplied. A day proposal is formatted when requested.
    #[inline]
    pub fn resolve(&self, request: Request<'_>) -> Target<'a> {
        Target(match (self, request) {
            (Self::Captured(read, _), Request::Typed { name, kind }) => {
                let lookup = claim_lookup(&read.format, name, kind);
                let day = lookup.day;
                let answer = resolve_lookup(read, lookup, name, kind == PageKind::Journal);
                Answer::Named(answer, day)
            }
            (Self::Listing(format, config, discover), Request::Typed { name, kind }) => {
                let lookup = claim_lookup(format, name, kind);
                Answer::Listed(opening_file(&config().journals_dir, &lookup, discover))
            }
            (Self::Captured(read, Some(rows)), Request::Day(day)) => {
                match rows.by_day(day).filter(|row| row.rel_path.is_some()) {
                    Some(entry) => Answer::Entry(entry),
                    None => Answer::VacantDay(read, day),
                }
            }
            (Self::Captured(_, Some(rows)), Request::File(id)) => {
                rows.by_file(id).map_or(Answer::Missing, Answer::Entry)
            }
            _ => Answer::Missing,
        })
    }
}

/// An answer selected by the inventory.
pub struct Target<'a>(Answer<'a>);

enum Answer<'a> {
    Named(Resolved, Option<i64>),
    Listed(Option<PageId>),
    Entry(&'a PageEntry),
    VacantDay(&'a NameClaims, i64),
    Missing,
}

impl<'a> Target<'a> {
    pub fn into_named(self) -> Option<(Resolved, Option<i64>)> {
        match self.0 {
            Answer::Named(answer, day) => Some((answer, day)),
            _ => None,
        }
    }

    pub fn into_listed_file(self) -> Option<PageId> {
        match self.0 {
            Answer::Listed(id) => id,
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

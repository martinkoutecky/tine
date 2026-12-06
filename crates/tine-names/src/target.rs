use crate::{page_key, PageId, PageKind, Resolved};
use tine_config::date::JournalDate;

/// A written name, a physical day, a page link or a known file.
pub enum Request<'a> {
    Name(&'a str),
    /// A held journal title uses the typed journal lookup for non-date labels.
    LegacyJournal(&'a str),
    Day(JournalDate),
    Link(&'a str),
    File(&'a PageId),
}

impl<'a> Request<'a> {
    /// Carry the kind of a held entry through a named request.
    pub fn held(name: &'a str, kind: PageKind) -> Self {
        match kind {
            PageKind::Page => Self::Name(name),
            PageKind::Journal => Self::LegacyJournal(name),
        }
    }
}
use serde::Serialize;

/// The folded identity of an ordinary written page name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct PageKey(String);

/// The identity selected by a written name, a day or an exact file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Identity(Key);

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Key {
    Page(PageKey),
    Day(i64),
}

impl Identity {
    pub(crate) fn of(name: &str, day: Option<i64>) -> Self {
        Self(match day {
            Some(day) => Key::Day(day),
            None => Key::Page(PageKey(page_key(name))),
        })
    }

    /// The ordinal when this identity is a journal day.
    pub fn day(&self) -> Option<i64> {
        match self.0 {
            Key::Day(day) => Some(day),
            Key::Page(_) => None,
        }
    }
}

/// One answer from the inventory. An alias can open a file without claiming
/// the written identity. Only an unclaimed identity has a proposed file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    identity: Identity,
    answer: Resolved,
}

impl Target {
    pub(crate) fn new(identity: Identity, answer: Resolved) -> Self {
        Self { identity, answer }
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    pub fn opens(&self) -> Option<&PageId> {
        self.answer.page_owner()
    }

    pub fn claimant(&self) -> Option<&PageId> {
        match &self.answer {
            Resolved::Existing { id, .. } => Some(id),
            _ => None,
        }
    }

    pub fn proposal(&self) -> Option<&PageId> {
        match &self.answer {
            Resolved::Absent { id } => Some(id),
            _ => None,
        }
    }

    pub fn into_answer(self) -> Resolved {
        self.answer
    }
}

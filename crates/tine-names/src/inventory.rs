//! Scope and rows of a name listing.
use crate::PageId;

/// Graph inventory entries in the requested scope's order: page keys, or
/// descending days for a bounded journal window.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Inventory(pub Vec<crate::Row>);

/// Which names a view lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryScope<'a> {
    /// Active parsed file owners whose identity starts with this prefix.
    ActiveFilesUnder(&'a str),
    /// The file-claimed name of this page in this view, if present.
    File(&'a PageId),
    /// This journal file's row in the view's day index.
    JournalFile(&'a PageId),
    /// Every name: file-claimed names, aliases and reference-only names.
    All,
    /// Physical files in conflicting claim buckets, opening file first.
    ConflictingFiles(Option<&'a [String]>),
    /// Referenced journal dates, including dates without a file, once per day.
    ReferencedJournals,
    /// Only the file-claimed names whose page key is this key, or lies under `key/`.
    FilesAtOrUnder(&'a str),
    /// The other typed members of this name's alias group.
    AliasGroup(&'a str),
    /// The names strictly under `key/` that no file claims.
    FilelessUnder(&'a str),
    /// The alias names this page file declares, as `All` lists each.
    AliasesOf(&'a PageId),
    /// Every journal day a file claims in this view, once per day.
    #[cfg(any(test, feature = "test-faults"))]
    JournalFiles,
    /// At most `limit` file-claimed days strictly before `before` (ordinal cursor), newest first.
    JournalFilesBefore {
        /// Exclusive upper ordinal day cursor (kept separate from validated [`crate::Day`]).
        before: i64,
        /// Maximum returned file-claimed days.
        limit: usize,
    },
}

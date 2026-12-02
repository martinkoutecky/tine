//! Which file a page name or a journal day opens: the answer ([`Resolved`]),
//! the one owner rule ([`NameOwners::opens`]), the claim lookup
//! ([`claims`]), the selection of a name's claimants ([`claimants`]) and the
//! file an absent name is created as ([`proposed_file`]). The index that
//! holds the claimant and declarer lists stays with its owner, which passes
//! them in; only the constructors here build an answer from them.
pub mod claims;

use tine_config::date::{JournalDate, JournalFormat};
use tine_config::Config;
mod identity;
pub use identity::{
    compare_page_claimants, decode_page_name, encode_page_name, FileId, PageEntry, PageId, PageKind,
};
mod key_fold;
pub use key_fold::{fold_file_name, page_key};

/// Result of resolving a page name or journal day in one snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    /// One or more files claim the name. The canonical file comes first;
    /// removing it can reveal another claimant with different content. In the
    /// next published view that claimant becomes the canonical participant in
    /// references, backlinks, and search. A
    /// subscriber should re-resolve this name after a claimant is removed.
    /// For an `Origin::Own` removal, remember the name from the earlier view:
    /// `Change::pages` has no parsed name for that event.
    #[non_exhaustive]
    Existing {
        /// Canonical claimant.
        id: PageId,
        /// Other claimants.
        others: Vec<PageId>,
    },
    /// Name belongs to pages that declare it as an alias. Navigation can choose
    /// an owner; saving requires an actual owner's `PageId`, not the alias.
    #[non_exhaustive]
    Alias {
        /// Alias owners, each page once, in plain text order of graph-relative
        /// paths. The first is the page the name opens; every reader
        /// takes it rather than choosing again.
        owners: Vec<PageId>,
    },
    /// No claimant; this is the id a new page would use.
    #[non_exhaustive]
    Absent {
        /// Proposed file identity.
        id: PageId,
    },
}

impl Resolved {
    /// The opening owner of an already resolved name. O(1), no reads.
    pub fn page_owner(&self) -> Option<&PageId> {
        match self {
            Self::Existing { id, .. } => Some(id),
            Self::Alias { owners } => owners.first(),
            Self::Absent { .. } => None,
        }
    }

    /// The files `entries` claiming a name: the owner rule's claimant as
    /// `id` (none when there is no entry or the least one has no path), and
    /// the other entries' paths, in the given order, with every occurrence
    /// of `id` removed, as `others`. O(entries).
    pub fn claimed(journals_dir: &str, entries: &[PageEntry]) -> Option<Self> {
        let id = owner(journals_dir, entries, &[])?.clone();
        let others = entries.iter().filter_map(|entry| entry.rel_path.clone());
        let others = others.filter(|other| *other != id).collect();
        Some(Self::Existing { id, others })
    }

    /// The pages `owners` declaring a name as an alias, in path order, so
    /// the first is the one the name opens; none when there is none.
    /// O(owners log owners).
    pub fn declared(mut owners: Vec<PageId>) -> Option<Self> {
        owners.sort();
        (!owners.is_empty()).then_some(Self::Alias { owners })
    }

    /// No file claims or declares `name`: the file it is created as
    /// ([`proposed_file`]).
    pub fn absent(config: &Config, format: &JournalFormat, name: &str, is_journal: bool) -> Self {
        let id = proposed_file(config, format, name, is_journal);
        Self::Absent { id }
    }

    /// An ordinary page `name` with no file: the file it is created as.
    pub fn absent_page(config: &Config, name: &str) -> Self {
        let id = proposed_page_file(config, name);
        Self::Absent { id }
    }

    /// A day with no file ([`proposed_day_file`]).
    pub fn absent_day(config: &Config, format: &JournalFormat, day: JournalDate) -> Self {
        let id = proposed_day_file(config, format, day);
        Self::Absent { id }
    }
}

/// What decides the page a name opens in one view (CM SPEC §2.2, §4.3).
#[derive(Clone, Debug)]
pub struct NameOwners {
    /// The files claiming the name (a date: its day's files in any
    /// directory), as the resolver selects them.
    pub claimants: Vec<PageEntry>,
    /// The pages declaring the name as an alias (a date: any spelling of
    /// its day), each once.
    pub declarers: Vec<PageId>,
    /// The page keys a reference to the same name may spell: the name's
    /// own, and for a date every rendering of its day
    /// (`query::journal_spelling_keys`); the first is the same for every
    /// spelling of one name.
    pub spellings: Vec<String>,
    /// The configured journals directory, which ranks first among claimants.
    pub journals_dir: String,
}

impl NameOwners {
    /// The page the name opens: the first claimant in claimant order (the
    /// journals directory first, then the graph-relative path,
    /// `compare_page_claimants`), else the declarer with the least relative
    /// path, else none. The one owner rule: the
    /// resolver answers with it. Pure, O(claimants + declarers).
    pub fn opens(&self) -> Option<&PageId> {
        owner(&self.journals_dir, &self.claimants, &self.declarers)
    }
}

fn owner<'a>(dir: &str, claimants: &'a [PageEntry], declarers: &'a [PageId]) -> Option<&'a PageId> {
    match claimants
        .iter()
        .min_by(|a, b| compare_page_claimants(dir, a, b))
    {
        Some(entry) => entry.rel_path.as_ref(),
        None => declarers.iter().min_by(|a, b| a.as_str().cmp(b.as_str())),
    }
}

/// The real files claiming `name` asked as `kind`, in claimant order, from
/// the index's lookups: `of_kind(name, kind)` gives the claimants of one
/// name and kind, `of_both(name)` those of both kinds.
pub fn claimants(
    format: &JournalFormat,
    name: &str,
    kind: PageKind,
    of_kind: impl FnOnce(&str, PageKind) -> Vec<PageEntry>,
    of_both: impl FnOnce(&str) -> Vec<PageEntry>,
) -> Vec<PageEntry> {
    // A date in any accepted spelling is that day, held by its files in
    // any directory (CM SPEC §2.1).
    let lookup = claims::claim_lookup(format, name, kind);
    let mut entries = of_kind(&lookup.name, lookup.kind);
    entries.retain(|entry| lookup.holds(entry));
    if !entries.is_empty() && lookup.day.is_none() {
        // A name that is no day is one identity across both kinds.
        entries = of_both(&lookup.name);
        entries.retain(|entry| lookup.holds(entry));
    }
    entries
}

/// The file a new page `name` is created as (the resolver's absent
/// answer), whatever claims or declares the name now: for a name a
/// helper frees first (a released alias). O(name bytes), no I/O.
pub fn proposed_file(config: &Config, format: &JournalFormat, name: &str, journal: bool) -> PageId {
    let kind = if journal {
        PageKind::Journal
    } else {
        PageKind::Page
    };
    // A day with no file gets a new one in the journals directory.
    let lookup = claims::claim_lookup(format, name, kind);
    if lookup.kind == PageKind::Journal {
        return lookup.day.map_or_else(
            || proposed_journal_id(config, name.to_owned()),
            |day| proposed_day_file(config, format, JournalDate::from_ordinal(day)),
        );
    }
    proposed_page_file(config, name)
}

/// The proposed file for an exact day, before considering any claimant.
/// O(path bytes), with no index or disk read.
pub fn proposed_day_file(config: &Config, format: &JournalFormat, day: JournalDate) -> PageId {
    proposed_journal_id(config, format.file_stem(day))
}

/// The file a page named `name` would be created as: the configured pages
/// directory, the encoded name and the preferred format (the resolver's
/// absent answer for an ordinary page).
fn proposed_page_file(config: &Config, name: &str) -> PageId {
    let dir = &config.pages_dir;
    let stem = encode_page_name(name, config.file_name_format);
    PageId::from(format!("{dir}/{stem}.{}", config.preferred_format.ext()))
}

fn proposed_journal_id(config: &Config, stem: String) -> PageId {
    let (dir, ext) = (&config.journals_dir, config.preferred_format.ext());
    PageId::from(format!("{dir}/{stem}.{ext}"))
}

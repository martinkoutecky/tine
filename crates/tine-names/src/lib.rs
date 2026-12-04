//! Which file a page name or a journal day opens: the answer ([`Resolved`]),
//! the one owner rule ([`NameOwners::opens`]), the claim lookup
//! ([`claims`]), the selection of a name's claimants ([`claimants`]) and the
//! file an absent name is created as ([`proposed_file`]). [`NameClaims`]
//! holds the resolver's physical and semantic inputs in a captured view.
mod alias_claims;
pub mod claims;
pub use alias_claims::AliasClaims;
mod real_page_names;
pub use real_page_names::{RealPageNames, RealPageOwners};
mod name_claims;
pub use name_claims::{ClaimantMap, ClaimantPaths, NameClaims};
mod name_publication;
pub use name_publication::{Install, NameDelta, NameEdits, NameIndex, NameSnapshot, ResolvedWire};

use claims::{claim_lookup, ClaimLookup};
use tine_base::format::Format;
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

/// Read access to a name's stored claimants and alias declarations.
trait NameRead {
    /// The bucket for a classified name, including any rows sharing its label.
    /// Exact-day rows come in the claimant order of the reader's discovery.
    fn name_bucket(&self, lookup: &ClaimLookup<'_>) -> Vec<PageEntry>;
    /// The two kinds' buckets for a non-day name, in the reader's claimant order.
    fn both_name_buckets(&self, name: &str) -> Vec<PageEntry>;
}

impl NameRead for NameClaims {
    fn name_bucket(&self, lookup: &ClaimLookup<'_>) -> Vec<PageEntry> {
        self.bucket(&lookup.name, lookup.kind).to_vec()
    }

    fn both_name_buckets(&self, name: &str) -> Vec<PageEntry> {
        self.both_buckets(name)
    }
}

/// Real files holding this lookup. The index supplies buckets, and each
/// candidate is checked once per bucket read. No graph-wide selection.
pub fn claimants(read: &NameClaims, lookup: &ClaimLookup<'_>) -> Vec<PageEntry> {
    select_claimants(
        lookup,
        || read.name_bucket(lookup),
        || read.both_name_buckets(&lookup.name),
    )
}

fn select_claimants(
    lookup: &ClaimLookup<'_>,
    typed: impl FnOnce() -> Vec<PageEntry>,
    both: impl FnOnce() -> Vec<PageEntry>,
) -> Vec<PageEntry> {
    let mut entries = typed();
    entries.retain(|entry| lookup.holds(entry));
    if !entries.is_empty() && lookup.day.is_none() {
        // A name that is no day is one identity across both kinds.
        entries = both();
        entries.retain(|entry| lookup.holds(entry));
    }
    entries
}

/// The real file that opens a classified name in a listing. Cost linear in
/// its candidate buckets, plus the listing's own discovery cost. `dir` ranks
/// combined non-day buckets. An exact day uses its discovery order.
pub fn opening_file(
    dir: &str,
    lookup: &ClaimLookup<'_>,
    discover: impl Fn(&str, PageKind) -> Vec<PageEntry>,
) -> Option<PageId> {
    let both = || {
        let mut entries = discover(&lookup.name, PageKind::Page);
        entries.extend(discover(&lookup.name, PageKind::Journal));
        entries
    };
    let entries = if lookup.day.is_some() {
        select_claimants(lookup, both, Vec::new)
    } else {
        select_claimants(lookup, || discover(&lookup.name, lookup.kind), both)
    };
    match lookup.day {
        Some(_) => entries.into_iter().next()?.rel_path,
        None => owner(dir, &entries, &[]).cloned(),
    }
}

/// Resolve one name from claimants, aliases, or its proposed file. Cost
/// linear in the candidate buckets plus ordering alias paths when needed.
pub fn resolve_name(read: &NameClaims, name: &str, is_journal: bool) -> Resolved {
    let lookup = claim_lookup(read.journal_format(), name, requested_kind(is_journal));
    resolve_lookup(read, lookup, name, is_journal)
}

fn resolve_lookup(
    read: &NameClaims,
    lookup: ClaimLookup<'_>,
    name: &str,
    is_journal: bool,
) -> Resolved {
    let config = read.config();
    let format = read.journal_format();
    if let Some(found) = Resolved::claimed(&config.journals_dir, &claimants(read, &lookup)) {
        return found;
    }
    if !is_journal || lookup.day.is_some() {
        let day = lookup.day.map(JournalDate::from_ordinal);
        let owners = read.alias_declarers(name, day);
        if !owners.is_empty() {
            return Resolved::Alias { owners };
        }
    }
    Resolved::Absent {
        id: proposed_for_lookup(config, format, lookup),
    }
}

fn requested_kind(is_journal: bool) -> PageKind {
    if is_journal {
        PageKind::Journal
    } else {
        PageKind::Page
    }
}

/// The file a new page `name` is created as (the resolver's absent
/// answer), whatever claims or declares the name now: for a name a
/// helper frees first (a released alias). O(name bytes), no I/O.
pub fn proposed_file(config: &Config, format: &JournalFormat, name: &str, journal: bool) -> PageId {
    proposed_for_lookup(
        config,
        format,
        claim_lookup(format, name, requested_kind(journal)),
    )
}

fn proposed_for_lookup(config: &Config, format: &JournalFormat, lookup: ClaimLookup<'_>) -> PageId {
    match (lookup.kind, lookup.day) {
        (PageKind::Page, _) => proposed_page_file(config, &lookup.name),
        (PageKind::Journal, None) => proposed_journal_id(config, &lookup.name),
        (PageKind::Journal, Some(day)) => {
            proposed_day_file(config, format, JournalDate::from_ordinal(day))
        }
    }
}

/// The proposed file for an exact day, before considering any claimant.
/// O(path bytes), with no index or disk read.
pub fn proposed_day_file(config: &Config, format: &JournalFormat, day: JournalDate) -> PageId {
    proposed_journal_id(config, &format.file_stem(day))
}

/// The file a page named `name` would be created as: the configured pages
/// directory, the encoded name and the preferred format (the resolver's
/// absent answer for an ordinary page).
fn proposed_page_file(config: &Config, name: &str) -> PageId {
    let dir = &config.pages_dir;
    let leaf = proposed_page_leaf(config, name, config.preferred_format);
    PageId::from(format!("{dir}/{leaf}"))
}

/// The encoded leaf for an ordinary page name in an explicitly chosen text
/// format. The caller supplies the destination area and validates the path.
pub fn proposed_page_leaf(config: &Config, name: &str, format: Format) -> String {
    format!(
        "{}.{}",
        encode_page_name(name, config.file_name_format),
        format.ext()
    )
}

fn proposed_journal_id(config: &Config, stem: &str) -> PageId {
    let (dir, ext) = (&config.journals_dir, config.preferred_format.ext());
    PageId::from(format!("{dir}/{stem}.{ext}"))
}

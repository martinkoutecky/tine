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
pub use key_fold::fold_file_name;
pub use tine_base::key_fold::page_key;
mod target;
pub use target::{IndexedEntries, Inventory, Request, Target};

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

/// Real files holding this lookup. The index supplies buckets, and each
/// candidate is checked once per bucket read. No graph-wide selection.
fn claimants(read: &NameClaims, lookup: &ClaimLookup<'_>) -> Vec<PageEntry> {
    select_claimants(
        lookup,
        || match lookup.kind {
            Some(kind) => read.bucket(&lookup.name, kind).to_vec(),
            None => read.both_buckets(&lookup.name),
        },
        || read.both_buckets(&lookup.name),
    )
}

fn select_claimants(
    lookup: &ClaimLookup<'_>,
    typed: impl FnOnce() -> Vec<PageEntry>,
    both: impl FnOnce() -> Vec<PageEntry>,
) -> Vec<PageEntry> {
    let mut entries = typed();
    entries.retain(|entry| lookup.holds(entry));
    if !entries.is_empty() && lookup.day.is_none() && lookup.kind.is_some() {
        // A name that is no day is one identity across both kinds.
        entries = both();
        entries.retain(|entry| lookup.holds(entry));
    }
    entries
}

/// The real file that opens a classified name in a listing. Cost linear in
/// its candidate buckets, plus the listing's own discovery cost. `dir` ranks
/// combined non-day buckets. An exact day uses its discovery order.
fn opening_file(
    dir: &str,
    lookup: &ClaimLookup<'_>,
    discover: impl Fn(&str, PageKind) -> Vec<PageEntry>,
) -> Option<PageId> {
    let both = || {
        let mut entries = discover(&lookup.name, PageKind::Page);
        entries.extend(discover(&lookup.name, PageKind::Journal));
        entries
    };
    let entries = match (lookup.day, lookup.kind) {
        (Some(_), _) => select_claimants(lookup, both, Vec::new),
        (None, Some(kind)) => select_claimants(lookup, || discover(&lookup.name, kind), both),
        (None, None) => select_claimants(lookup, both, Vec::new),
    };
    match lookup.day {
        Some(_) => entries.into_iter().next()?.rel_path,
        None => owner(dir, &entries, &[]).cloned(),
    }
}

/// What written text opens: the identity (`day:<n>` or `page:<key>`), the
/// file or proposed path, the shown title, the kind and the day.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct WrittenTarget {
    pub identity: String,
    pub existing: bool,
    pub path: PageId,
    pub title: String,
    pub kind: PageKind,
    pub day: Option<i64>,
}

/// What written text opens, presented from the one selection
/// (`resolve_lookup`, CM 2.1 to 2.3): O(the name's buckets and alias
/// declarers), no I/O. `kind` is the file's kind when a file opens.
fn resolve_written(read: &NameClaims, text: &str) -> WrittenTarget {
    #[cfg(feature = "test-faults")]
    tine_base::cost_counters::written_name_request();
    let lookup = claims::written_lookup(&read.format, text);
    let (name, day) = (lookup.name.to_string(), lookup.day);
    let answer = resolve_lookup(read, lookup, text);
    let entry = answer
        .page_owner()
        .and_then(|id| read.claimant_at(&read.root.join(id.as_str())));
    let (title, day, kind) = entry
        .map_or((name, day, PageKind::from_journal(day.is_some())), |e| {
            (e.name.clone(), e.date_key, e.kind)
        });
    let identity = day.map_or_else(
        || format!("page:{}", page_key(&title)),
        |day| format!("day:{day}"),
    );
    let (existing, path) = match answer {
        Resolved::Absent { id } => (false, id),
        found => (
            true,
            found
                .page_owner()
                .cloned()
                .expect("a found answer has an owner"),
        ),
    };
    WrittenTarget {
        identity,
        existing,
        path,
        title,
        kind,
        day,
    }
}

/// The answer to a named lookup: its claimants, else (except for a non-date
/// journal request) its alias declarers, else the file it is created as.
fn resolve_lookup(read: &NameClaims, lookup: ClaimLookup<'_>, name: &str) -> Resolved {
    let config = &read.config;
    let format = &read.format;
    if let Some(found) = Resolved::claimed(&config.journals_dir, &claimants(read, &lookup)) {
        return found;
    }
    if lookup.kind != Some(PageKind::Journal) || lookup.day.is_some() {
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

/// The file a new page is created as (the resolver's absent answer to
/// `request`), whatever claims or declares the name now: for a name a
/// helper frees first (a released alias). O(name bytes), no I/O. `None`
/// for a day or file request.
pub fn proposed_file(
    config: &Config,
    format: &JournalFormat,
    request: Request<'_>,
) -> Option<PageId> {
    let (lookup, _, _) = request.named(format)?;
    Some(proposed_for_lookup(config, format, lookup))
}

fn proposed_for_lookup(config: &Config, format: &JournalFormat, lookup: ClaimLookup<'_>) -> PageId {
    match (lookup.kind, lookup.day) {
        (_, Some(day)) => proposed_day_file(config, format, JournalDate::from_ordinal(day)),
        (Some(PageKind::Journal), None) => proposed_journal_id(config, &lookup.name),
        _ => proposed_page_file(config, &lookup.name),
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

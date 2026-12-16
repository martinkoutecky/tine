//! Graph selection, rows, proposals, destinations, vacancy, cold listings, and
//! restricted publication answers.
//!
//! All choice enums and fields stay private so only [`Inventory`] and
//! [`Listing`] can construct [`Target`], [`Row`], [`Proposal`],
//! [`Destination`], [`Vacancy`], and [`Provisional`].
use crate::claims::{named_lookup, written_lookup, ClaimLookup, Claims};
use crate::identity::{
    ancestors, encode_page_name, is_namespace_name, Address, Day, Invalid, Origin, PageEntry,
    PageId, PageKind,
};
use crate::name_claims::{rank_owner, select_claimants_from};
use crate::name_publication::{NameDestination, ResolvedWire};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::Arc;
use tine_base::format::Format;
use tine_base::key_fold::{page_key, PageKey};
use tine_config::date::{JournalDate, JournalFormat};
use tine_config::Config;

/// Direct reads of a captured publication's indexed physical entries.
pub trait IndexedEntries {
    fn by_day(&self, day: Day) -> Option<&PageEntry>;
    fn by_file(&self, id: &PageId) -> Option<&PageEntry>;
}

/// Sealed creation proposal produced only by the names owner.
///
/// Never a [`PageId`] directly: callers explicitly project [`Self::path`] or
/// [`Self::leaf`] at the boundary, keeping proposals distinct from existing files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal(ProposedPath);

#[derive(Clone, Debug, PartialEq, Eq)]
struct ProposedPath {
    path: PageId,
    leaf: String,
    name: String,
    kind: PageKind,
    day: Option<Day>,
    format: Format,
}

impl Proposal {
    fn new(
        path: PageId,
        leaf: String,
        name: String,
        kind: PageKind,
        day: Option<Day>,
        format: Format,
    ) -> Self {
        Self(ProposedPath {
            path,
            leaf,
            name,
            kind,
            day,
            format,
        })
    }

    /// Graph-relative proposed path (e.g. `pages/Foo.md` or `journals/2026_11_02.md`).
    pub fn path(&self) -> &PageId {
        &self.0.path
    }

    /// Consume this proposal and return its graph-relative path.
    pub fn into_path(self) -> PageId {
        self.0.path
    }

    /// Encoded filename leaf (e.g. `Foo.md`), without directory prefix.
    pub fn leaf(&self) -> &str {
        &self.0.leaf
    }

    /// Proposed display name or journal title.
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// Proposed page kind.
    pub fn kind(&self) -> PageKind {
        self.0.kind
    }

    /// Calendar day if this proposal is for a journal day.
    pub fn day(&self) -> Option<Day> {
        self.0.day
    }

    /// Text format of the proposed file.
    pub fn format(&self) -> Format {
        self.0.format
    }
}

/// Which proposal grammar an operation needs when no file exists.
#[derive(Clone, Copy, Debug)]
pub enum ProposalOp<'a> {
    /// Ordinary page in the graph's preferred format.
    Page(&'a str),
    /// Calendar day in the configured journals directory and preferred format.
    Day(Day),
    /// Bundled Guide page (always Markdown in pages directory).
    Guide(&'a str),
    /// Stray rescue destination keeping the source file's format.
    Rescue { name: &'a str, format: Format },
    /// Reference-only rename virtual target (default Markdown in pages directory).
    ReferenceOnlyRename(&'a str),
    /// Rename destination leaf keeping the moved file's directory and format.
    RenameLeaf {
        name: &'a str,
        parent: Option<&'a str>,
        format: Format,
    },
    /// Journal-directory undated page in preferred format.
    UndatedJournal(&'a str),
    /// Written text (date -> day proposal, otherwise page proposal).
    Written(&'a str),
}

/// Pure proposal construction under a captured `config` and `format`, for
/// seed/creation paths that do not hold a live graph inventory yet (such as
/// demo graph creation or rescue pre-plan).
pub fn propose(config: &Config, format: &JournalFormat, op: ProposalOp<'_>) -> Proposal {
    match op {
        ProposalOp::Page(name) => propose_page(config, name, config.preferred_format),
        ProposalOp::Day(day) => propose_day(config, format, day),
        ProposalOp::Guide(name) => propose_page(config, name, Format::Md),
        ProposalOp::Rescue { name, format: fmt } => propose_page(config, name, fmt),
        ProposalOp::ReferenceOnlyRename(name) => propose_page(config, name, Format::Md),
        ProposalOp::RenameLeaf {
            name,
            parent,
            format: fmt,
        } => {
            let leaf = encode_leaf(config, name, fmt);
            let rel = match parent {
                Some(dir) => format!("{dir}/{leaf}"),
                None => leaf.clone(),
            };
            Proposal::new(
                PageId::from(rel),
                leaf,
                name.to_owned(),
                PageKind::Page,
                None,
                fmt,
            )
        }
        ProposalOp::UndatedJournal(name) => propose_undated_journal(config, name),
        ProposalOp::Written(text) => {
            let lookup = written_lookup(format, text);
            propose_for_lookup(config, format, &lookup)
        }
    }
}

fn encode_leaf(config: &Config, name: &str, format: Format) -> String {
    format!(
        "{}.{}",
        encode_page_name(name, config.file_name_format),
        format.ext()
    )
}

fn propose_page(config: &Config, name: &str, format: Format) -> Proposal {
    let leaf = encode_leaf(config, name, format);
    let path = PageId::from(format!("{}/{leaf}", config.pages_dir));
    Proposal::new(path, leaf, name.to_owned(), PageKind::Page, None, format)
}

fn propose_day(config: &Config, format: &JournalFormat, day: Day) -> Proposal {
    let date = day.date();
    let stem = format.file_stem(date);
    let ext = config.preferred_format.ext();
    let leaf = format!("{stem}.{ext}");
    let path = PageId::from(format!("{}/{leaf}", config.journals_dir));
    Proposal::new(
        path,
        leaf,
        format.title(date),
        PageKind::Journal,
        Some(day),
        config.preferred_format,
    )
}

fn propose_undated_journal(config: &Config, stem: &str) -> Proposal {
    let ext = config.preferred_format.ext();
    let leaf = format!("{stem}.{ext}");
    let path = PageId::from(format!("{}/{leaf}", config.journals_dir));
    Proposal::new(
        path,
        leaf,
        stem.to_owned(),
        PageKind::Journal,
        None,
        config.preferred_format,
    )
}

fn propose_for_lookup(
    config: &Config,
    format: &JournalFormat,
    lookup: &ClaimLookup<'_>,
) -> Proposal {
    match (lookup.kind, lookup.day) {
        (_, Some(ord)) => {
            let day = Day::from_date(JournalDate::from_ordinal(ord));
            propose_day(config, format, day)
        }
        (Some(PageKind::Journal), None) => propose_undated_journal(config, &lookup.name),
        _ => propose_page(config, &lookup.name, config.preferred_format),
    }
}

/// Result of [`Inventory::vacancy`] checking both parsed/claimed entries and
/// unreadable diagnostics for a proposed path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vacancy {
    path: PageId,
    occupied_by_claim: bool,
    unreadable_reason: Option<String>,
}

impl Vacancy {
    /// Whether the proposed path is vacant in the captured graph.
    pub fn is_vacant(&self) -> bool {
        !self.occupied_by_claim && self.unreadable_reason.is_none()
    }

    /// Borrow the proposed path only if it is vacant.
    pub fn vacant_path(&self) -> Option<&PageId> {
        self.is_vacant().then_some(&self.path)
    }

    /// Unreadable diagnostic obstructing this path, if any.
    pub fn unreadable_reason(&self) -> Option<&str> {
        self.unreadable_reason.as_deref()
    }

    /// Whether a parsed/indexed claim already occupies this exact path.
    pub fn occupied_by_claim(&self) -> bool {
        self.occupied_by_claim
    }
}

/// Sealed resolution answer produced only by [`Inventory`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target<'g> {
    choice: Choice<'g>,
    day: Option<Day>,
    asks_journal: bool,
    opened_title: Option<String>,
    opened_kind: Option<PageKind>,
    opened_day: Option<Day>,
    diagnostic: Option<String>,
    _lifetime: PhantomData<&'g Claims>,
}

#[derive(Clone, Debug)]
enum Choice<'g> {
    Existing {
        id: PageId,
        others: Vec<PageId>,
        entry: Option<&'g PageEntry>,
    },
    Alias {
        owners: Vec<PageId>,
    },
    Absent {
        proposal: Proposal,
    },
    Unavailable,
}

impl PartialEq for Choice<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Existing {
                    id: a, others: ao, ..
                },
                Self::Existing {
                    id: b, others: bo, ..
                },
            ) => a == b && ao == bo,
            (Self::Alias { owners: a }, Self::Alias { owners: b }) => a == b,
            (Self::Absent { proposal: a }, Self::Absent { proposal: b }) => a == b,
            (Self::Unavailable, Self::Unavailable) => true,
            _ => false,
        }
    }
}

impl Eq for Choice<'_> {}

impl<'g> Target<'g> {
    fn from_claims_choice(
        claims: &'g Claims,
        choice: Choice<'g>,
        day: Option<Day>,
        asks_journal: bool,
    ) -> Self {
        let owner_id = match &choice {
            Choice::Existing { id, .. } => Some(id),
            Choice::Alias { owners } => owners.first(),
            Choice::Absent { .. } | Choice::Unavailable => None,
        };
        let entry = match &choice {
            Choice::Existing {
                entry: Some(entry), ..
            } => Some(*entry),
            _ => owner_id.and_then(|id| claims.claimant_by_id(id)),
        };
        let (opened_title, opened_kind, opened_day) = match entry {
            Some(e) => (
                Some(e.name.clone()),
                Some(e.kind),
                e.date_key.and_then(|d| Day::from_ordinal(d).ok()),
            ),
            None => (None, None, None),
        };
        Self {
            choice,
            day,
            asks_journal,
            opened_title,
            opened_kind,
            opened_day,
            diagnostic: None,
            _lifetime: PhantomData,
        }
    }

    /// The file this answer opens: winning claimant, else first alias owner,
    /// else `None` when absent or unavailable. O(1).
    pub fn file(&self) -> Option<&PageId> {
        match &self.choice {
            Choice::Existing { id, .. } => Some(id),
            Choice::Alias { owners } => owners.first(),
            Choice::Absent { .. } | Choice::Unavailable => None,
        }
    }

    /// Winning physical claimant only (`None` for aliases and absences).
    pub fn claimant(&self) -> Option<&PageId> {
        match &self.choice {
            Choice::Existing { id, .. } => Some(id),
            _ => None,
        }
    }

    /// Losing physical claimants (`others`), empty unless existing with twins.
    pub fn alternates(&self) -> &[PageId] {
        match &self.choice {
            Choice::Existing { others, .. } => others,
            _ => &[],
        }
    }

    /// All physical claimants (winner first, then alternates). Empty unless existing.
    pub fn all_claimants(&self) -> Vec<PageId> {
        match &self.choice {
            Choice::Existing { id, others, .. } => {
                let mut out = Vec::with_capacity(1 + others.len());
                out.push(id.clone());
                out.extend(others.iter().cloned());
                out
            }
            _ => Vec::new(),
        }
    }

    /// Direct alias declarers in path order. Empty unless alias.
    pub fn alias_owners(&self) -> &[PageId] {
        match &self.choice {
            Choice::Alias { owners } => owners,
            _ => &[],
        }
    }

    /// Proposed creation path when absent.
    pub fn proposal(&self) -> Option<&Proposal> {
        match &self.choice {
            Choice::Absent { proposal } => Some(proposal),
            _ => None,
        }
    }

    /// The proposed path when absent, or the opening file when existing/alias.
    pub fn file_or_proposed_path(&self) -> Option<&PageId> {
        self.file().or_else(|| self.proposal().map(Proposal::path))
    }

    /// Whether a physical file claims the requested identity.
    pub fn is_existing(&self) -> bool {
        matches!(self.choice, Choice::Existing { .. })
    }

    /// Whether direct alias declarers answer the requested identity.
    pub fn is_alias(&self) -> bool {
        matches!(self.choice, Choice::Alias { .. })
    }

    /// Whether no file or alias answers the requested identity (a proposal exists).
    pub fn is_absent(&self) -> bool {
        matches!(self.choice, Choice::Absent { .. })
    }

    /// Whether the target is unavailable (e.g. missing explicit file).
    pub fn is_unavailable(&self) -> bool {
        matches!(self.choice, Choice::Unavailable)
    }

    /// Calendar day parsed from the request (or requested directly), if any.
    pub fn day(&self) -> Option<Day> {
        self.day
    }

    /// Display title of the opened file, if resolved to a known physical entry.
    pub fn opened_title(&self) -> Option<&str> {
        self.opened_title.as_deref()
    }

    /// Kind of the opened file, if resolved to a known physical entry.
    pub fn opened_kind(&self) -> Option<PageKind> {
        self.opened_kind
    }

    /// Calendar day of the opened file, if resolved to a dated physical entry.
    pub fn opened_day(&self) -> Option<Day> {
        self.opened_day
    }

    /// Unreadable diagnostic of the opened file, if any.
    pub fn diagnostic(&self) -> Option<&str> {
        self.diagnostic.as_deref()
    }

    /// Whether the request asks a journal (written date, or typed journal).
    pub fn asks_journal(&self) -> bool {
        self.asks_journal
    }

    /// The day a live read may probe on disk: only an absent answer to a
    /// request that asks a journal and reads as a day (N1 Operation Table).
    pub fn unindexed_day(&self) -> Option<Day> {
        match (&self.choice, self.day, self.asks_journal) {
            (Choice::Absent { .. }, Some(day), true) => Some(day),
            _ => None,
        }
    }

    /// Borrow the indexed physical entry when resolved directly via [`IndexedEntries`].
    #[inline]
    pub fn entry(&self) -> Option<&'g PageEntry> {
        match &self.choice {
            Choice::Existing { entry, .. } => *entry,
            _ => None,
        }
    }

    /// Detach the `'g` lifetime for storage in owned inventory rows while
    /// keeping the sealed `Target` type.
    pub fn into_owned(self) -> Target<'static> {
        let choice = match self.choice {
            Choice::Existing { id, others, .. } => Choice::Existing {
                id,
                others,
                entry: None,
            },
            Choice::Alias { owners } => Choice::Alias { owners },
            Choice::Absent { proposal } => Choice::Absent { proposal },
            Choice::Unavailable => Choice::Unavailable,
        };
        Target {
            choice,
            day: self.day,
            asks_journal: self.asks_journal,
            opened_title: self.opened_title,
            opened_kind: self.opened_kind,
            opened_day: self.opened_day,
            diagnostic: self.diagnostic,
            _lifetime: PhantomData,
        }
    }

    /// Explicit wire serialization boundary (carries no write authority).
    pub fn to_wire(&self) -> ResolvedWire {
        self.to_wire_with_diagnostic(None)
    }

    pub(crate) fn to_wire_in(&self, claims: &Claims) -> ResolvedWire {
        let diag = self
            .file()
            .and_then(|id| claims.unreadable_reason(id.as_str()))
            .map(str::to_owned);
        self.to_wire_with_diagnostic(diag)
    }

    fn to_wire_with_diagnostic(&self, extra_diagnostic: Option<String>) -> ResolvedWire {
        let destination = || {
            let path = self.file()?.clone();
            let title = self.opened_title.clone()?;
            let kind = self.opened_kind?;
            Some(NameDestination::new(
                path,
                title,
                kind,
                self.opened_day.map(Day::ordinal),
                self.diagnostic.clone().or(extra_diagnostic),
            ))
        };
        let day = self.day.map(Day::ordinal);
        match &self.choice {
            Choice::Existing { id, others, .. } => ResolvedWire::Existing {
                id: id.clone(),
                others: others.clone(),
                destination: destination(),
                day,
            },
            Choice::Alias { owners } => ResolvedWire::Alias {
                owners: owners.clone(),
                destination: destination(),
                day,
            },
            Choice::Absent { proposal } => ResolvedWire::Absent {
                id: proposal.path().clone(),
                day,
            },
            Choice::Unavailable => ResolvedWire::Unknown,
        }
    }
}

/// Destination name and kind a link or namespace parent opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkDestination {
    pub name: String,
    pub is_journal: bool,
}

/// What kind of row [`Inventory::row`] constructs.
#[derive(Clone, Copy, Debug)]
pub enum Subject<'g> {
    /// One exact physical file (e.g. `ActiveFilesUnder` or `ConflictingFiles`).
    Physical(&'g PageEntry),
    /// A claimed spelling belonging to `entry`'s bucket (`All`, `FilesAtOrUnder`,
    /// `JournalFilesBefore`, `JournalFile`, `File`).
    ClaimedSpelling {
        spelling: &'g str,
        entry: &'g PageEntry,
    },
    /// An alias-only spelling with its optional day.
    DeclaredAlias { spelling: &'g str, day: Option<Day> },
    /// A reference-only or namespace-parent spelling.
    Fileless {
        spelling: &'g str,
        namespace_parent: bool,
    },
    /// A referenced journal day (`ReferencedJournals`).
    ReferencedDay(Day),
}

/// Sealed inventory row produced only by [`Inventory::row`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row<'g>(ListingRow<'g>);

#[derive(Clone, Debug, PartialEq, Eq)]
struct ListingRow<'g> {
    name: String,
    target: Target<'g>,
    is_journal: bool,
    day: Option<Day>,
    link: Option<LinkDestination>,
    namespace_parent: bool,
    parent: Option<LinkDestination>,
    namespace_day: bool,
    not_namespace: bool,
    namespace_excluded: bool,
}

impl<'g> Row<'g> {
    pub fn name(&self) -> &str {
        &self.0.name
    }

    pub fn target(&self) -> &Target<'g> {
        &self.0.target
    }

    pub fn is_journal(&self) -> bool {
        self.0.is_journal
    }

    pub fn day(&self) -> Option<Day> {
        self.0.day
    }

    pub fn link(&self) -> Option<&LinkDestination> {
        self.0.link.as_ref()
    }

    pub fn namespace_parent(&self) -> bool {
        self.0.namespace_parent
    }

    pub fn parent(&self) -> Option<&LinkDestination> {
        self.0.parent.as_ref()
    }

    pub fn namespace_day(&self) -> bool {
        self.0.namespace_day
    }

    pub fn not_namespace(&self) -> bool {
        self.0.not_namespace
    }

    pub fn namespace_excluded(&self) -> bool {
        self.0.namespace_excluded
    }

    pub fn into_owned(self) -> Row<'static> {
        let r = self.0;
        Row(ListingRow {
            name: r.name,
            target: r.target.into_owned(),
            is_journal: r.is_journal,
            day: r.day,
            link: r.link,
            namespace_parent: r.namespace_parent,
            parent: r.parent,
            namespace_day: r.namespace_day,
            not_namespace: r.not_namespace,
            namespace_excluded: r.namespace_excluded,
        })
    }
}

/// Presentation metadata derived from a resolved [`Target`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presentation<'g> {
    title: String,
    kind: PageKind,
    day: Option<Day>,
    source_format: Option<Format>,
    existing: bool,
    is_alias: bool,
    diagnostic: Option<&'g str>,
}

impl<'g> Presentation<'g> {
    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn kind(&self) -> PageKind {
        self.kind
    }

    pub fn day(&self) -> Option<Day> {
        self.day
    }

    pub fn source_format(&self) -> Option<Format> {
        self.source_format
    }

    pub fn existing(&self) -> bool {
        self.existing
    }

    pub fn is_alias(&self) -> bool {
        self.is_alias
    }

    pub fn diagnostic(&self) -> Option<&'g str> {
        self.diagnostic
    }
}

/// Published link title input for [`Inventory::published`].
#[derive(Clone, Copy, Debug)]
pub struct PublishedTitle<'a>(&'a str);

impl<'a> PublishedTitle<'a> {
    /// Construct a published-title lookup operand from a rendered document title.
    pub fn new(title: &'a str) -> Self {
        Self(title)
    }

    /// Borrow the raw published title string.
    pub fn as_str(&self) -> &'a str {
        self.0
    }
}

/// Restricted publication lookup over the allowed set of published pages.
/// Replaces `page_slug`, `publish_page_allowed`, `publish_file_allowed` and `doc_named`.
#[derive(Clone, Debug, Default)]
pub struct PublishedSet {
    by_key: HashMap<PageKey, (PageId, String)>,
}

impl PublishedSet {
    /// Build a restricted publication lookup from `(page_key, path, slug)` pairs.
    pub fn from_allowed(entries: impl IntoIterator<Item = (PageKey, PageId, String)>) -> Self {
        let mut by_key = HashMap::new();
        for (key, path, slug) in entries {
            by_key.insert(key, (path, slug));
        }
        Self { by_key }
    }

    /// Whether `name` is present in this restricted publication.
    pub fn allows_page(&self, name: &str) -> bool {
        self.by_key.contains_key(&page_key(name))
    }

    /// Whether physical `path` is the published owner of `name` in this export.
    pub fn allows_file(&self, name: &str, path: &str) -> bool {
        self.by_key
            .get(&page_key(name))
            .is_some_and(|(file, _)| file.as_str() == path)
    }

    /// Published slug for `name`, if exported.
    pub fn slug(&self, name: &str) -> Option<&str> {
        self.by_key
            .get(&page_key(name))
            .map(|(_, slug)| slug.as_str())
    }

    /// Published physical file path for `name`, if exported.
    pub fn file(&self, name: &str) -> Option<&PageId> {
        self.by_key.get(&page_key(name)).map(|(file, _)| file)
    }
}

/// Operation operands for [`Inventory::destination`].
#[derive(Clone, Copy, Debug)]
pub enum Operation<'a> {
    /// Written page creation (`create_written`): opens existing/alias or proposes creation.
    CreateWritten {
        text: &'a str,
    },
    /// CLI named page creation (`page create`): page-first, date-fallback on absent.
    CreateNamed {
        name: &'a str,
    },
    /// Named capture: page-first, stem-first.
    NamedCapture {
        name: &'a str,
    },
    /// Generated bundled Guide copy: page-first, stem-first; proposes Markdown.
    GeneratedGuide {
        title: &'a str,
    },
    /// Generated PDF annotation page: page-first, stem-first.
    GeneratedPdf {
        name: &'a str,
    },
    /// Stray rescue to ordinary page: checks unclaimed page, proposes `format`.
    Rescue {
        name: &'a str,
        format: Format,
    },
    /// Rename source lookup (preflight): page-first with journal retry on absent;
    /// refuses duplicate files, ignores aliases.
    RenameSource {
        name: &'a str,
        expected_path: Option<&'a str>,
    },
    /// CLI write-page lookup (must exist): page-first, journal retry on absent;
    /// refuses ambiguous files or aliases, returns `NotFound` when absent.
    CliWrite {
        name: &'a str,
    },
    /// CLI read-page lookup: page-first, journal retry on absent;
    /// refuses ambiguous aliases (returns first claimant on duplicate files).
    CliRead {
        name: &'a str,
    },
    /// CLI journal day write lookup: refuses ambiguous claimants for `day`.
    CliJournalWrite {
        day: Day,
    },
    /// Search scope lookup by persisted page or journal name.
    SearchScopePage {
        name: &'a str,
    },
    SearchScopeJournal {
        name: &'a str,
    },
    /// OS handoff source lookup by persisted page or journal name.
    OsHandoffPage {
        name: &'a str,
    },
    OsHandoffJournal {
        name: &'a str,
    },
}

/// Deletion operands for [`Inventory::deletion`]. Unifies CLI and Window named
/// deletes (`K01`: 2 -> 1).
#[derive(Clone, Copy, Debug)]
pub enum Deletion<'a> {
    /// Window confirmed page deletion (stem-first page lookup + expected path check).
    ConfirmedPage {
        name: &'a str,
        expected_path: Option<&'a str>,
    },
    /// Window confirmed journal deletion (stem-first journal lookup + expected path check).
    ConfirmedJournal {
        name: &'a str,
        expected_path: Option<&'a str>,
    },
    /// CLI named page deletion (page-first with journal retry on absent; refuses twins,
    /// requires a physical claimant).
    CliNamed { name: &'a str },
}

/// Sealed operation destination produced by [`Inventory::destination`] or
/// [`Inventory::deletion`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destination(Selection);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Selection {
    Existing {
        id: PageId,
        others: Vec<PageId>,
        day: Option<Day>,
        kind: PageKind,
        title: Option<String>,
    },
    Alias {
        owners: Vec<PageId>,
        day: Option<Day>,
        kind: PageKind,
        title: Option<String>,
    },
    Proposed(Proposal),
    AbsentNoop,
}

impl Destination {
    /// Existing opening file (physical claimant or alias owner), if any.
    pub fn existing(&self) -> Option<&PageId> {
        match &self.0 {
            Selection::Existing { id, .. } => Some(id),
            Selection::Alias { owners, .. } => owners.first(),
            Selection::Proposed(_) | Selection::AbsentNoop => None,
        }
    }

    /// Physical claimant only (not alias).
    pub fn claimant(&self) -> Option<&PageId> {
        match &self.0 {
            Selection::Existing { id, .. } => Some(id),
            _ => None,
        }
    }

    /// Creation proposal if this destination needs creation.
    pub fn proposal(&self) -> Option<&Proposal> {
        match &self.0 {
            Selection::Proposed(proposal) => Some(proposal),
            _ => None,
        }
    }

    /// Opening file or proposed creation path.
    pub fn file_or_proposal(&self) -> Option<&PageId> {
        self.existing()
            .or_else(|| self.proposal().map(Proposal::path))
    }

    /// Whether this destination is an absent deletion no-op.
    pub fn is_absent_noop(&self) -> bool {
        matches!(self.0, Selection::AbsentNoop)
    }

    /// Whether this destination resolved to an alias.
    pub fn is_alias(&self) -> bool {
        matches!(self.0, Selection::Alias { .. })
    }

    /// Calendar day associated with this destination, if any.
    pub fn day(&self) -> Option<Day> {
        match &self.0 {
            Selection::Existing { day, .. } | Selection::Alias { day, .. } => *day,
            Selection::Proposed(p) => p.day(),
            Selection::AbsentNoop => None,
        }
    }

    /// Page kind associated with this destination.
    pub fn kind(&self) -> PageKind {
        match &self.0 {
            Selection::Existing { kind, .. } | Selection::Alias { kind, .. } => *kind,
            Selection::Proposed(p) => p.kind(),
            Selection::AbsentNoop => PageKind::Page,
        }
    }

    /// Display title of this destination, if available.
    pub fn title(&self) -> Option<&str> {
        match &self.0 {
            Selection::Existing { title, .. } | Selection::Alias { title, .. } => title.as_deref(),
            Selection::Proposed(p) => Some(p.name()),
            Selection::AbsentNoop => None,
        }
    }

    /// Alternate physical claimants (empty unless existing with twins).
    pub fn alternates(&self) -> &[PageId] {
        match &self.0 {
            Selection::Existing { others, .. } => others,
            _ => &[],
        }
    }

    /// Alias declarers (empty unless alias).
    pub fn alias_owners(&self) -> &[PageId] {
        match &self.0 {
            Selection::Alias { owners, .. } => owners,
            _ => &[],
        }
    }
}

/// Typed domain refusal from [`Inventory::destination`] or [`Inventory::deletion`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Multiple physical files claim the target name or day.
    AmbiguousClaimants(Vec<PageId>),
    /// Multiple pages declare the target name as an alias.
    AmbiguousAliases(Vec<PageId>),
    /// Confirmed path or absence expectation disagrees with the current owner.
    StaleExpectedPath {
        expected: Option<PageId>,
        actual: Option<PageId>,
    },
    /// No file or alias owns the requested name.
    NotFound,
    /// A file or alias already owns the target name when creation/rescue requires absence.
    AlreadyExists(PageId),
    /// Invalid input operand.
    Invalid(Invalid),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AmbiguousClaimants(files) => write!(
                f,
                "multiple files claim this name ({})",
                files
                    .iter()
                    .map(|id| id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::AmbiguousAliases(owners) => write!(
                f,
                "multiple pages declare this alias ({})",
                owners
                    .iter()
                    .map(|id| id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::StaleExpectedPath { .. } => f.write_str("page destination changed"),
            Self::NotFound => f.write_str("page not found"),
            Self::AlreadyExists(id) => write!(f, "page already exists at {}", id.as_str()),
            Self::Invalid(invalid) => write!(f, "{invalid}"),
        }
    }
}

impl std::error::Error for Refusal {}

#[path = "target_inventory.rs"]
mod inventory;
pub use inventory::{Inventory, Listing, Provisional};

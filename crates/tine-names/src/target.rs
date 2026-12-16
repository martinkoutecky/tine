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

/// Borrowed resolver over one captured publication's [`Claims`].
#[derive(Clone, Copy)]
pub struct Inventory<'g> {
    claims: &'g Claims,
    indexed: Option<&'g dyn IndexedEntries>,
}

impl<'g> Inventory<'g> {
    /// Create an inventory view over captured [`Claims`].
    pub fn new(claims: &'g Claims) -> Self {
        Self {
            claims,
            indexed: None,
        }
    }

    /// Create an inventory view with direct physical entry lookups (for `Day`
    /// and `File` addresses backed by parsed pages).
    pub fn with_indexed(claims: &'g Claims, indexed: &'g dyn IndexedEntries) -> Self {
        Self {
            claims,
            indexed: Some(indexed),
        }
    }

    /// Resolve any [`Address`] to a sealed [`Target`].
    #[inline]
    pub fn resolve(&self, address: &Address<'_>) -> Target<'g> {
        #[cfg(feature = "test-faults")]
        if matches!(address.0, Origin::Written(_)) {
            tine_base::cost_counters::written_name_request();
        }
        match address.0 {
            Origin::Day(day) => {
                #[cfg(feature = "test-faults")]
                tine_base::cost_counters::name_index_read();
                let entry = match self.indexed {
                    Some(rows) => rows.by_day(day).filter(|row| row.rel_path.is_some()),
                    None => self.claims.day_index().winner_entry(day),
                };
                match entry {
                    Some(entry) => {
                        let id = entry.rel_path.clone().expect("day entry has path");
                        let others = self.day_alternates(day, &id);
                        Target::from_claims_choice(
                            self.claims,
                            Choice::Existing {
                                id,
                                others,
                                entry: Some(entry),
                            },
                            Some(day),
                            true,
                        )
                    }
                    None => Target::from_claims_choice(
                        self.claims,
                        Choice::Absent {
                            proposal: propose_day(self.claims.config(), self.claims.format(), day),
                        },
                        Some(day),
                        true,
                    ),
                }
            }
            Origin::File(id) => {
                #[cfg(feature = "test-faults")]
                tine_base::cost_counters::name_index_read();
                let entry = match self.indexed {
                    Some(rows) => rows.by_file(id),
                    None => self.claims.claimant_by_id(id),
                };
                match entry {
                    Some(entry) => {
                        let day = entry.date_key.and_then(|d| Day::from_ordinal(d).ok());
                        Target::from_claims_choice(
                            self.claims,
                            Choice::Existing {
                                id: entry.rel_path.clone().unwrap_or_else(|| id.clone()),
                                others: Vec::new(),
                                entry: Some(entry),
                            },
                            day,
                            entry.kind == PageKind::Journal,
                        )
                    }
                    None => {
                        let mut target = Target::from_claims_choice(
                            self.claims,
                            Choice::Unavailable,
                            None,
                            false,
                        );
                        target.diagnostic = self
                            .claims
                            .unreadable_reason(id.as_str())
                            .map(str::to_owned);
                        target
                    }
                }
            }
            Origin::JournalArg { arg, today } => {
                match crate::identity::read_journal_argument(arg, self.claims.format(), today) {
                    Ok(day) => self.resolve(&crate::identity::day(day)),
                    Err(_) => {
                        Target::from_claims_choice(self.claims, Choice::Unavailable, None, true)
                    }
                }
            }
            _ => {
                let Some((lookup, name, asks_journal)) =
                    named_lookup(self.claims.format(), address)
                else {
                    return Target::from_claims_choice(
                        self.claims,
                        Choice::Unavailable,
                        None,
                        false,
                    );
                };
                self.resolve_lookup(&lookup, name, asks_journal)
            }
        }
    }

    fn day_alternates(&self, day: Day, winner: &PageId) -> Vec<PageId> {
        let title = self.claims.format().title(day.date());
        self.claims
            .physical
            .bucket_raw(&title, PageKind::Journal)
            .iter()
            .filter(|e| e.date_key == Some(day.ordinal()))
            .filter_map(|e| e.rel_path.as_ref())
            .filter(|id| *id != winner)
            .cloned()
            .collect()
    }

    fn resolve_lookup(
        &self,
        lookup: &ClaimLookup<'_>,
        name: &str,
        asks_journal: bool,
    ) -> Target<'g> {
        let day = lookup.day.and_then(|ord| Day::from_ordinal(ord).ok());
        let claimants = self.claims.select_physical(lookup);
        if let Some(choice) = self.claimed_choice(&claimants) {
            return Target::from_claims_choice(self.claims, choice, day, asks_journal);
        }
        if lookup.kind != Some(PageKind::Journal) || lookup.day.is_some() {
            let owners = self
                .claims
                .alias_declarers_raw(page_key(name).as_str(), day.map(Day::date));
            if !owners.is_empty() {
                return Target::from_claims_choice(
                    self.claims,
                    Choice::Alias { owners },
                    day,
                    asks_journal,
                );
            }
        }
        let proposal = propose_for_lookup(self.claims.config(), self.claims.format(), lookup);
        Target::from_claims_choice(self.claims, Choice::Absent { proposal }, day, asks_journal)
    }

    fn claimed_choice(&self, entries: &[PageEntry]) -> Option<Choice<'g>> {
        let id = rank_owner(&self.claims.config.journals_dir, entries, &[])?.clone();
        let others = entries
            .iter()
            .filter_map(|entry| entry.rel_path.clone())
            .filter(|other| *other != id)
            .collect();
        let entry = self.claims.claimant_by_id(&id);
        Some(Choice::Existing { id, others, entry })
    }

    /// Compute the proposal for `op` under this inventory's config and format.
    pub fn proposal(&self, op: &ProposalOp<'_>) -> Proposal {
        propose(self.claims.config(), self.claims.format(), *op)
    }

    /// Check whether `proposal` is vacant in the captured graph (neither a
    /// parsed/claimed page nor an unreadable file occupies its exact path).
    pub fn vacancy(&self, proposal: &Proposal) -> Vacancy {
        let path = proposal.path();
        let occupied_by_claim = match self.indexed {
            Some(rows) => rows.by_file(path).is_some(),
            None => self.claims.claimant_by_id(path).is_some(),
        };
        let unreadable_reason = self
            .claims
            .unreadable_reason(path.as_str())
            .map(str::to_owned);
        Vacancy {
            path: path.clone(),
            occupied_by_claim,
            unreadable_reason,
        }
    }

    /// Proposed path for `day` if the day has no claimant and (for lossy
    /// filename formats) the exact proposed path is vacant.
    pub fn vacant_journal_proposal(&self, day: Day) -> Option<Proposal> {
        let target = self.resolve(&crate::identity::day(day));
        let proposal = target.proposal()?.clone();
        let stem = std::path::Path::new(proposal.path().as_str())
            .file_stem()?
            .to_str()?;
        let parsed = self
            .claims
            .format()
            .parse_stem(stem)
            .map(|d| d.ordinal_key());
        if parsed == Some(day.ordinal()) || self.vacancy(&proposal).is_vacant() {
            Some(proposal)
        } else {
            None
        }
    }

    /// Published link target: if exactly one physical claimant has an exact
    /// literal title match across both kinds, select that physical file;
    /// otherwise fall back to written resolution. Never used to choose a write.
    pub fn published(&self, address: PublishedTitle<'_>) -> Target<'g> {
        let title = address.as_str();
        if let Some(id) = self.claims.exact_unique_physical_title(title) {
            return self.resolve(&crate::identity::file(id));
        }
        self.resolve(&crate::identity::written(title))
    }

    /// Presentation metadata for an already resolved [`Target`].
    pub fn presentation(&self, target: &Target<'g>) -> Presentation<'g> {
        let title = target
            .opened_title()
            .or_else(|| target.proposal().map(Proposal::name))
            .unwrap_or("")
            .to_owned();
        let kind = target
            .opened_kind()
            .or_else(|| target.proposal().map(Proposal::kind))
            .unwrap_or_else(|| PageKind::from_journal(target.day().is_some()));
        let day = if target.file().is_some() {
            target.opened_day()
        } else {
            target
                .proposal()
                .and_then(Proposal::day)
                .or_else(|| target.day())
        };
        let source_format = target
            .file()
            .map(|id| Format::from_path(id.as_str().as_ref()))
            .or_else(|| target.proposal().map(Proposal::format));
        let diagnostic = target
            .file()
            .and_then(|id| self.claims.unreadable_reason(id.as_str()));
        Presentation {
            title,
            kind,
            day,
            source_format,
            existing: target.is_existing() || target.is_alias(),
            is_alias: target.is_alias(),
            diagnostic,
        }
    }

    /// What a `[[name]]` link opens in this captured view.
    pub fn link_destination(&self, name: &str) -> LinkDestination {
        let key = page_key(name);
        if let Some(entry) = self.claims.opening_real_entry(key.as_str()) {
            return LinkDestination {
                name: entry.name.clone(),
                is_journal: entry.kind == PageKind::Journal,
            };
        }
        let fallback_day = name
            .bytes()
            .any(|b| b.is_ascii_digit())
            .then(|| self.claims.format().parse_stem(name))
            .flatten();
        if let Some(day) = fallback_day {
            let title = self.claims.format().title(day);
            let title_key = page_key(&title);
            let journals = self
                .claims
                .physical
                .bucket_by_key(title_key.as_str(), PageKind::Journal);
            if !journals.is_empty()
                && self
                    .claims
                    .opening_real_entry(title_key.as_str())
                    .is_some_and(|e| e.kind == PageKind::Journal)
            {
                return LinkDestination {
                    name: journals[0].name.clone(),
                    is_journal: true,
                };
            }
            if let Some(owner) = self.alias_link_destination(key.as_str(), Some(day)) {
                return owner;
            }
            let masked = self.claims.opening_real_entry(title_key.as_str()).is_some();
            return LinkDestination {
                name: if masked { name.to_owned() } else { title },
                is_journal: true,
            };
        }
        let pages = self
            .claims
            .physical
            .bucket_by_key(key.as_str(), PageKind::Page);
        if !pages.is_empty() {
            return LinkDestination {
                name: pages[0].name.clone(),
                is_journal: false,
            };
        }
        self.alias_link_destination(key.as_str(), None)
            .unwrap_or_else(|| LinkDestination {
                name: name.to_owned(),
                is_journal: false,
            })
    }

    fn alias_link_destination(
        &self,
        key: &str,
        day: Option<JournalDate>,
    ) -> Option<LinkDestination> {
        let owner_id = self
            .claims
            .alias_declarers_raw(key, day)
            .into_iter()
            .next()?;
        let entry = self.entry_for_owner(&owner_id)?;
        Some(LinkDestination {
            name: entry.name.clone(),
            is_journal: entry.kind == PageKind::Journal,
        })
    }

    fn entry_for_owner(&self, id: &PageId) -> Option<&'g PageEntry> {
        match self.indexed {
            Some(rows) => rows.by_file(id).or_else(|| self.claims.claimant_by_id(id)),
            None => self.claims.claimant_by_id(id),
        }
    }

    /// Construct a sealed inventory [`Row`] for `subject` (without link/tree enrichment).
    pub fn row(&self, subject: Subject<'g>) -> Row<'g> {
        self.build_row(subject, false)
    }

    /// Construct a full inventory [`Row`] with its link redirect and namespace
    /// tree parent candidate computed by the owner.
    pub fn full_row(&self, subject: Subject<'g>) -> Row<'g> {
        self.build_row(subject, true)
    }

    fn build_row(&self, subject: Subject<'g>, enrich: bool) -> Row<'g> {
        let mut row = match subject {
            Subject::Physical(entry) => {
                let choice = self
                    .claimed_choice(std::slice::from_ref(entry))
                    .unwrap_or(Choice::Unavailable);
                let day = entry.date_key.and_then(|d| Day::from_ordinal(d).ok());
                let target = Target::from_claims_choice(
                    self.claims,
                    choice,
                    day,
                    entry.kind == PageKind::Journal,
                );
                ListingRow {
                    name: entry.name.clone(),
                    target,
                    is_journal: entry.kind == PageKind::Journal,
                    day,
                    link: None,
                    namespace_parent: false,
                    parent: None,
                    namespace_day: false,
                    not_namespace: entry.name.contains('/') && !is_namespace_name(&entry.name),
                    namespace_excluded: false,
                }
            }
            Subject::ClaimedSpelling { spelling, entry } => {
                let mut claimants = self
                    .claims
                    .physical
                    .both_buckets(&self.claims.config.journals_dir, &entry.name);
                let owner = claimants.first().unwrap_or(entry);
                let is_journal = owner.kind == PageKind::Journal;
                let day = owner.date_key.and_then(|d| Day::from_ordinal(d).ok());
                claimants.retain(|c| c.rel_path.is_some());
                let choice = self
                    .claimed_choice(&claimants)
                    .unwrap_or(Choice::Unavailable);
                let target = Target::from_claims_choice(self.claims, choice, day, is_journal);
                ListingRow {
                    name: spelling.to_owned(),
                    target,
                    is_journal,
                    day,
                    link: None,
                    namespace_parent: false,
                    parent: None,
                    namespace_day: false,
                    not_namespace: spelling.contains('/') && !is_namespace_name(spelling),
                    namespace_excluded: false,
                }
            }
            Subject::DeclaredAlias { spelling, day } => {
                let key = page_key(spelling);
                let parsed_day = day.or_else(|| {
                    spelling
                        .bytes()
                        .any(|b| b.is_ascii_digit())
                        .then(|| self.claims.format().parse_stem(spelling))
                        .flatten()
                        .map(Day::from_date)
                });
                let owners = self
                    .claims
                    .alias_declarers_raw(key.as_str(), parsed_day.map(Day::date));
                let choice = if owners.is_empty() {
                    Choice::Unavailable
                } else {
                    Choice::Alias { owners }
                };
                let target = Target::from_claims_choice(
                    self.claims,
                    choice,
                    parsed_day,
                    parsed_day.is_some(),
                );
                ListingRow {
                    name: spelling.to_owned(),
                    target,
                    is_journal: parsed_day.is_some(),
                    day: parsed_day,
                    link: None,
                    namespace_parent: false,
                    parent: None,
                    namespace_day: false,
                    not_namespace: spelling.contains('/') && !is_namespace_name(spelling),
                    namespace_excluded: true,
                }
            }
            Subject::Fileless {
                spelling,
                namespace_parent,
            } => {
                let parsed_day = spelling
                    .bytes()
                    .any(|b| b.is_ascii_digit())
                    .then(|| self.claims.format().parse_stem(spelling))
                    .flatten()
                    .map(Day::from_date);
                let (display_name, opening_name) = match parsed_day {
                    Some(d) => {
                        let title = self.claims.format().title(d.date());
                        let title_key = page_key(&title);
                        let masked = self
                            .claims
                            .opening_real_entry(title_key.as_str())
                            .is_some_and(|e| e.kind != PageKind::Journal);
                        (title, masked.then(|| spelling.to_owned()))
                    }
                    None => (spelling.to_owned(), None),
                };
                let resolve_name = opening_name.as_deref().unwrap_or(&display_name);
                let addr = if parsed_day.is_some() {
                    crate::identity::persisted_journal(resolve_name)
                } else {
                    crate::identity::persisted_page(resolve_name)
                };
                let target = self.resolve(&addr);
                let namespace_excluded = target.is_alias();
                let link = opening_name.map(|name| LinkDestination {
                    name,
                    is_journal: true,
                });
                ListingRow {
                    not_namespace: display_name.contains('/') && !is_namespace_name(&display_name),
                    name: display_name,
                    target,
                    is_journal: parsed_day.is_some(),
                    day: parsed_day,
                    link,
                    namespace_parent,
                    parent: None,
                    namespace_day: false,
                    namespace_excluded,
                }
            }
            Subject::ReferencedDay(day) => {
                let name = self.claims.format().title(day.date());
                let target = self.resolve(&crate::identity::persisted_journal(&name));
                let namespace_excluded = target.is_alias();
                ListingRow {
                    not_namespace: name.contains('/') && !is_namespace_name(&name),
                    name,
                    target,
                    is_journal: true,
                    day: Some(day),
                    link: None,
                    namespace_parent: false,
                    parent: None,
                    namespace_day: false,
                    namespace_excluded,
                }
            }
        };

        if enrich {
            self.apply_link(&mut row);
            self.apply_tree_place(&mut row);
        }
        Row(row)
    }

    fn apply_link(&self, row: &mut ListingRow<'g>) {
        if row.target.is_existing() && !row.name.bytes().any(|byte| byte.is_ascii_digit()) {
            return;
        }
        let alias = if row.target.is_alias() {
            row.target
                .file()
                .and_then(|id| self.entry_for_owner(id))
                .map(|entry| LinkDestination {
                    name: entry.name.clone(),
                    is_journal: entry.kind == PageKind::Journal,
                })
        } else {
            None
        };
        let link = row
            .link
            .take()
            .or(alias)
            .unwrap_or_else(|| self.link_destination(&row.name));
        if link.is_journal != row.is_journal || link.name != row.name {
            row.link = Some(link);
        }
    }

    fn apply_tree_place(&self, row: &mut ListingRow<'g>) {
        let own = page_key(&row.name);
        let mut prefixes = ancestors(&row.name)
            .map(|p| (p, page_key(p)))
            .filter(|(_, k)| !k.is_empty())
            .peekable();
        row.namespace_day = row.is_journal && prefixes.peek().is_some();
        row.parent = prefixes
            .filter(|(_, k)| *k != own)
            .last()
            .and_then(|(prefix, key)| {
                let target = self
                    .claims
                    .opening_real_entry(key.as_str())
                    .map(|parent| LinkDestination {
                        name: parent.name.clone(),
                        is_journal: parent.kind == PageKind::Journal,
                    })
                    .unwrap_or_else(|| {
                        let day = prefix
                            .bytes()
                            .any(|b| b.is_ascii_digit())
                            .then(|| self.claims.format().parse_stem(prefix))
                            .flatten();
                        LinkDestination {
                            name: day.map_or_else(
                                || prefix.to_owned(),
                                |d| self.claims.format().title(d),
                            ),
                            is_journal: day.is_some(),
                        }
                    });
                let tkey = page_key(&target.name);
                let parts = |k: &str| k.split('/').count();
                let itself = target.is_journal == row.is_journal && tkey == own;
                (!itself && parts(tkey.as_str()) < parts(own.as_str())).then_some(target)
            });
    }

    /// Resolve a typed write/read operation to a sealed [`Destination`] or
    /// typed [`Refusal`].
    pub fn destination(&self, op: &Operation<'_>) -> Result<Destination, Refusal> {
        match *op {
            Operation::CreateWritten { text } => {
                let target = self.resolve(&crate::identity::written(text));
                Ok(self.target_to_destination(target))
            }
            Operation::CreateNamed { name } => {
                let mut target = self.resolve(&crate::identity::persisted_page(name));
                if target.is_absent() && self.claims.format().absent_link_is_journal(name) {
                    target = self.resolve(&crate::identity::persisted_journal(name));
                }
                Ok(self.target_to_destination(target))
            }
            Operation::NamedCapture { name } => {
                let target = self.resolve(&crate::identity::persisted_page(name));
                Ok(self.target_to_destination(target))
            }
            Operation::GeneratedGuide { title } => {
                let target = self.resolve(&crate::identity::generated_guide(title));
                if target.is_existing() {
                    Ok(self.target_to_destination(target))
                } else {
                    Ok(Destination(Selection::Proposed(propose(
                        self.claims.config(),
                        self.claims.format(),
                        ProposalOp::Guide(title),
                    ))))
                }
            }
            Operation::GeneratedPdf { name } => {
                let target = self.resolve(&crate::identity::generated_pdf(name));
                Ok(self.target_to_destination(target))
            }
            Operation::Rescue { name, format } => {
                let target = self.resolve(&crate::identity::persisted_page(name));
                if let Some(id) = target.claimant() {
                    return Err(Refusal::AlreadyExists(id.clone()));
                }
                Ok(Destination(Selection::Proposed(propose(
                    self.claims.config(),
                    self.claims.format(),
                    ProposalOp::Rescue { name, format },
                ))))
            }
            Operation::RenameSource {
                name,
                expected_path,
            } => {
                let mut target = self.resolve(&crate::identity::persisted_page(name));
                if target.is_absent() {
                    target = self.resolve(&crate::identity::persisted_journal(name));
                }
                let ids = target.all_claimants();
                validate_rewrite_claimants(&ids, expected_path)?;
                match ids.into_iter().next() {
                    Some(id) => Ok(Destination(Selection::Existing {
                        id,
                        others: Vec::new(),
                        day: target.opened_day().or(target.day()),
                        kind: target.opened_kind().unwrap_or(PageKind::Page),
                        title: target.opened_title().map(str::to_owned),
                    })),
                    None => Ok(Destination(Selection::AbsentNoop)),
                }
            }
            Operation::CliWrite { name } => {
                let mut target = self.resolve(&crate::identity::persisted_page(name));
                if target.is_absent() {
                    target = self.resolve(&crate::identity::persisted_journal(name));
                }
                if target.is_absent() {
                    return Err(Refusal::NotFound);
                }
                self.single_owner_destination(target)
            }
            Operation::CliRead { name } => {
                let target = self.resolve(&crate::identity::persisted_page(name));
                if target.is_existing() {
                    return Ok(self.target_to_destination(target));
                }
                if target.is_alias() {
                    let owners = target.alias_owners();
                    if owners.len() > 1 {
                        return Err(Refusal::AmbiguousAliases(owners.to_vec()));
                    }
                    return Ok(self.target_to_destination(target));
                }
                let jtarget = self.resolve(&crate::identity::persisted_journal(name));
                if jtarget.is_existing() {
                    return Ok(self.target_to_destination(jtarget));
                }
                Err(Refusal::NotFound)
            }
            Operation::CliJournalWrite { day } => {
                let target = self.resolve(&crate::identity::day(day));
                if target.is_existing() && !target.alternates().is_empty() {
                    return Err(Refusal::AmbiguousClaimants(target.all_claimants()));
                }
                Ok(self.target_to_destination(target))
            }
            Operation::SearchScopePage { name } | Operation::OsHandoffPage { name } => {
                let target = self.resolve(&crate::identity::persisted_page(name));
                Ok(self.target_to_destination(target))
            }
            Operation::SearchScopeJournal { name } | Operation::OsHandoffJournal { name } => {
                let target = self.resolve(&crate::identity::persisted_journal(name));
                Ok(self.target_to_destination(target))
            }
        }
    }

    /// Unified named deletion decision for both Window and CLI (`K01`: 2 -> 1).
    pub fn deletion(&self, op: &Deletion<'_>) -> Result<Destination, Refusal> {
        match *op {
            Deletion::ConfirmedPage {
                name,
                expected_path,
            } => self.confirmed_deletion(&crate::identity::persisted_page(name), expected_path),
            Deletion::ConfirmedJournal {
                name,
                expected_path,
            } => self.confirmed_deletion(&crate::identity::persisted_journal(name), expected_path),
            Deletion::CliNamed { name } => {
                let dest = self.destination(&Operation::RenameSource {
                    name,
                    expected_path: None,
                })?;
                if dest.is_absent_noop() {
                    Err(Refusal::NotFound)
                } else {
                    Ok(dest)
                }
            }
        }
    }

    fn confirmed_deletion(
        &self,
        address: &Address<'_>,
        expected_path: Option<&str>,
    ) -> Result<Destination, Refusal> {
        let target = self.resolve(address);
        let expected_path = expected_path.filter(|path| !path.trim().is_empty());
        let existing_path = expected_path.filter(|_| target.is_existing());
        let ids = target.all_claimants();
        validate_rewrite_claimants(&ids, existing_path)?;
        match ids.into_iter().next() {
            Some(id) => {
                if expected_path.is_none() {
                    return Err(Refusal::StaleExpectedPath {
                        expected: None,
                        actual: Some(id),
                    });
                }
                Ok(Destination(Selection::Existing {
                    id,
                    others: Vec::new(),
                    day: target.opened_day().or(target.day()),
                    kind: target.opened_kind().unwrap_or(PageKind::Page),
                    title: target.opened_title().map(str::to_owned),
                }))
            }
            None => Ok(Destination(Selection::AbsentNoop)),
        }
    }

    fn single_owner_destination(&self, target: Target<'g>) -> Result<Destination, Refusal> {
        if target.is_existing() && !target.alternates().is_empty() {
            return Err(Refusal::AmbiguousClaimants(target.all_claimants()));
        }
        if target.is_alias() && target.alias_owners().len() > 1 {
            return Err(Refusal::AmbiguousAliases(target.alias_owners().to_vec()));
        }
        Ok(self.target_to_destination(target))
    }

    fn target_to_destination(&self, target: Target<'g>) -> Destination {
        let day = target.opened_day().or(target.day());
        let kind = target
            .opened_kind()
            .unwrap_or_else(|| PageKind::from_journal(day.is_some()));
        let title = target.opened_title().map(str::to_owned);
        match target.choice {
            Choice::Existing { id, others, .. } => Destination(Selection::Existing {
                id,
                others,
                day,
                kind,
                title,
            }),
            Choice::Alias { owners } => Destination(Selection::Alias {
                owners,
                day,
                kind,
                title,
            }),
            Choice::Absent { proposal } => Destination(Selection::Proposed(proposal)),
            Choice::Unavailable => Destination(Selection::AbsentNoop),
        }
    }
}

fn validate_rewrite_claimants(ids: &[PageId], expected_path: Option<&str>) -> Result<(), Refusal> {
    if ids.len() > 1 {
        return Err(Refusal::AmbiguousClaimants(ids.to_vec()));
    }
    if let (Some(expected), Some(actual)) = (expected_path, ids.first()) {
        if expected != actual.as_str() {
            return Err(Refusal::StaleExpectedPath {
                expected: Some(PageId::from(expected)),
                actual: Some(actual.clone()),
            });
        }
    }
    Ok(())
}

/// Provisional answer returned by [`Listing::probe`] during cold startup or
/// after a failed initial parse. Cannot answer alias absence or authorize creation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provisional<'g> {
    file: Option<PageId>,
    asks_journal: bool,
    inconclusive: bool,
    _lifetime: PhantomData<&'g ()>,
}

impl<'g> Provisional<'g> {
    /// Physical file discovered for the request, if any.
    pub fn file(&self) -> Option<&PageId> {
        self.file.as_ref()
    }

    /// Whether the request asks a journal.
    pub fn asks_journal(&self) -> bool {
        self.asks_journal
    }

    /// Whether config shifted across discovery so the probe could not settle
    /// coherently (caller should retry or wait for Ready).
    pub fn is_inconclusive(&self) -> bool {
        self.inconclusive
    }
}

/// Cold discovery listing resolver (replaces `Inventory::Listing`, `opening_file`,
/// `Store::page_named_from_files`, and `link_target_may_exist`).
pub struct Listing<'g> {
    format: &'g JournalFormat,
    config: &'g dyn Fn() -> Arc<Config>,
    discover: &'g dyn Fn(&str, PageKind) -> Vec<PageEntry>,
}

impl<'g> Listing<'g> {
    /// Construct a listing probe over live discovery callbacks.
    pub fn new(
        format: &'g JournalFormat,
        config: &'g dyn Fn() -> Arc<Config>,
        discover: &'g dyn Fn(&str, PageKind) -> Vec<PageEntry>,
    ) -> Self {
        Self {
            format,
            config,
            discover,
        }
    }

    /// Probe cold physical discoveries using the exact same claimant order as
    /// [`Inventory::resolve`], verifying config coherence across discovery.
    pub fn probe(&self, request: &Address<'_>) -> Provisional<'g> {
        #[cfg(feature = "test-faults")]
        if matches!(request.0, Origin::Written(_)) {
            tine_base::cost_counters::written_name_request();
        }
        if let Origin::File(id) = request.0 {
            return Provisional {
                file: Some(id.clone()),
                asks_journal: false,
                inconclusive: false,
                _lifetime: PhantomData,
            };
        }
        let (lookup, asks_journal) = match request.0 {
            Origin::Day(day) => (
                ClaimLookup {
                    name: self.format.title(day.date()).into(),
                    kind: Some(PageKind::Journal),
                    day: Some(day.ordinal()),
                },
                true,
            ),
            Origin::JournalArg { arg, today } => {
                let Ok(day) = crate::identity::read_journal_argument(arg, self.format, today)
                else {
                    return Provisional {
                        file: None,
                        asks_journal: true,
                        inconclusive: false,
                        _lifetime: PhantomData,
                    };
                };
                (
                    ClaimLookup {
                        name: self.format.title(day.date()).into(),
                        kind: Some(PageKind::Journal),
                        day: Some(day.ordinal()),
                    },
                    true,
                )
            }
            _ => match named_lookup(self.format, request) {
                Some((lookup, _, asks_journal)) => (lookup, asks_journal),
                None => {
                    return Provisional {
                        file: None,
                        asks_journal: false,
                        inconclusive: true,
                        _lifetime: PhantomData,
                    };
                }
            },
        };
        for _attempt in 0..2 {
            let before = (self.config)();
            let both = || {
                let mut entries = (self.discover)(&lookup.name, PageKind::Page);
                entries.extend((self.discover)(&lookup.name, PageKind::Journal));
                entries.sort_by(|a, b| {
                    crate::identity::compare_page_claimants(&before.journals_dir, a, b)
                });
                entries
            };
            let entries = match (lookup.day, lookup.kind) {
                (Some(_), _) => select_claimants_from(&lookup, both, Vec::new),
                (None, Some(kind)) => {
                    select_claimants_from(&lookup, || (self.discover)(&lookup.name, kind), both)
                }
                (None, None) => select_claimants_from(&lookup, both, Vec::new),
            };
            let after = (self.config)();
            if before.journals_dir != after.journals_dir
                || before.journal_file_name_format != after.journal_file_name_format
                || before.journal_page_title_format != after.journal_page_title_format
            {
                continue;
            }
            let file = rank_owner(&after.journals_dir, &entries, &[]).cloned();
            return Provisional {
                file,
                asks_journal,
                inconclusive: false,
                _lifetime: PhantomData,
            };
        }
        Provisional {
            file: None,
            asks_journal,
            inconclusive: true,
            _lifetime: PhantomData,
        }
    }

    /// Check whether a single discovered `entry` matches a written page name
    /// (for closed-graph prefiltering; replaces `LINK-PREFILTER`).
    pub fn entry_matches_written(format: &JournalFormat, name: &str, entry: &PageEntry) -> bool {
        crate::claims::matches_page_claim(format, name, entry)
    }
}

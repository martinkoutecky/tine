//! Graph selection, rows, proposals, destinations, vacancy, cold listings, and
//! restricted publication answers.
//!
//! All choice enums and fields stay private so only [`Inventory`] and
//! [`Listing`] can construct [`Target`], [`Row`], [`Proposal`], and
//! [`Provisional`].
use crate::claims::{day_lookup, named_lookup, ClaimLookup, Claims};
use crate::identity::{
    ancestors, compare_page_claimants, encode_page_name, Address, Day, Invalid, Origin, PageEntry,
    PageId, PageKind,
};
use crate::name_claims::{rank_owner, select_claimants_from, FoldedKey};
use crate::name_publication::{NameDestination, ResolvedWire};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;
use tine_base::format::Format;
use tine_base::key_fold::{key_boundary, page_key, PageKey};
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
pub struct Proposal {
    path: PageId,
    leaf: String,
    name: String,
    kind: PageKind,
    day: Option<Day>,
}

impl Proposal {
    /// Graph-relative proposed path (e.g. `pages/Foo.md` or `journals/2026_11_02.md`).
    pub fn path(&self) -> &PageId {
        &self.path
    }

    /// Consume this proposal and return its graph-relative path.
    pub fn into_path(self) -> PageId {
        self.path
    }

    /// Encoded filename leaf (e.g. `Foo.md`), without directory prefix.
    pub fn leaf(&self) -> &str {
        &self.leaf
    }

    /// Proposed display name or journal title.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Proposed page kind.
    pub fn kind(&self) -> PageKind {
        self.kind
    }

    /// Calendar day if this proposal is for a journal day.
    pub fn day(&self) -> Option<Day> {
        self.day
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
            let rel = parent.map_or_else(|| leaf.clone(), |dir| format!("{dir}/{leaf}"));
            Proposal {
                path: PageId::from(rel),
                leaf,
                name: name.to_owned(),
                kind: PageKind::Page,
                day: None,
            }
        }
        ProposalOp::UndatedJournal(name) => propose_undated_journal(config, name),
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
    Proposal {
        path: PageId::from(format!("{}/{leaf}", config.pages_dir)),
        leaf,
        name: name.to_owned(),
        kind: PageKind::Page,
        day: None,
    }
}

fn propose_day(config: &Config, format: &JournalFormat, day: Day) -> Proposal {
    let date = day.date();
    let mut proposal = propose_undated_journal(config, &format.file_stem(date));
    proposal.name = format.title(date);
    proposal.day = Some(day);
    proposal
}

fn propose_undated_journal(config: &Config, stem: &str) -> Proposal {
    let leaf = format!("{stem}.{}", config.preferred_format.ext());
    Proposal {
        path: PageId::from(format!("{}/{leaf}", config.journals_dir)),
        leaf,
        name: stem.to_owned(),
        kind: PageKind::Journal,
        day: None,
    }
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

/// Sealed resolution answer produced only by [`Inventory`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target<'g> {
    choice: Choice<'g>,
    day: Option<Day>,
    asks_journal: bool,
    diagnostic: Option<String>,
}

/// Optional borrowed [`PageEntry`] ignored in equality so borrowed and owned
/// [`Target`] values compare equal by resolved identity.
#[derive(Clone, Copy, Debug)]
struct BorrowedEntry<'g>(Option<&'g PageEntry>);

impl PartialEq for BorrowedEntry<'_> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for BorrowedEntry<'_> {}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Choice<'g> {
    Existing {
        id: Cow<'g, PageId>,
        others: Vec<PageId>,
        entry: BorrowedEntry<'g>,
    },
    Alias {
        owners: Vec<PageId>,
    },
    Absent {
        proposal: Proposal,
    },
    Unavailable,
}

impl<'g> Target<'g> {
    fn of(choice: Choice<'g>, day: Option<Day>, asks_journal: bool) -> Self {
        Self {
            choice,
            day,
            asks_journal,
            diagnostic: None,
        }
    }

    /// The file this answer opens: winning claimant, else first alias owner,
    /// else `None` when absent or unavailable. O(1).
    pub fn file(&self) -> Option<&PageId> {
        match &self.choice {
            Choice::Existing { id, .. } => Some(id.as_ref()),
            Choice::Alias { owners } => owners.first(),
            Choice::Absent { .. } | Choice::Unavailable => None,
        }
    }

    /// Winning physical claimant only (`None` for aliases and absences).
    pub fn claimant(&self) -> Option<&PageId> {
        match &self.choice {
            Choice::Existing { id, .. } => Some(id.as_ref()),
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
                out.push(id.as_ref().clone());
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

    /// Calendar day parsed from the request (or requested directly), if any.
    pub fn day(&self) -> Option<Day> {
        self.day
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
            Choice::Existing { entry, .. } => entry.0,
            _ => None,
        }
    }

    /// Physical entry for the opened file (borrowed directly, else looked up in `claims`).
    pub(crate) fn opened_entry<'a>(&'a self, claims: &'a Claims) -> Option<&'a PageEntry> {
        self.entry()
            .or_else(|| self.file().and_then(|id| claims.claimant_by_id(id)))
    }

    /// Detach the `'g` lifetime for storage in owned inventory rows while
    /// keeping the sealed `Target` type.
    pub fn into_owned(self) -> Target<'static> {
        let choice = match self.choice {
            Choice::Existing { id, others, .. } => Choice::Existing {
                id: Cow::Owned(id.into_owned()),
                others,
                entry: BorrowedEntry(None),
            },
            Choice::Alias { owners } => Choice::Alias { owners },
            Choice::Absent { proposal } => Choice::Absent { proposal },
            Choice::Unavailable => Choice::Unavailable,
        };
        Target { choice, ..self }
    }

    pub(crate) fn to_wire_in(&self, claims: &Claims) -> ResolvedWire {
        let destination = || {
            let path = self.file()?;
            let entry = self.opened_entry(claims)?;
            let extra = claims.unreadable_reason(path.as_str()).map(str::to_owned);
            Some(NameDestination {
                path: path.clone(),
                title: entry.name.clone(),
                kind: entry.kind,
                day: entry.date_key,
                diagnostic: self.diagnostic.clone().or(extra),
            })
        };
        let day = self.day.map(Day::ordinal);
        match &self.choice {
            Choice::Existing { id, others, .. } => ResolvedWire::Existing {
                id: id.as_ref().clone(),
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
    /// One exact physical file whose target is its subject resolution (`InventoryScope::File`).
    FileEntry(&'g PageEntry),
    /// A claimed spelling belonging to `entry`'s bucket (`All`, `FilesAtOrUnder`,
    /// `JournalFilesBefore`, `JournalFile`).
    ClaimedSpelling {
        spelling: &'g str,
        entry: &'g PageEntry,
    },
    /// A persisted page or journal name resolved directly (`AliasGroup`, `FilelessUnder`, `AliasesOf`).
    Named(&'g str),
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

/// Sealed inventory row produced only by [`Inventory::row`] / [`Inventory::full_row`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row<'g> {
    /// Decoded file name, alias, or referenced name.
    pub name: String,
    /// Sealed current claimant, alias declarers, or proposed identity.
    pub target: Target<'g>,
    /// Whether this entry represents a journal.
    pub is_journal: bool,
    /// Parsed journal day, if any.
    pub day: Option<Day>,
    /// What a `[[name]]` link opens, only when it differs from this entry's own `(name, kind)`.
    pub link: Option<LinkDestination>,
    /// Listed only because a listed name lies under it.
    pub namespace_parent: bool,
    /// The namespace tree parent candidate as an entity target.
    pub parent: Option<LinkDestination>,
    /// A day whose title has a nonempty namespace prefix.
    pub namespace_day: bool,
    _sealed: (),
}

impl<'g> Row<'g> {
    fn new(name: String, target: Target<'g>, is_journal: bool, day: Option<Day>) -> Self {
        Self {
            name,
            target,
            is_journal,
            day,
            link: None,
            namespace_parent: false,
            parent: None,
            namespace_day: false,
            _sealed: (),
        }
    }

    pub fn into_owned(self) -> Row<'static> {
        Row {
            target: self.target.into_owned(),
            ..self
        }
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
        Self {
            by_key: entries.into_iter().map(|(k, p, s)| (k, (p, s))).collect(),
        }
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
    /// Generated bundled Guide copy: page-first, stem-first; proposes Markdown.
    GeneratedGuide { title: &'a str },
    /// Stray rescue to ordinary page: checks unclaimed page, proposes `format`.
    Rescue { name: &'a str, format: Format },
    /// Rename source lookup (preflight): page-first with journal retry on absent;
    /// refuses duplicate files, ignores aliases.
    RenameSource {
        name: &'a str,
        expected_path: Option<&'a str>,
    },
    /// CLI write-page lookup (must exist): page-first, journal retry on absent;
    /// refuses ambiguous files or aliases, returns `NotFound` when absent.
    CliWrite { name: &'a str },
    /// CLI write-or-create page lookup: page-first, journal retry when absent and
    /// spelled as a day; refuses ambiguous files or aliases, proposes on absent.
    CliWriteOrCreate { name: &'a str },
    /// CLI read-page lookup: page-first, journal retry on absent;
    /// refuses ambiguous aliases (returns first claimant on duplicate files).
    CliRead { name: &'a str },
    /// CLI journal day write lookup: refuses ambiguous claimants for `day`.
    CliJournalWrite { day: Day },
}

/// Deletion operands for [`Inventory::deletion`].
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
        let join = |ids: &[PageId]| {
            ids.iter()
                .map(PageId::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self {
            Self::AmbiguousClaimants(files) => {
                write!(f, "multiple files claim this name ({})", join(files))
            }
            Self::AmbiguousAliases(owners) => {
                write!(f, "multiple pages declare this alias ({})", join(owners))
            }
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
pub use inventory::{validate_claimants, Inventory, Listing, Provisional};

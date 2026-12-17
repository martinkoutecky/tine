//! Page and file identity: calendar days ([`Day`]), typed addresses ([`Address`]),
//! parsed identities ([`Identity`]), PDF highlight names ([`HighlightName`]),
//! namespace ancestors ([`ancestors`]), alternate-extension collision paths
//! ([`collision_paths`]), graph-relative file/page identities ([`FileId`],
//! [`PageId`]), a page-list entry ([`PageEntry`]), the opening claimant order
//! ([`compare_page_claimants`]) and the page-name file-stem codec
//! ([`encode_page_name`], [`decode_page_name`]).
use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;
use std::path::PathBuf;
use tine_base::format::Format;
use tine_base::key_fold::{key_boundary, page_key, PageKey};
use tine_config::date::{JournalDate, JournalFormat};
use tine_text::page_filename;

/// A validated calendar day encoded as a `yyyymmdd` ordinal.
///
/// Construct via [`Day::from_date`] or validate at a command/record boundary
/// with [`Day::from_ordinal`]. Serializes as a plain integer; deserialization
/// validates calendar date rules. Keep cursor bounds separate from actual days.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Day(i64);

impl Day {
    /// Construct a `Day` from a validated [`JournalDate`].
    pub fn from_date(date: JournalDate) -> Self {
        Self(date.ordinal_key())
    }

    /// Decode and validate a `yyyymmdd` ordinal at a command or record boundary.
    pub fn from_ordinal(ordinal: i64) -> Result<Self, Invalid> {
        JournalDate::try_from_ordinal(ordinal)
            .map(Self::from_date)
            .ok_or_else(|| Invalid::new(format!("invalid journal day ordinal `{ordinal}`")))
    }

    /// Today's local calendar day.
    pub fn today() -> Self {
        Self::from_date(JournalDate::today())
    }

    /// The `yyyymmdd` integer representation for wire, cursor and index storage.
    pub fn ordinal(self) -> i64 {
        self.0
    }

    /// The corresponding calendar [`JournalDate`].
    pub fn date(self) -> JournalDate {
        JournalDate::from_ordinal(self.0)
    }
}

impl<'de> Deserialize<'de> for Day {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let ordinal = i64::deserialize(deserializer)?;
        Self::from_ordinal(ordinal).map_err(serde::de::Error::custom)
    }
}

/// Invalid input to an identity decoder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invalid {
    message: String,
}

impl Invalid {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// Diagnostic description of why the input was rejected.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Invalid {}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Page(PageKey),
    Day(Day),
}

/// Semantic identity decoded by [`read`]: either a folded ordinary page key or
/// a calendar [`Day`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Identity(Key);

impl Identity {
    pub(crate) fn page(key: PageKey) -> Self {
        Self(Key::Page(key))
    }

    pub(crate) fn day_key(day: Day) -> Self {
        Self(Key::Day(day))
    }

    /// The folded page key when this identity is an ordinary page.
    pub fn page_key(&self) -> Option<&PageKey> {
        match &self.0 {
            Key::Page(key) => Some(key),
            Key::Day(_) => None,
        }
    }

    /// The calendar day when this identity is a journal day.
    pub fn day(&self) -> Option<Day> {
        match &self.0 {
            Key::Day(day) => Some(*day),
            Key::Page(_) => None,
        }
    }

    /// Whether this identity denotes a calendar day.
    pub fn is_day(&self) -> bool {
        matches!(self.0, Key::Day(_))
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Origin<'a> {
    Written(&'a str),
    Day(Day),
    File(&'a PageId),
    ListedSubject(&'a PageEntry),
    PersistedPage(&'a str),
    PersistedJournal(&'a str),
    StoredShareLabel(&'a str),
    GeneratedGuide(&'a str),
    GeneratedPdf(&'a str),
    CliHandle(&'a str),
    JournalArg { arg: Option<&'a str>, today: Day },
}

/// Narrowly constructed address carrying how the input arose.
///
/// The inner origin enum is private: callers choose the constructor matching
/// their boundary, never a generic `(name, kind)` lookup switch.
#[derive(Clone, Copy, Debug)]
pub struct Address<'a>(pub(crate) Origin<'a>);

/// Text a person wrote (a link, a tag, a copied address): title-first date
/// reading on its key boundary, else ordinary page.
pub fn written(text: &str) -> Address<'_> {
    Address(Origin::Written(text))
}

/// An exact calendar day: physical day selection bypassing aliases.
pub fn day(selected: Day) -> Address<'static> {
    Address(Origin::Day(selected))
}

/// An exact physical page file identity.
pub fn file(id: &PageId) -> Address<'_> {
    Address(Origin::File(id))
}

/// A listed discovery/inventory subject carrying its own entry facts.
pub fn subject(entry: &PageEntry) -> Address<'_> {
    Address(Origin::ListedSubject(entry))
}

/// A typed page operand decoded from a persisted route, scope or command.
pub fn persisted_page(name: &str) -> Address<'_> {
    Address(Origin::PersistedPage(name))
}

/// A typed journal operand decoded from a persisted route, scope or command.
pub fn persisted_journal(name: &str) -> Address<'_> {
    Address(Origin::PersistedJournal(name))
}

/// A legacy label-only stored share inbox journal operand.
pub fn stored_share_label(label: &str) -> Address<'_> {
    Address(Origin::StoredShareLabel(label))
}

/// A generated bundled Guide page title.
pub fn generated_guide(title: &str) -> Address<'_> {
    Address(Origin::GeneratedGuide(title))
}

/// A generated PDF annotation page name.
pub fn generated_pdf(name: &str) -> Address<'_> {
    Address(Origin::GeneratedPdf(name))
}

/// A CLI block-handle page operand (`PAGE/POS~FP`). Rejects blank page text.
pub fn cli_handle(page: &str) -> Address<'_> {
    Address(Origin::CliHandle(page))
}

/// Query/filter facet spelling: trimmed non-empty display text paired with its
/// folded [`PageKey`].
pub fn facet(name: &str) -> Option<(&str, PageKey)> {
    let trimmed = name.trim();
    (!trimmed.is_empty()).then(|| (trimmed, page_key(trimmed)))
}

/// A CLI journal date argument: trimmed `"today"` / `None` -> `today`, else
/// `YYYY-MM-DD`/`YYYY_MM_DD` before the configured stem parser.
pub fn journal_argument(arg: Option<&str>, today: Day) -> Address<'_> {
    Address(Origin::JournalArg { arg, today })
}

/// Decode an [`Address`] under `fmt` into its semantic [`Identity`].
pub fn read(input: &Address<'_>, fmt: &JournalFormat) -> Result<Identity, Invalid> {
    match input.0 {
        Origin::Written(text) => {
            if let Some(d) = fmt.parse_written(key_boundary(text)) {
                Ok(Identity::day_key(Day::from_date(d)))
            } else {
                Ok(Identity::page(page_key(text)))
            }
        }
        Origin::Day(selected) => Ok(Identity::day_key(selected)),
        Origin::File(_) => Err(Invalid::new(
            "exact file address has no standalone semantic identity",
        )),
        Origin::ListedSubject(entry) => {
            if let Some(ord) = entry.date_key {
                Ok(Identity::day_key(Day::from_ordinal(ord)?))
            } else {
                Ok(Identity::page(page_key(&entry.name)))
            }
        }
        Origin::PersistedPage(name)
        | Origin::PersistedJournal(name)
        | Origin::StoredShareLabel(name)
        | Origin::GeneratedGuide(name)
        | Origin::GeneratedPdf(name) => {
            if let Some(d) = fmt.parse_stem(name) {
                Ok(Identity::day_key(Day::from_date(d)))
            } else {
                Ok(Identity::page(page_key(name)))
            }
        }
        Origin::CliHandle(page) => {
            if page.trim().is_empty() {
                return Err(Invalid::new("CLI handle page operand is empty"));
            }
            if let Some(d) = fmt.parse_written(key_boundary(page)) {
                Ok(Identity::day_key(Day::from_date(d)))
            } else {
                Ok(Identity::page(page_key(page)))
            }
        }
        Origin::JournalArg { arg, today } => {
            let trimmed = arg.map_or("today", str::trim);
            if trimmed == "today" {
                return Ok(Identity::day_key(today));
            }
            JournalDate::from_file_stem(trimmed)
                .or_else(|| fmt.parse_stem(trimmed))
                .map(|d| Identity::day_key(Day::from_date(d)))
                .ok_or_else(|| Invalid::new(format!("`{trimmed}` is not a date (use YYYY-MM-DD)")))
        }
    }
}

/// Decode a CLI journal date argument directly to a [`Day`].
pub fn read_journal_argument(
    arg: Option<&str>,
    fmt: &JournalFormat,
    today: Day,
) -> Result<Day, Invalid> {
    let identity = read(&journal_argument(arg, today), fmt)?;
    identity
        .day()
        .ok_or_else(|| Invalid::new("journal argument did not decode to a day"))
}

const HLS_PREFIX: &str = "hls__";

/// PDF highlight annotation page name (`hls__<asset-key>`) and its inverse
/// asset display projection.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct HighlightName(String);

impl HighlightName {
    /// Construct the highlight annotation page name for a sanitized PDF asset key.
    pub fn from_asset(asset: &str) -> Self {
        Self(format!("{HLS_PREFIX}{asset}"))
    }

    /// Recognize an existing highlight annotation page name (`hls__…`).
    pub fn parse(page_name: &str) -> Option<Self> {
        page_name
            .starts_with(HLS_PREFIX)
            .then(|| Self(page_name.to_owned()))
    }

    /// The full page name including the `hls__` prefix.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consume the highlight name into its owned page-name string.
    pub fn into_string(self) -> String {
        self.0
    }

    /// The asset key / display title without the `hls__` prefix.
    pub fn asset(&self) -> &str {
        &self.0[HLS_PREFIX.len()..]
    }
}

impl fmt::Display for HighlightName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// OG `gp-util/url?` (`util.cljs:82`): `name` parses as a WHATWG URL whose
/// origin is not opaque (`"null"`). Cheap for a name without `:` (no parse).
pub fn url_has_origin(name: &str) -> bool {
    name.contains(':') && url::Url::parse(name).is_ok_and(|parsed| parsed.origin().is_tuple())
}

/// Whether `name` is a namespace name (OG `text.cljs namespace-page?`):
/// contains `/`, does not start with `./` or `../`, and is not a URL with an
/// origin.
pub fn is_namespace_name(name: &str) -> bool {
    name.contains('/')
        && !name.starts_with("../")
        && !name.starts_with("./")
        && !url_has_origin(name)
}

/// Proper nonempty slash-delimited prefixes of `name` in ascending length order.
/// Callers supply `is_namespace` (e.g. from [`is_namespace_name`] or a store
/// inventory's `not_namespace` flag) so Wasm callers need not link WHATWG IDNA tables.
pub fn namespace_prefixes(name: &str) -> impl Iterator<Item = &str> {
    name.match_indices('/')
        .map(move |(at, _)| &name[..at])
        .filter(|prefix| !prefix.is_empty())
}

/// Proper nonempty namespace ancestor prefixes of `name` in ascending length
/// order. Empty when `name` is not a namespace name.
pub fn ancestors(name: &str) -> impl Iterator<Item = &str> {
    let eligible = if is_namespace_name(name) { name } else { "" };
    namespace_prefixes(eligible)
}

/// Alternate-extension sibling paths that can obstruct creation of `path`
/// (`.md` <-> `.org`). Host checks disk existence for each returned path.
pub fn collision_paths(path: &PageId) -> impl Iterator<Item = PageId> {
    let raw = path.as_str();
    let alt = if let Some(stem) = raw.strip_suffix(".md") {
        Some(PageId::from(format!("{stem}.org")))
    } else if let Some(stem) = raw.strip_suffix(".org") {
        Some(PageId::from(format!("{stem}.md")))
    } else {
        None
    };
    alt.into_iter()
}

/// Encode a page title as a reversible Windows-safe file stem using the
/// graph's configured Logseq format. Existing file paths are never recoded.
/// Cost O(title bytes); no I/O or failure.
pub fn encode_page_name(name: &str, fmt: tine_config::FileNameFormat) -> String {
    page_filename::encode_page_name(name, fmt == tine_config::FileNameFormat::Legacy)
}

/// Decode a page filename according to the graph's Logseq naming format.
/// Legacy dots become namespace separators before percent decoding.
/// Cost O(stem bytes); malformed percent escapes are preserved.
///
/// The stem `contents` names the page "Contents", as OG names
/// `pages/contents.*` (`graph_parser/extract.cljc get-page-name` at OG
/// 6e7afa8eb; REG-CM-CONTENTS-PAGE-NAME). Display only: the page key is
/// `contents` either way. Intentional differences from OG, both
/// presentation: OG matches only the top of `pages/`, this matches the stem
/// anywhere in the pages area; and OG lets "Contents" win over a `title::`,
/// here a `title::` still names the page (the answer reads the title first),
/// so the key never changes.
pub fn decode_page_name(stem: &str, fmt: tine_config::FileNameFormat) -> String {
    if stem == "contents" {
        return "Contents".to_owned();
    }
    page_filename::decode_page_name(stem, fmt == tine_config::FileNameFormat::Legacy)
}

/// Whether a page file is a journal or an ordinary page.
#[deny(missing_docs)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum PageKind {
    /// Date-based journal page.
    Journal,
    /// Ordinary named page.
    Page,
}

impl PageKind {
    /// `Journal` when `journal`, else `Page`.
    pub fn from_journal(journal: bool) -> Self {
        if journal {
            Self::Journal
        } else {
            Self::Page
        }
    }
}

/// Opaque graph-root-relative file identity, such as `pages/Example.md` or
/// `logseq/config.edn`, including assets whose approved target may be outside
/// the graph root. `Store::file_id` takes an area-relative name and adds its
/// configured area prefix. Constructing one from a string does not
/// validate it; the store revalidates identities when used.
#[deny(missing_docs)]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FileId(String);
impl From<String> for FileId {
    fn from(wire: String) -> Self {
        Self(wire)
    }
}
impl FileId {
    /// Borrow the unvalidated graph-root-relative identity string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Graph-root-relative, slash-separated page file identity, such as
/// `pages/Example.md`. String constructors do not validate it; store calls
/// revalidate before accessing disk. Equality compares the literal path
/// string; it does not canonicalize case or Unicode filesystem aliases.
/// Compare identities, not display names.
#[deny(missing_docs)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PageId(String);
impl From<String> for PageId {
    fn from(wire: String) -> Self {
        Self(wire)
    }
}
impl From<&str> for PageId {
    fn from(wire: &str) -> Self {
        Self::from(wire.to_owned())
    }
}
impl From<PageId> for String {
    fn from(id: PageId) -> Self {
        id.0
    }
}
impl PartialEq<str> for PageId {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}
impl PartialEq<&str> for PageId {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}
impl PartialEq<String> for PageId {
    fn eq(&self, other: &String) -> bool {
        self.0 == *other
    }
}
impl PartialEq<PageId> for String {
    fn eq(&self, other: &PageId) -> bool {
        *self == other.0
    }
}
impl std::fmt::Display for PageId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl std::ops::Deref for PageId {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}
impl AsRef<str> for PageId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}
impl PageId {
    /// Treat this physical page identity as a file identity.
    pub fn file(&self) -> FileId {
        FileId::from(self.0.clone())
    }
    /// Borrow the unvalidated graph-relative identity string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
    /// Whether this identity string is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Byte length of the identity string.
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

/// Page-list entry. A referenced name with no file can be virtual; then
/// `rel_path` is `None` and `path` is empty. Physical twins have separate entries.
#[deny(missing_docs)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PageEntry {
    /// Decoded page name or journal title.
    pub name: String,
    /// Journal or ordinary page.
    pub kind: PageKind,
    /// Sort key `yyyymmdd` for journals; `None` for ordinary pages.
    pub date_key: Option<i64>,
    /// Graph-root-relative slash-separated identity for opening a physical
    /// claimant; `None` for a virtual reference-only name.
    #[serde(rename = "path", default, with = "optional_page_path")]
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub rel_path: Option<PageId>,
    #[serde(skip)]
    /// Local filesystem path from the listing, omitted from serialized values.
    /// Revalidate the `rel_path` through `Store::path_for_os_handoff` before
    /// opening it in another process; this field is not a handoff guarantee.
    pub path: PathBuf,
}

impl PageEntry {
    /// Slash-separated relative path, or an empty string for a virtual entry.
    pub fn rel_path_str(&self) -> &str {
        self.rel_path.as_ref().map_or("", PageId::as_str)
    }

    /// Format of the physical source, if this entry has a file.
    pub fn source_format(&self) -> Option<Format> {
        self.rel_path
            .as_ref()
            .map(|id| Format::from_path(id.as_str().as_ref()))
    }
}

/// The opening claimant order (CM SPEC §2.2; D-20261110-CM CM-ORDER: "file
/// path (unsigned UTF-8 …), with one extra line: a journal wins over an
/// ordinary page"): among the claimants of one identity, a file in the
/// journals directory `journals_dir` (graph-relative, as configured) first,
/// then unsigned UTF-8 graph-relative path bytes. Configured filename/date
/// formats and a file's text do not rank valid, distinct physical paths.
///
/// Name-keyed tables can hold an ordinary name and a rendered journal title
/// under the same key. The ordinary claim ranks first in a shared bucket.
pub fn compare_page_claimants(
    journals_dir: &str,
    a: &PageEntry,
    b: &PageEntry,
) -> std::cmp::Ordering {
    let rank = |entry: &PageEntry| {
        let in_journals = tine_config::layout::contains(journals_dir, entry.rel_path_str());
        (entry.date_key.is_some(), !in_journals)
    };
    rank(a)
        .cmp(&rank(b))
        .then_with(|| a.rel_path_str().as_bytes().cmp(b.rel_path_str().as_bytes()))
}

mod optional_page_path {
    use super::PageId;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(
        value: &Option<PageId>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        value
            .as_ref()
            .map_or("", PageId::as_str)
            .serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<PageId>, D::Error> {
        let wire = String::deserialize(deserializer)?;
        Ok((!wire.is_empty()).then(|| PageId::from(wire)))
    }
}

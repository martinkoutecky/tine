//! Page and file identity: whether a page is a journal ([`PageKind`]), the graph-relative file and page
//! identities ([`FileId`], [`PageId`]), a page-list entry ([`PageEntry`]), the opening claimant order
//! ([`compare_page_claimants`]) and the page-name file-stem codec ([`encode_page_name`],
//! [`decode_page_name`]).
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tine_base::format::Format;
use tine_outline::page_filename;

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

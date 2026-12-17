//! Authored block ID projections, strict UUID grammar, and typed lookup operands.
//!
//! Lives in `tine-text` below `tine-outline`, `tine-names`, `tine-query` and
//! `tine-store`. Runtime `BlockId` stays in [`crate::block_id`]; this module
//! owns authored `id::` / `:ID:` projection, strict 8-4-4-4-12 UUID validation,
//! and operand matching rules so callers never compare raw strings directly.
//! Sealed-constructor compile-fail doctests live in `tine-names` (which enables doctests).

use crate::block_regions::BlockRegions;
use crate::DocBlock;

/// A validated strict UUID spelling (`8-4-4-4-12` ASCII hex, either case).
/// Constructed only by [`AuthoredId::parse`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UuidSpelling<'a>(&'a str);

impl<'a> UuidSpelling<'a> {
    /// The original validated spelling without case folding.
    pub fn as_str(&self) -> &'a str {
        self.0
    }

    /// ASCII-lowercased spelling for case-insensitive handles.
    pub fn folded(&self) -> String {
        self.0.to_ascii_lowercase()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum OperandKind {
    /// Exact authored or runtime spelling (IPC/preview/exact lookups).
    Exact,
    /// Trimmed ASCII-insensitive authored-only handle (CLI handle / block-pages).
    Handle,
    /// Normalized protection claim (trimmed lowercase).
    Protection,
    /// Exact runtime/authored lookup permitting runtime fallback.
    Runtime,
}

/// Typed lookup operand distinguishing exact authored spelling, ASCII-insensitive
/// handle lookup, normalized protection claims, and runtime fallback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdOperand {
    kind: OperandKind,
    raw: String,
}

impl IdOperand {
    /// Exact spelling lookup (authored or runtime, case-sensitive).
    pub fn exact(raw: impl Into<String>) -> Self {
        Self {
            kind: OperandKind::Exact,
            raw: raw.into(),
        }
    }

    /// CLI/write handle lookup: trimmed ASCII-insensitive, authored `id::` only.
    /// A runtime block UUID alone never satisfies a handle operand.
    pub fn handle(raw: impl Into<String>) -> Self {
        Self {
            kind: OperandKind::Handle,
            raw: raw.into(),
        }
    }

    /// Normalized protection claim lookup (trimmed lowercase, authored only).
    pub fn protection(raw: impl Into<String>) -> Self {
        Self {
            kind: OperandKind::Protection,
            raw: raw.into(),
        }
    }

    /// Exact runtime/authored lookup permitting runtime identity fallback.
    pub fn runtime(raw: impl Into<String>) -> Self {
        Self {
            kind: OperandKind::Runtime,
            raw: raw.into(),
        }
    }

    /// The raw requested spelling.
    pub fn raw(&self) -> &str {
        &self.raw
    }

    /// Folded index probe key: trimmed ASCII lowercase.
    pub fn folded_key(&self) -> String {
        self.raw.trim().to_ascii_lowercase()
    }

    /// Whether candidate lookup scans the folded case-insensitive range.
    pub fn is_case_insensitive(&self) -> bool {
        matches!(self.kind, OperandKind::Handle | OperandKind::Protection)
    }

    /// Whether a runtime block UUID may satisfy this operand.
    pub fn allows_runtime(&self) -> bool {
        matches!(self.kind, OperandKind::Exact | OperandKind::Runtime)
    }

    /// Whether `authored` satisfies this operand's authored-ID relation.
    pub fn matches_authored(&self, authored: &str) -> bool {
        match self.kind {
            OperandKind::Exact | OperandKind::Runtime => authored == self.raw,
            OperandKind::Handle => authored.trim().eq_ignore_ascii_case(self.raw.trim()),
            OperandKind::Protection => {
                authored.trim().to_lowercase() == self.raw.trim().to_lowercase()
            }
        }
    }

    /// Whether a runtime `BlockId` text satisfies this operand.
    pub fn matches_runtime(&self, runtime: &str) -> bool {
        self.allows_runtime() && runtime == self.raw
    }
}

/// One projected authored block ID value, preserving exact bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AuthoredId<'a>(&'a str);

/// Projected authored ID facts from one parsed block record, preserving
/// first-empty vs absent alongside the primary non-empty claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuthoredIds<'a> {
    raw_present: Option<&'a str>,
    primary: Option<AuthoredId<'a>>,
    first_trimmed: Option<&'a str>,
}

impl<'a> AuthoredIds<'a> {
    /// Primary non-empty authored ID (exact bytes for `DocBlock`, trimmed for DTO/regions).
    pub fn primary(&self) -> Option<AuthoredId<'a>> {
        self.primary
    }

    /// First trimmed non-empty authored ID spelling.
    pub fn first_trimmed(&self) -> Option<&'a str> {
        self.first_trimmed
    }

    /// First declared `id` property value, preserving `Some("")` vs `None`.
    pub fn raw_present(&self) -> Option<&'a str> {
        self.raw_present
    }

    /// Whether this record's primary authored ID satisfies `needle`.
    pub fn matches(&self, needle: &IdOperand) -> bool {
        self.primary.is_some_and(|id| id.matches(needle))
    }
}

impl<'a> AuthoredId<'a> {
    /// Project authored ID facts from a parsed [`DocBlock`].
    /// Preserves exact bytes and first-empty vs absent.
    pub fn of_doc_block(block: &'a DocBlock) -> AuthoredIds<'a> {
        let raw_present = block.property_value("id");
        let primary = raw_present.filter(|id| !id.is_empty()).map(Self);
        let first_trimmed = raw_present.map(str::trim).filter(|id| !id.is_empty());
        AuthoredIds {
            raw_present,
            primary,
            first_trimmed,
        }
    }

    /// Project authored ID facts from parsed [`BlockRegions`].
    pub fn of_regions(regions: &'a BlockRegions) -> AuthoredIds<'a> {
        let raw_present = regions.id.as_ref().map(|p| p.value.as_str());
        let first_trimmed = raw_present.map(str::trim).filter(|id| !id.is_empty());
        let primary = first_trimmed.map(Self);
        AuthoredIds {
            raw_present,
            primary,
            first_trimmed,
        }
    }

    /// Project authored ID facts from DTO `(key, value)` property pairs.
    /// Finds the first trimmed non-empty value whose trimmed ASCII-folded key is `"id"`.
    pub fn of_properties(properties: &'a [(String, String)]) -> AuthoredIds<'a> {
        let mut raw_present = None;
        let mut first_trimmed = None;
        for (key, value) in properties {
            if !key.trim().eq_ignore_ascii_case("id") {
                continue;
            }
            if raw_present.is_none() {
                raw_present = Some(value.as_str());
            }
            let trimmed = value.trim();
            if !trimmed.is_empty() && first_trimmed.is_none() {
                first_trimmed = Some(trimmed);
                break;
            }
        }
        AuthoredIds {
            raw_present,
            primary: first_trimmed.map(Self),
            first_trimmed,
        }
    }

    /// Project authored ID facts from a flat `[key0, val0, key1, val1, ...]` property slice.
    pub fn of_flat_properties(entries: &'a [String]) -> AuthoredIds<'a> {
        let mut raw_present = None;
        let mut first_trimmed = None;
        for pair in entries.chunks_exact(2) {
            let key = &pair[0];
            let value = &pair[1];
            if !key.trim().eq_ignore_ascii_case("id") {
                continue;
            }
            if raw_present.is_none() {
                raw_present = Some(value.as_str());
            }
            let trimmed = value.trim();
            if !trimmed.is_empty() && first_trimmed.is_none() {
                first_trimmed = Some(trimmed);
                break;
            }
        }
        AuthoredIds {
            raw_present,
            primary: first_trimmed.map(Self),
            first_trimmed,
        }
    }

    /// Strict UUID shape check: `8-4-4-4-12` ASCII hexadecimal digits, either case.
    pub fn parse(raw: &'a str) -> Option<UuidSpelling<'a>> {
        let valid = raw.len() == 36
            && raw.bytes().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }
            });
        valid.then_some(UuidSpelling(raw))
    }

    /// Exact projected spelling.
    pub fn as_str(&self) -> &'a str {
        self.0
    }

    /// Trimmed spelling.
    pub fn trimmed(&self) -> &'a str {
        self.0.trim()
    }

    /// Folded index key: trimmed ASCII lowercase.
    pub fn folded_key(&self) -> String {
        self.0.trim().to_ascii_lowercase()
    }

    /// Whether this authored ID satisfies `needle`.
    pub fn matches(&self, needle: &IdOperand) -> bool {
        needle.matches_authored(self.0)
    }

    /// Whether `block` satisfies `needle` (authored ID, plus runtime UUID when
    /// `needle` permits runtime matching).
    pub fn matches_doc_block(block: &'a DocBlock, needle: &IdOperand) -> bool {
        Self::of_doc_block(block).matches(needle)
            || (needle.allows_runtime() && block.uuid == needle.raw())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOWER: &str = "6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f";
    const UPPER: &str = "6512BD43-D9CA-4E3B-9F7A-1A2B3C4D5E6F";

    #[test]
    fn parse_accepts_strict_uuid_either_case_and_rejects_malformed() {
        assert_eq!(AuthoredId::parse(LOWER).map(|u| u.as_str()), Some(LOWER));
        assert_eq!(AuthoredId::parse(UPPER).map(|u| u.as_str()), Some(UPPER));
        assert_eq!(
            AuthoredId::parse(UPPER).map(|u| u.folded()),
            Some(LOWER.to_string())
        );
        for bad in [
            "",
            "abc",
            "6512bd43d9ca4e3b9f7a1a2b3c4d5e6f",
            "6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6g",
            " 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f",
            "6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f0",
        ] {
            assert!(AuthoredId::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn operands_keep_exact_handle_and_runtime_rules_separate() {
        let id = AuthoredId(UPPER);
        assert!(id.matches(&IdOperand::exact(UPPER)));
        assert!(!id.matches(&IdOperand::exact(LOWER)));
        assert!(id.matches(&IdOperand::handle(LOWER)));
        assert!(id.matches(&IdOperand::handle(format!("  {LOWER}  "))));
        assert!(!IdOperand::handle(LOWER).allows_runtime());
        assert!(!IdOperand::handle(LOWER).matches_runtime(LOWER));
        assert!(IdOperand::exact(LOWER).matches_runtime(LOWER));
    }

    #[test]
    fn of_properties_skips_blank_id_rows_and_preserves_present_empty() {
        let props = vec![
            ("Id".into(), "   ".into()),
            ("ID".into(), "  real-id  ".into()),
        ];
        let ids = AuthoredId::of_properties(&props);
        assert_eq!(ids.raw_present(), Some("   "));
        assert_eq!(ids.first_trimmed(), Some("real-id"));

        let blank_only = vec![("id".into(), "".into())];
        let ids_blank = AuthoredId::of_properties(&blank_only);
        assert_eq!(ids_blank.raw_present(), Some(""));
        assert_eq!(ids_blank.primary(), None);
    }
}

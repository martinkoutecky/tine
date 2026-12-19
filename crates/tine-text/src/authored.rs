//! Authored block ID projections, strict UUID grammar, and typed lookup operands.
//!
//! Lives in `tine-text` below `tine-outline`, `tine-names`, `tine-query` and
//! `tine-store`. Runtime `BlockId` stays in [`crate::block_id`]; this module
//! owns authored `id::` / `:ID:` projection, strict 8-4-4-4-12 UUID validation,
//! and operand matching rules so callers never compare raw strings directly.
//! Sealed-constructor compile-fail doctests live in `tine-names` (which enables doctests).

use crate::block_regions::BlockRegions;
use crate::DocBlock;

/// Typed lookup operand distinguishing exact authored/runtime spelling from
/// ASCII-insensitive authored-only handle lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdOperand {
    exact: bool,
    raw: String,
}

impl IdOperand {
    /// Exact spelling lookup (authored or runtime, case-sensitive).
    pub fn exact(raw: impl Into<String>) -> Self {
        Self {
            exact: true,
            raw: raw.into(),
        }
    }

    /// CLI/write handle lookup: trimmed ASCII-insensitive, authored `id::` only.
    /// A runtime block UUID alone never satisfies a handle operand.
    pub fn handle(raw: impl Into<String>) -> Self {
        Self {
            exact: false,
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
        !self.exact
    }

    /// Whether a runtime block UUID may satisfy this operand.
    pub fn allows_runtime(&self) -> bool {
        self.exact
    }

    /// Whether `authored` satisfies this operand's authored-ID relation.
    pub fn matches_authored(&self, authored: &str) -> bool {
        if self.exact {
            authored == self.raw
        } else {
            authored.trim().eq_ignore_ascii_case(self.raw.trim())
        }
    }
}

/// One projected authored block ID value or validated strict UUID spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AuthoredId<'a>(&'a str);

impl<'a> AuthoredId<'a> {
    /// Project primary non-empty authored ID from a parsed [`DocBlock`].
    pub fn of_doc_block(block: &'a DocBlock) -> Option<Self> {
        Self::of_regions(&block.projection().regions)
    }

    /// Project the first non-empty primary authored ID from parsed [`BlockRegions`].
    pub fn of_regions(regions: &'a BlockRegions) -> Option<Self> {
        regions
            .primary_id_rows()
            .find(|id| !id.is_empty())
            .map(Self)
    }

    /// Project first trimmed non-empty authored ID from a flat `[key0, val0, ...]` slice.
    pub fn of_flat_properties(entries: &'a [String]) -> Option<Self> {
        entries.chunks_exact(2).find_map(|pair| {
            pair[0]
                .trim()
                .eq_ignore_ascii_case("id")
                .then(|| pair[1].trim())
                .filter(|v| !v.is_empty())
                .map(Self)
        })
    }

    /// Strict UUID shape check: `8-4-4-4-12` ASCII hexadecimal digits, either case.
    pub fn parse(raw: &'a str) -> Option<Self> {
        let valid = raw.len() == 36
            && raw.bytes().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }
            });
        valid.then_some(Self(raw))
    }

    /// Exact projected spelling.
    pub fn as_str(&self) -> &'a str {
        self.0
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
        Self::of_doc_block(block).is_some_and(|id| id.matches(needle))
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
            AuthoredId::parse(UPPER).map(|u| u.folded_key()),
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
        assert!(IdOperand::exact(LOWER).allows_runtime());
    }

    #[test]
    fn of_flat_properties_skips_blank_id_rows() {
        let props = vec!["Id".into(), "   ".into(), "ID".into(), "  real-id  ".into()];
        assert_eq!(
            AuthoredId::of_flat_properties(&props).map(|id| id.as_str()),
            Some("real-id")
        );

        let blank_only = vec!["id".into(), "".into()];
        assert_eq!(AuthoredId::of_flat_properties(&blank_only), None);
    }

    #[test]
    fn of_regions_and_of_doc_block_agree_on_first_non_blank_primary_id() {
        let other = "750e8400-e29b-41d4-a716-446655440000";
        let md_cases: &[(&str, &str, Option<&str>)] = &[
            ("none", "one", None),
            ("one_id", &format!("one\nid:: {LOWER}"), Some(LOWER)),
            ("blank_only", "one\nid:: ", None),
            (
                "blank_before_id",
                &format!("one\nid:: \nid:: {LOWER}"),
                Some(LOWER),
            ),
            (
                "blank_after_id",
                &format!("one\nid:: {LOWER}\nid:: "),
                Some(LOWER),
            ),
            (
                "two_ids",
                &format!("one\nid:: {LOWER}\nid:: {other}"),
                Some(LOWER),
            ),
            ("fenced_only", &format!("one\n```\nid:: {LOWER}\n```"), None),
        ];
        let org_cases: &[(&str, &str, Option<&str>)] = &[
            ("none", "one", None),
            (
                "one_id",
                &format!("one\n:PROPERTIES:\n:id: {LOWER}\n:END:"),
                Some(LOWER),
            ),
            ("blank_only", "one\n:PROPERTIES:\n:id:\n:END:", None),
            (
                "blank_before_id",
                &format!("one\n:PROPERTIES:\n:id:\n:id: {LOWER}\n:END:"),
                Some(LOWER),
            ),
            (
                "blank_after_id",
                &format!("one\n:PROPERTIES:\n:id: {LOWER}\n:id:\n:END:"),
                Some(LOWER),
            ),
            (
                "two_ids",
                &format!("one\n:PROPERTIES:\n:id: {LOWER}\n:id: {other}\n:END:"),
                Some(LOWER),
            ),
            (
                "fenced_only",
                &format!("one\n#+BEGIN_SRC\n:id: {LOWER}\n#+END_SRC"),
                None,
            ),
            (
                "secondary_drawer_after_body",
                &format!("one\nbody\n:PROPERTIES:\n:id: {LOWER}\n:END:"),
                None,
            ),
        ];
        for (org, cases) in [(false, md_cases), (true, org_cases)] {
            for &(label, raw, expect) in cases {
                let regions = crate::block_regions::parse(raw, org);
                let mut block = DocBlock::new(raw);
                block.set_org(org);
                assert_eq!(
                    AuthoredId::of_regions(&regions).map(|id| id.as_str()),
                    expect,
                    "org={org} {label} of_regions"
                );
                assert_eq!(
                    AuthoredId::of_doc_block(&block).map(|id| id.as_str()),
                    expect,
                    "org={org} {label} of_doc_block"
                );
            }
        }
    }
}

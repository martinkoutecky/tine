//! Authored block ID projections, strict UUID grammar, and typed lookup operands.
//!
//! Lives in `tine-text` below `tine-outline`, `tine-names`, `tine-query` and
//! `tine-store`. Runtime `BlockId` stays in [`crate::block_id`]; this module
//! owns authored `id::` / `:ID:` projection, strict 8-4-4-4-12 UUID validation,
//! and operand matching rules so callers never compare raw strings directly.
//! Sealed-constructor compile-fail doctests live in `tine-names` (which enables doctests).

use crate::block_regions::{at_head, parse, BlockRegions, Property};
use crate::DocBlock;

/// Typed lookup operand: an authored `id::`, however it is spelled, and for an
/// `exact` one a runtime block UUID too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdOperand {
    exact: bool,
    raw: String,
}

impl IdOperand {
    /// Authored `id::`, or the runtime UUID with this very spelling.
    pub fn exact(raw: impl Into<String>) -> Self {
        Self {
            exact: true,
            raw: raw.into(),
        }
    }

    /// CLI/write handle lookup: authored `id::` only.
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
        AuthoredId::folded(&self.raw)
    }

    /// Whether a runtime block UUID may satisfy this operand.
    pub fn allows_runtime(&self) -> bool {
        self.exact
    }

    /// Whether `authored` satisfies this operand's authored-ID relation.
    pub fn matches_authored(&self, authored: &str) -> bool {
        authored.trim().eq_ignore_ascii_case(self.raw.trim())
    }
}

/// One projected authored block ID value or validated strict UUID spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AuthoredId<'a>(&'a str);

impl<'a> AuthoredId<'a> {
    /// An id as every projection gives it. OG reads one as a UUID, so its case
    /// does not count; here is the one place that says so.
    pub fn folded(id: &str) -> String {
        id.trim().to_ascii_lowercase()
    }

    /// Borrow the parser's chosen ID, including legacy property drawers.
    pub fn of_doc_block(block: &'a DocBlock) -> Option<Self> {
        Self::of_regions(&block.projection().regions)
    }

    /// Project trimmed non-empty authored ID from parsed [`BlockRegions`].
    pub fn of_regions(regions: &'a BlockRegions) -> Option<Self> {
        regions.id.as_ref().map(|p| Self(&p.value))
    }

    /// The authored ID of a block's projected fields, a flat `[key0, val0, ...]` slice:
    /// the last `id` ([`crate::block_text::visit_block_properties`]), unless it is blank.
    /// It is read as the block's text is: trimmed the way Logseq trims a value.
    pub fn of_flat_properties(entries: &'a [String]) -> Option<Self> {
        let id = &entries.chunks_exact(2).rfind(|pair| is_id(&pair[0]))?[1];
        let id = crate::editor_text::js_trim(id).trim();
        (!id.is_empty()).then_some(Self(id))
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
        Self::folded(self.0)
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

pub(crate) fn is_id(key: &str) -> bool {
    tine_base::property_key::normalized_property_key_eq(key, "id")
}

fn filled(p: &Property) -> bool {
    !p.value.trim().is_empty()
}

/// A `#+key:` line; one folded into a Markdown property node is marked only by its flags.
pub(crate) fn hash_row(p: &Property, org: bool) -> bool {
    p.directive || !org && p.applicable && !p.primary
}

impl BlockRegions {
    pub(crate) fn chosen_id(&self, raw: &str, org: bool) -> Option<Box<Property>> {
        let mut row = self.id_rows(raw, org).find(|p| filled(p))?.clone();
        row.value = AuthoredId::folded(&row.value);
        Some(Box::new(row))
    }

    /// The one `id` row the block shows: of its own rows ([`Self::id_rows`]) the first that
    /// is not blank, else the first. A block without one shows an `id` in a body drawer.
    pub(crate) fn shown_id(&self, raw: &str, org: bool) -> Option<&Property> {
        let mut rows: Vec<_> = self.id_rows(raw, org).collect();
        if rows.is_empty() {
            let shown = |p: &&Property| is_id(&p.key) && p.sheet_field && !hash_row(p, org);
            rows.extend(self.properties.iter().filter(shown));
        }
        (rows.iter().find(|p| filled(p)).or(rows.first())).copied()
    }

    // Fresh parser entries. A legacy drawer can own identity without being
    // hidden by the editor. An Org drawer in prose is still body text.
    pub(crate) fn id_rows(&self, raw: &str, org: bool) -> impl Iterator<Item = &Property> {
        let after = self
            .drawers
            .first()
            .filter(|d| {
                org && d.name.eq_ignore_ascii_case("LOGBOOK")
                    && at_head(raw, self.head_end(raw, org), d.range.0)
            })
            .map(|d| d.range.1);
        self.properties.iter().filter(move |p| {
            is_id(&p.key)
                && p.sheet_field
                && (p.primary
                    || if org {
                        p.applicable
                            && !p.directive
                            && Some(self.property_regions[p.region].0) == after
                    } else {
                        !p.applicable // legacy drawer, never a directive folded into a property node
                    })
        })
    }

    // Paste can move only rows that its strip path can remove.
    pub(crate) fn primary_ids(&self) -> (Option<String>, Vec<String>) {
        let mut seen = std::collections::HashSet::new();
        let removable = |p: &Property| p.primary && p.key.eq_ignore_ascii_case("id");
        let key = self
            .id
            .as_deref()
            .filter(|p| removable(p))
            .map(|p| p.value.to_lowercase());
        let ids = self
            .properties
            .iter()
            .filter(|p| removable(p))
            .map(|p| p.value.trim().to_lowercase())
            .filter(|id| !id.is_empty() && seen.insert(id.clone()))
            .collect();
        (key, ids)
    }

    /// Remove this block's own removable (primary) winning ID rows, keeping
    /// distinct later `id` rows, blank rows, `custom_id`, Markdown drawers,
    /// and post-LOGBOOK Org drawers intact. An emptied Org head drawer is
    /// removed by [`BlockRegions::remove_properties`].
    pub fn strip_primary_id(&self, raw: &str, org: bool) -> String {
        let Some(winner) = self.id.as_deref().filter(|p| p.primary) else {
            return raw.to_string();
        };
        let value = winner.value.as_str();
        let out = self.remove_properties(raw, org, &|p| {
            p.sheet_field && p.primary && is_id(&p.key) && AuthoredId::folded(&p.value) == value
        });
        self.keep_dated(raw, org, out)
    }

    /// First mismatch in an ordinary body replacement. Compare the final
    /// parsed rows once, preserving order and multiplicity even for blanks.
    pub fn id_change<'a>(&'a self, raw: &str, next: &str, org: bool) -> Option<(&'a str, String)> {
        let mut old = self.id_rows(raw, org).peekable();
        let id = self.id.as_deref().unwrap_or(*old.peek()?).value.as_str();
        let parsed = parse(next, org);
        let mut new = parsed.id_rows(next, org);
        let mut single = true;
        loop {
            match (old.next(), new.next()) {
                (None, None) => return None,
                (Some(a), Some(b))
                    if a.line.slice(raw).trim_end_matches(['\r', '\n'])
                        == b.line.slice(next).trim_end_matches(['\r', '\n']) =>
                {
                    ()
                }
                (Some(a), Some(b))
                    if single
                        && old.peek().is_none()
                        && a.primary
                        && b.primary
                        && !id.is_empty()
                        && id.eq_ignore_ascii_case(b.value.trim()) =>
                {
                    ()
                }
                (_, other) => {
                    return Some((id, other.map(|p| p.value.clone()).unwrap_or_default()))
                }
            }
            single = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOWER: &str = "6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f";
    const UPPER: &str = "6512BD43-D9CA-4E3B-9F7A-1A2B3C4D5E6F";

    #[test]
    fn raw_and_projected_identity_preserve_order_and_multiplicity() {
        use crate::block_regions::parse;
        for (org, rows) in [
            (false, "id:: \nID:: U\nid:: V"),
            (false, ":PROPERTIES:\n:id:\n:ID: U\n:END:\nid:: V"),
            (false, "id:: \n:PROPERTIES:\n:id: U\n:id: V\n:END:"),
            (true, ":PROPERTIES:\n:id:\n:ID: U\n:id: V\n:END:"),
            (
                true,
                ":LOGBOOK:\n:END:\n:PROPERTIES:\n:id:\n:ID: U\n:id: V\n:END:",
            ),
        ] {
            let raw = format!("one\n{rows}");
            let mut doc = DocBlock::new(raw.clone());
            doc.set_org(org);
            let r = parse(&raw, org);
            assert_eq!(doc.property_value("ID"), Some("u"));
            assert_eq!(AuthoredId::of_regions(&r).unwrap().as_str(), "u");
            let same = raw.replace("one", "two");
            assert!(r.id_change(&raw, &same, org).is_none());
            for other in [
                same.replace("U", ""),
                same.replace("U", "X").replace("V", "U").replace("X", "V"),
                same.replace("V", "W"),
                same.replace("V", if org { "V\n:id: V" } else { "V\nid:: V" }),
                same.replace("U", "u"),
            ] {
                assert!(r.id_change(&raw, &other, org).is_some(), "{other}");
            }
        }
    }

    /// A row carries a block's property list to the window; both readings of
    /// its id must give one answer, wherever an invisible U+FEFF stands.
    #[test]
    fn a_property_list_gives_the_id_the_block_text_gives() {
        const BOM: &str = "\u{feff}";
        for written in [
            LOWER.to_string(),
            format!("{BOM}{LOWER}"),
            format!("{LOWER}{BOM}"),
            format!("{BOM}{UPPER}{BOM}"),
            BOM.to_string(),
        ] {
            for (org, raw) in [
                (false, format!("one\nid:: {written}")),
                (true, format!("one\n:PROPERTIES:\n:ID: {written}\n:END:")),
            ] {
                let mut doc = DocBlock::new(raw.clone());
                doc.set_org(org);
                let flat: Vec<String> = doc
                    .properties()
                    .into_iter()
                    .flat_map(|(key, value)| [key, value])
                    .collect();
                let row = AuthoredId::of_flat_properties(&flat).map(|id| id.folded_key());
                assert_eq!(row, crate::block_regions::block_id(&raw, org), "{raw:?}");
                assert_eq!(row.is_none(), written == BOM, "{raw:?}");
            }
        }
    }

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
        assert!(id.matches(&IdOperand::exact(LOWER)));
        assert!(id.matches(&IdOperand::handle(LOWER)));
        assert!(id.matches(&IdOperand::handle(format!("  {LOWER}  "))));
        assert!(!IdOperand::handle(LOWER).allows_runtime());
        assert!(IdOperand::exact(LOWER).allows_runtime());
    }

    #[test]
    fn of_flat_properties_takes_the_id_projected_last() {
        let props = vec!["Id".into(), "   ".into(), "ID".into(), "  real-id  ".into()];
        assert_eq!(
            AuthoredId::of_flat_properties(&props).map(|id| id.as_str()),
            Some("real-id")
        );
        let several = ["id", "b2", "id", "a1"].map(String::from);
        assert_eq!(
            AuthoredId::of_flat_properties(&several),
            Some(AuthoredId("a1"))
        );

        let blank_only = vec!["id".into(), "".into()];
        assert_eq!(AuthoredId::of_flat_properties(&blank_only), None);
    }

    #[test]
    fn strip_primary_id_drops_only_own_winning_primary_rows() {
        let u = LOWER;
        let v = "750e8400-e29b-41d4-a716-446655440000";
        for (org, raw, want) in [
            (false, format!("one\nid:: {u}"), "one".to_string()),
            (false, format!("one\nid:: {UPPER}"), "one".to_string()),
            (
                false,
                format!("one\nid:: \nid:: {u}\nid:: {v}"),
                format!("one\nid:: \nid:: {v}"),
            ),
            (
                false,
                format!("one\nid:: \nid:: {u}\nID:: {u}\nid:: {v}"),
                format!("one\nid:: \nid:: {v}"),
            ),
            (
                false,
                format!("one\nid:: {u}\ncustom_id:: keep"),
                "one\ncustom_id:: keep".to_string(),
            ),
            (
                false,
                format!("one\n:PROPERTIES:\n:id: {u}\n:END:"),
                format!("one\n:PROPERTIES:\n:id: {u}\n:END:"),
            ),
            (
                false,
                format!("one\nid:: {u}\n```\nid:: {u}\n```"),
                format!("one\n```\nid:: {u}\n```"),
            ),
            (
                false,
                format!("one\nid:: {u}\n> quote\n> id:: {u}"),
                format!("one\n> quote\n> id:: {u}"),
            ),
            (
                true,
                format!("one\n:PROPERTIES:\n:id: {u}\n:END:"),
                "one".to_string(),
            ),
            (
                true,
                format!("one\r\n:PROPERTIES:\r\n:id: {u}\r\n:END:"),
                "one".to_string(),
            ),
            (
                true,
                format!("one\n:PROPERTIES:\n:id:\n:id: {u}\n:id: {v}\n:END:"),
                format!("one\n:PROPERTIES:\n:id:\n:id: {v}\n:END:"),
            ),
            (
                true,
                format!("one\n:PROPERTIES:\n:id: {u}\n:id: {u}\n:END:"),
                "one".to_string(),
            ),
            (
                true,
                format!("one\n:LOGBOOK:\n:END:\n:PROPERTIES:\n:id: {u}\n:END:"),
                format!("one\n:LOGBOOK:\n:END:\n:PROPERTIES:\n:id: {u}\n:END:"),
            ),
            (
                true,
                format!("one\n:PROPERTIES:\n:id: {u}\n:END:\nbody\n:PROPERTIES:\n:id: {u}\n:END:"),
                format!("one\nbody\n:PROPERTIES:\n:id: {u}\n:END:"),
            ),
            (
                true,
                format!("one\n:PROPERTIES:\n:id: {u}\n:END:\n#+id: {u}"),
                format!("one\n#+id: {u}"),
            ),
        ] {
            let regions = parse(&raw, org);
            assert_eq!(
                regions.strip_primary_id(&raw, org),
                want,
                "org={org} raw={raw:?}"
            );
        }
    }
}

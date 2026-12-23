//! The page header: which text holds a page's own properties, its property
//! lines, and the aliases they declare. Pure text functions over
//! `tine-text`'s parser, with no `Document`, I/O or cache, so the store and
//! the frontend's wasm build (`lsdoc-wasm`, which depends on this crate) ask
//! the same code (I-12, census Q7). `tine-store` `query::document_alias_spellings` and
//! the merge (`tine-graph-features` `pages/merge_payload.rs`) call these;
//! `lsdoc-wasm` `page_alias_spellings` serves the page header's alias list.

/// Read `line` as a Markdown `key:: value` property line as lsdoc reads it.
pub fn markdown_property_line(line: &str) -> Option<(&str, &str)> {
    lsdoc::markdown_property_line(line).map(|(k, v)| (&line[k], &line[v]))
}

/// The title's value byte range in an already selected and parsed page header.
/// O(page-property entries), without parsing or allocation.
pub fn title_property_in(
    regions: &crate::block_regions::BlockRegions,
) -> Option<std::ops::Range<usize>> {
    regions
        .page_properties()
        .filter(|p| p.key.eq_ignore_ascii_case("title"))
        .last()
        .filter(|p| !p.value.is_empty())
        .map(|p| p.value_range.0..p.value_range.1)
}

/// Properties that describe the block they sit on, never a page. A first
/// bullet carrying one is an outline block even when it has no text yet: an
/// empty numbered-list item is `logseq.order-list-type:: number` and nothing
/// else. OG keeps such a bullet a bullet because the property sits below an
/// empty title line, and its serializer promotes only a first block whose FIRST
/// line holds `:: ` (`file/core.cljs` `transform-content`); Tine's raw has no
/// empty title line, so the key itself must decide (GH #540). `id` marks a
/// referenced outline block. `tine.view` is a Tine table/grid/board block whose
/// title is typed after its view is chosen (GH #210): its rows are children and
/// its first line is text, so it is never page properties. The window's
/// `isPropertiesOnly` reads `PageHeader::candidate` from `page_header_json`
/// instead of keeping a JS copy of this list.
pub const BLOCK_SCOPED_PROPERTY_KEYS: &[&str] = &[
    "id",
    "heading",
    "collapsed",
    "background-color",
    "logseq.order-list-type",
    "tine.view",
    "tine.header",
    "tine.col-widths",
    "tine.col-aggregates",
    "tine.group-by",
    "tine.group-field",
    "tine.table-widths",
    "tine.columns",
    "tine.block-columns",
    "tine.filter",
    "tine.sort",
    "tine.sample",
    "tine.result-kinds",
];

/// Fast membership in [`BLOCK_SCOPED_PROPERTY_KEYS`] by [`same_field`](crate::property_keys::same_field).
pub(crate) fn is_block_scoped_key(key: &str) -> bool {
    let k = BLOCK_SCOPED_PROPERTY_KEYS;
    let s = match key.as_bytes() {
        [b'i' | b'I' | b'h' | b'H' | b'c' | b'C' | b'b' | b'B' | b'l' | b'L', ..] => &k[..5],
        [b't' | b'T', _, _, _, b'.', ..] => &k[5..],
        _ => return false,
    };
    s.iter().any(|x| crate::property_keys::same_field(key, x))
}

/// The ONE predicate for "this first root's raw is a page header" (TS twin:
/// `isPropertiesOnly`, `src/text/properties.ts`, reading `PageHeader::candidate`):
/// canonical page-header properties and no block-scoped key, untrimmed. O(raw bytes).
pub(crate) fn is_page_header_candidate(raw: &str) -> bool {
    crate::block_regions::page_header(raw).candidate
}

impl crate::doc::DocBlock {
    /// Whether this block as the first root is a childless page-header candidate.
    pub fn is_header_root(&self) -> bool {
        self.children.is_empty() && is_page_header_candidate(self.raw())
    }
}

fn trimmed_candidate(raw: &str) -> bool {
    is_page_header_candidate(raw.trim_end_matches(['\n', '\r']))
}

fn can_promote(pre: Option<&str>, kids: Option<bool>, is_org: bool) -> bool {
    !is_org && pre.is_none_or(str::is_empty) && kids == Some(false)
}

/// Whether a page's first root promotes to the page preamble on save:
/// Markdown, no preamble, and a childless header candidate after trimming
/// trailing line breaks.
pub fn promotable_first_root(
    pre_block: Option<&str>,
    first: Option<(&str, bool)>,
    is_org: bool,
) -> bool {
    can_promote(pre_block, first.map(|(_, k)| k), is_org) && trimmed_candidate(first.unwrap().0)
}

/// [`promotable_first_root`] over an already-read [`NativeDocument`], reusing
/// its first-root header read instead of parsing the first root again.
pub fn promotable_first_root_in(h: &crate::doc::native::NativeDocument, is_org: bool) -> bool {
    let pre = h.document.pre_block.as_deref();
    let first = h.document.roots.first();
    can_promote(pre, first.map(|b| !b.children.is_empty()), is_org)
        && pre.map_or(h.first_root, |_| trimmed_candidate(first.unwrap().raw()))
}

/// The text a page's own properties, aliases included, are read from: the
/// pre-block when the page has one, else a properties-only FIRST root (the
/// page-properties block in OG, written back as a pre-block on save there;
/// GH #62), else none. The one header rule of the alias answer
/// ([`page_alias_spellings`]); a merge reads both pages' aliases and writes the
/// united header through it (REG-CM-MERGE-LOSES-ALIASES).
pub fn page_header_text<'a>(
    pre_block: Option<&'a str>,
    first_root: Option<&'a str>,
) -> Option<&'a str> {
    pre_block.or_else(|| first_root.filter(|raw| trimmed_candidate(raw)))
}

/// Page properties owned by lsdoc, including Org directives and head drawers.
/// O(input bytes + AST nodes), without I/O; literal/prose entries are excluded.
pub fn page_property_lines(text: &str, is_org: bool) -> Vec<(String, String)> {
    crate::block_regions::BlockRegions::page_values(&[text], is_org, false).0
}

/// Projected key spelling of a page property: Org folds ASCII case (keeping
/// develop's header, template, and query-column projection); Markdown keeps
/// authored spelling. Single owner for [`page_property_lines_in`] and
/// `page_properties::layout_pieces`.
pub(crate) fn projected_page_property_key(key: &str, is_org: bool) -> std::borrow::Cow<'_, str> {
    if is_org {
        std::borrow::Cow::Owned(key.to_ascii_lowercase())
    } else {
        std::borrow::Cow::Borrowed(key)
    }
}

/// [`page_property_lines`] over an already parsed document, so a caller that
/// also needs the pre-block's prose (`page_properties::pre_block_parts`)
/// parses once. O(page-property entries).
pub fn page_property_lines_in(
    regions: &crate::block_regions::BlockRegions,
    is_org: bool,
) -> Vec<(String, String)> {
    regions
        .page_properties()
        .map(|p| {
            (
                projected_page_property_key(&p.key, is_org).into_owned(),
                p.value.clone(),
            )
        })
        .collect()
}

impl crate::doc::Document {
    /// The icon in force in a file's preamble ([`page_values`](crate::block_regions::BlockRegions::page_values)).
    /// O(preamble bytes), one parse.
    pub fn page_icon(&self) -> Option<String> {
        let preamble = self.pre_block.as_deref()?;
        let (_, icon) =
            crate::block_regions::BlockRegions::page_values(&[preamble], self.org, false);
        icon.map(|(_, value)| value)
    }
}

/// The alias spellings one page header declares, as authored: the members of
/// its alias property lines as the shared property-member reader selects
/// them (`reference_evidence::header_alias_members`, the model's and the
/// merge's reading too; a wholly quoted value is literal text), one spelling
/// per page identity (the sorted-first). O(header bytes).
pub(crate) fn header_alias_spellings(text: &str, is_org: bool) -> Vec<String> {
    let mut aliases = crate::reference_evidence::header_alias_members(text, is_org);
    aliases.sort_unstable();
    let mut seen = std::collections::HashSet::new();
    aliases.retain(|alias| seen.insert(tine_base::key_fold::page_key(alias)));
    aliases
}

/// The alias spellings a page declares: [`header_alias_spellings`] of its
/// [`page_header_text`]. Empty when the page has no header.
pub fn page_alias_spellings(
    pre_block: Option<&str>,
    first_root: Option<&str>,
    is_org: bool,
) -> Vec<String> {
    page_header_text(pre_block, first_root)
        .map(|text| header_alias_spellings(text, is_org))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_block_scoped_key_matches_table() {
        for &k in BLOCK_SCOPED_PROPERTY_KEYS {
            assert!(is_block_scoped_key(k), "{k}");
            assert!(is_block_scoped_key(&k.to_ascii_uppercase()), "{k}");
        }
        // One field in any spelling `same_field` reads as one, and no other.
        let spell = |k: &str| [k.replace('-', "_"), k.replace('_', "-"), k.to_uppercase()];
        let others = ["title", "alias", "tags", "tine.col", "tine-view", "i-d"];
        for k in BLOCK_SCOPED_PROPERTY_KEYS.iter().chain(&others) {
            for key in spell(k).iter().flat_map(|k| spell(k)) {
                let scoped = BLOCK_SCOPED_PROPERTY_KEYS
                    .iter()
                    .any(|x| crate::property_keys::same_field(&key, x));
                assert_eq!(is_block_scoped_key(&key), scoped, "{key}");
            }
        }
        for other in [
            "",
            "title",
            "tags",
            "alias",
            "icon",
            "tine.unknown",
            "tine",
            "tine.",
            "heading2",
            "id2",
        ] {
            assert!(!is_block_scoped_key(other), "{other}");
        }
    }

    #[test]
    fn promotable_first_root_in_reuses_native_first_root_without_reparsing() {
        use crate::doc::native::NativeDocument;
        use crate::doc::{self, DocBlock, Document};

        for (text, org, expected) in [
            ("- title:: X\n", false, true),
            ("- title:: X\r\n", false, true),
            ("- title:: X\n- second\n", false, true),
            ("- title:: X\n  - child\n", false, false),
            ("title:: X\n\n- body\n", false, false),
            ("- id:: 123\n", false, false),
            ("- plain\n", false, false),
            ("", false, false),
            ("* title:: X\n", true, false),
            ("#+title: X\n* body\n", true, false),
        ] {
            let h = NativeDocument::read(text, org);
            let first = h
                .document
                .roots
                .first()
                .map(|b| (b.raw(), !b.children.is_empty()));
            assert_eq!(
                promotable_first_root(h.document.pre_block.as_deref(), first, org),
                expected,
                "{text:?}"
            );
            crate::block::PARSES.with(|n| n.set(0));
            let got = promotable_first_root_in(&h, org);
            let parses = crate::block::PARSES.with(|n| n.replace(0));
            assert_eq!(got, expected, "{text:?}");
            assert_eq!(
                parses, 0,
                "must reuse native first_root without reparsing: {text:?}"
            );
        }

        // Flipping h.first_root proves promotable_first_root_in reads the reader's bit
        // directly instead of re-parsing roots[0] when pre_block is None.
        let mut header = NativeDocument::read("- title:: X\n", false);
        assert!(promotable_first_root_in(&header, false));
        header.first_root = false;
        crate::block::PARSES.with(|n| n.set(0));
        assert!(!promotable_first_root_in(&header, false));
        assert_eq!(crate::block::PARSES.with(|n| n.replace(0)), 0);

        let mut plain = NativeDocument::read("- plain\n", false);
        assert!(!promotable_first_root_in(&plain, false));
        plain.first_root = true;
        crate::block::PARSES.with(|n| n.set(0));
        assert!(promotable_first_root_in(&plain, false));
        assert_eq!(crate::block::PARSES.with(|n| n.replace(0)), 0);

        // Synthetic pre_block: Some("") agrees with promotable_first_root.
        for (org, pre, raw, with_child, expected) in [
            (false, Some(""), "title:: X", false, true),
            (false, Some(""), "title:: X", true, false),
            (false, Some(""), "plain", false, false),
            (true, Some(""), "title:: X", false, false),
            (false, None, "title:: X", false, true),
            (false, Some("a:: 1"), "title:: X", false, false),
        ] {
            let text = format!("- {raw}\n");
            let read = doc::read_native_page(&text, org, true);
            let mut root = DocBlock::new(raw);
            if with_child {
                root.children.push(DocBlock::new("child"));
            }
            let custom = Document {
                pre_block: pre.map(str::to_string),
                roots: vec![root],
                org,
            };
            let h = NativeDocument::from_read(&text, org, custom, read.map.unwrap());
            let first = h
                .document
                .roots
                .first()
                .map(|b| (b.raw(), !b.children.is_empty()));
            assert_eq!(
                promotable_first_root_in(&h, org),
                expected,
                "synth {org} {pre:?} {raw:?} {with_child}"
            );
            assert_eq!(
                promotable_first_root_in(&h, org),
                promotable_first_root(h.document.pre_block.as_deref(), first, org)
            );
        }
    }

    #[test]
    fn page_property_lines_folds_org_keys_through_single_owner_and_aligns_header_pieces() {
        let org = ":PROPERTIES:\n:Author: Ada\n:END:\n#+TITLE: Book\n#+Due_Date: [[Alpha]]\n#+ÉCOLE: Paris\n";
        let lines = page_property_lines(org, true);
        assert_eq!(
            lines,
            vec![
                ("author".into(), "Ada".into()),
                ("title".into(), "Book".into()),
                ("due_date".into(), "[[Alpha]]".into()),
                ("École".into(), "Paris".into()),
            ]
        );
        let hdr = crate::page_properties::read_pre_block_header(org, true);
        let pieces = hdr.pieces.expect("aligned pieces");
        assert!(hdr.raw.contains(":author: Ada"));
        assert!(hdr.raw.contains(":title: Book"));
        assert!(hdr.raw.contains(":due_date: [[Alpha]]"));
        assert!(hdr.raw.contains(":École: Paris"));
        for (syn_start, syn_end, pre_start) in pieces {
            assert!(hdr.raw[syn_start..syn_end]
                .eq_ignore_ascii_case(&org[pre_start..pre_start + (syn_end - syn_start)]));
        }
        let md = "Title:: Book\nDue_Date:: [[Alpha]]\nÉCOLE:: Paris\n";
        assert_eq!(
            page_property_lines(md, false),
            vec![
                ("Title".into(), "Book".into()),
                ("Due_Date".into(), "[[Alpha]]".into()),
                ("ÉCOLE".into(), "Paris".into()),
            ]
        );
    }
}

//! One block parse builds the held projection and, when requested, file-local
//! rename evidence. Only the ordinary projection enters the block's memo.

use super::*;
use tine_config::ParseConfig;
use tine_text::block_regions;
use tine_text::reference_evidence::{
    linkable_property_references_in, outermost_member, RenameSource, SlottedPageRef,
};

/// File-local readings shared by the writer and its input observation. Equal
/// raw blocks with the same syntax and property policy share one reading.
#[derive(Default)]
pub(crate) struct RenameReadings(
    std::cell::RefCell<std::collections::HashMap<String, Vec<BlockReading>>>,
);

struct BlockReading {
    org: bool,
    config: Option<Box<ParseConfig>>,
    source: std::rc::Rc<RenameSource>,
}

impl RenameReadings {
    pub(crate) fn read(&self, block: &crate::doc::DocBlock) -> std::rc::Rc<RenameSource> {
        let mut readings = self.0.borrow_mut();
        if let Some(reading) = readings.get(block.raw()).and_then(|entries| {
            entries
                .iter()
                .find(|r| r.org == block.is_org() && r.config == block.property_ref_config)
        }) {
            return reading.source.clone();
        }
        let source = std::rc::Rc::new(block.read_for_rename());
        readings
            .entry(block.raw().to_owned())
            .or_default()
            .push(BlockReading {
                org: block.is_org(),
                config: block.property_ref_config.clone(),
                source: source.clone(),
            });
        source
    }
}

/// Outermost linkable-property members with their native name slots and token
/// ranges in `block.raw()`. Uses the same selection as the page index and the
/// model observation and the page header's aliases ([`tine_text::reference_evidence::header_alias_members`]),
/// and wholly quoted values. A missing name run is explicit in `slot.run()`;
/// callers must not search for decoded names in source text. O(block bytes),
/// one header projection, no I/O.
pub fn linkable_property_members(block: &crate::doc::DocBlock) -> Vec<SlottedPageRef> {
    let source = block.read_for_rename();
    linkable_property_references_in(source.explicit.iter(), &block.projection().regions, |r| {
        &r.reference
    })
    .filter(|(_, r)| outermost_member(r))
    .map(|(_, r)| r.clone())
    .collect()
}

impl DocBlock {
    /// Build the ordinary projection and, only for this caller, native slots.
    /// A warm block needs a fresh AST; a fresh block shares its one parse.
    pub(crate) fn read_for_rename(&self) -> RenameSource {
        let mut source = RenameSource::default();
        if self.proj.get().is_some() {
            let (parsed, _) = tine_text::render::parse_projection(&self.raw, self.is_org);
            let mut projection = tine_text::reference_evidence::ReferenceSourceProjection {
                rewrite_targets: Some(Vec::new()),
                ..Default::default()
            };
            tine_text::reference_evidence::project_into(
                &mut projection,
                &self.raw,
                self.is_org,
                &parsed,
                &self.projection().regions,
                self.property_ref_config
                    .as_deref()
                    .unwrap_or_else(|| ParseConfig::default_ref()),
                Some(&mut source.explicit),
            );
            source.targets = projection.rewrite_targets.unwrap_or_default();
        } else {
            self.projection_with_slots(Some(&mut source));
        }
        source
    }

    pub(super) fn projection_with_slots(
        &self,
        slots: Option<&mut RenameSource>,
    ) -> &BlockProjection {
        self.proj.get_or_init(|| {
            // Test-only fault: a block projection (the lsdoc parse every index
            // reads) that panics, for the load's one-bad-file isolation tests.
            #[cfg(feature = "test-faults")]
            if self.raw.contains(TEST_PROJECTION_PANIC_SENTINEL) {
                panic!("deterministic test sentinel for a block projection panic");
            }
            // One lsdoc parse yields AST, facets and refs; region ownership also
            // recovers an author swallowed by a final quote (GH #895).
            let (text, refs) = tine_text::render::parse_projection(&self.raw, self.is_org);
            let tags = tags_from_blocks(text.tree());
            let (regions, planning) =
                block_regions::from_blocks_with_planning(&self.raw, self.is_org, &text);
            let mut scheduled = None;
            let mut deadline = None;
            for token in planning
                .into_iter()
                .filter(|token| token.top_level && token.canonical_keyword)
            {
                let slot = if token.kind == "Scheduled" {
                    &mut scheduled
                } else {
                    &mut deadline
                };
                if slot.is_none() {
                    *slot = token.value;
                }
            }
            let mut properties = tine_text::block_text::declared_properties(&text)
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect();
            block_regions::extend_author_facet(&mut properties, &regions);
            let visible = regions
                .apply(&self.raw, self.is_org, block_regions::Edit::Visible)
                .expect("parsed regions");
            let regions = shared_regions(regions);
            let visible_lower = tine_base::search_fold::canonical_fold(&visible);
            let config = self
                .property_ref_config
                .as_deref()
                .unwrap_or_else(|| ParseConfig::default_ref());
            let reference_source = if let Some(slots) = slots {
                let mut projection = tine_text::reference_evidence::ReferenceSourceProjection {
                    rewrite_targets: Some(Vec::new()),
                    ..Default::default()
                };
                tine_text::reference_evidence::project_into(
                    &mut projection,
                    &self.raw,
                    self.is_org,
                    &text,
                    &regions,
                    config,
                    Some(&mut slots.explicit),
                );
                slots.targets = projection.rewrite_targets.take().unwrap_or_default();
                projection
            } else {
                tine_text::reference_evidence::project_with_config(
                    &self.raw,
                    self.is_org,
                    &text,
                    &regions,
                    config,
                )
            };
            // OG 0.10.9 with-page-refs: the parser's references outside
            // property values (its projection leaves those out), headline
            // tags, and every property value's members, which are
            // `property_refs`' answer as the reference walk projected it.
            let explicit = &reference_source.explicit;
            let directives =
                tine_text::reference_evidence::markdown_directives(&self.raw, self.is_org, &text);
            let mut applicable: Vec<_> = (regions.properties.iter())
                .filter(|p| p.applicable)
                .chain(&directives)
                .collect();
            if !directives.is_empty() {
                applicable.sort_by_key(|p| p.value_range.0);
            }
            let values = tine_text::reference_evidence::property_references_in(
                explicit.iter(),
                applicable.into_iter(),
                |r| r,
            );
            let tag_refs = explicit.iter().filter(|r| r.rule == "explicit_tag");
            let mut refs_page = refs.page;
            let before = refs_page.len();
            refs_page.extend(
                values
                    .map(|(_, r)| r)
                    .chain(tag_refs)
                    .map(|r| r.name.clone()),
            );
            if refs_page.len() > before {
                refs_page.sort();
                refs_page.dedup();
            }
            // OG `with-page-refs` also puts the block's marker and priority in its
            // refs, so `[[A]]` / `[[TODO]]` queries find them. They stay out of
            // `refs_page`, the virtual-page list behind `[[` autocomplete: Tine
            // does not offer a page per marker or priority letter.
            let mut refs_norm: Vec<String> = refs_page
                .iter()
                .map(|r| tine_base::key_fold::page_key(r))
                .collect();
            for r in reference_source
                .explicit
                .iter()
                .filter(|r| r.rule == "explicit_task_marker" || r.rule == "explicit_priority")
            {
                let key = tine_base::key_fold::page_key(&r.name);
                if !refs_norm.contains(&key) {
                    refs_norm.push(key);
                }
            }
            // These lists never grow after publication. Boxed slices trim the
            // build's slack and avoid retaining a capacity word per list; serde
            // keeps the same sequence encoding, including in checkpoints.
            let plain_ranges = PlainRanges::from(reference_source.plain_ranges);
            let extra = ProjectionExtra {
                search: std::sync::OnceLock::new(),
                refs_norm: refs_norm.into_boxed_slice(),
                refs_page: refs_page.into_boxed_slice(),
                block_refs: refs.block.into_boxed_slice(),
                marker: regions.header.marker.as_deref().map(Box::from),
                priority: regions.header.priority.as_deref().map(Box::from),
                heading_level: regions
                    .header
                    .heading
                    .filter(|s| (1..=6).contains(s))
                    .map(|s| s as u8),
                properties: properties.into_boxed_slice(),
                scheduled: scheduled.map(String::into_boxed_str),
                deadline: deadline.map(String::into_boxed_str),
                tags: tags.into_boxed_slice(),
                explicit: reference_source.explicit.into_boxed_slice(),
                withheld_ranges: reference_source.withheld_ranges.into_boxed_slice(),
            };
            let extra = (!extra.is_empty()).then(|| Box::new(extra));
            let visible_lower = (visible_lower != visible).then(|| visible_lower.into_boxed_str());
            let visible = (*visible != *self.raw).then(|| visible.into_boxed_str());
            BlockProjection {
                regions,
                texts: VisibleTexts::boxed(visible, visible_lower),
                visible_literal: std::sync::OnceLock::new(),
                plain_ranges,
                extra,
            }
        })
    }
}

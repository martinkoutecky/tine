//! What removing blocks does to block references: one rule for the app's
//! reference notice (wasm) and `tine delete` (native).

use serde::Serialize;
use std::collections::HashMap;

/// The persisted `id::`s a removal takes away (`targets`, sorted), and how
/// many of their referrers go with it (`removed_with`: each removed block
/// counted once per target, as the graph's block-ref counter counts).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemovalRefs {
    pub targets: Vec<String>,
    pub removed_with: usize,
}

/// `removed` is every removed block's `(raw, is_org)`, subtrees included;
/// `with_content` is false when the blocks' text survives elsewhere (a
/// merge), so no referrer goes with them. Cost O(removed blocks).
pub fn removal_refs(removed: &[(&str, bool)], with_content: bool) -> RemovalRefs {
    let mut targets: Vec<String> = removed
        .iter()
        .filter_map(|(raw, is_org)| {
            let regions = tine_text::block_regions::parse(raw, *is_org);
            tine_text::authored::AuthoredId::of_regions(&regions)
                .first_trimmed()
                .and_then(tine_text::authored::AuthoredId::parse)
                .map(|uuid| uuid.as_str().to_owned())
        })
        .collect();
    targets.sort();
    targets.dedup();
    let removed_with = if with_content {
        removed
            .iter()
            .map(|(raw, is_org)| {
                // Sorted and de-duplicated: one referrer per target.
                tine_text::BlockText::projected(raw, tine_text::block_text::text_format(*is_org))
                    .1
                    .block
                    .iter()
                    .filter(|id| targets.binary_search(id).is_ok())
                    .count()
            })
            .sum()
    } else {
        0
    };
    RemovalRefs {
        targets,
        removed_with,
    }
}

/// References a deletion leaves broken: the graph's referrers (`counts`) of the removed `id::`s, less those removed
/// with them. The one rule behind the app's reference notice and
/// `tine delete`.
pub fn refs_broken_by_removing(counts: &HashMap<String, usize>, removed: &[(&str, bool)]) -> usize {
    let refs = removal_refs(removed, true);
    let referrers: usize = refs
        .targets
        .iter()
        .map(|t| counts.get(t).copied().unwrap_or(0))
        .sum();
    referrers.saturating_sub(refs.removed_with)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f";

    #[test]
    fn a_referrer_removed_with_its_target_counts_once() {
        let target = format!("one\nid:: {ID}");
        let inside = format!("(({ID})) and (({ID}))");
        let refs = removal_refs(&[(&target, false), (&inside, false)], true);
        assert_eq!(refs.targets, vec![ID.to_string()]);
        assert_eq!(refs.removed_with, 1);
        assert_eq!(
            removal_refs(&[(&target, false), (&inside, false)], false).removed_with,
            0
        );
    }

    #[test]
    fn a_non_uuid_id_is_no_target() {
        assert!(removal_refs(&[("one\nid:: abc", false)], true)
            .targets
            .is_empty());
    }
}

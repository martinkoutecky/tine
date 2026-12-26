//! Pure document identity and DTO projection.

use crate::model::{BlockDto, PageDto};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use tine_base::format::Format;
use tine_names::PageKind;
use tine_text::block_id::BlockId;
use tine_text::doc::{self, DocBlock};
use uuid::Uuid;

/// Versioned namespace for file-mode runtime block locators. These UUIDs are
/// store/UI keys only: persisted `id::` remains the external `((id))` identity.
const FILE_BLOCK_RUNTIME_NAMESPACE_V1: Uuid =
    Uuid::from_u128(0x1e0c_5a13_9b42_5da4_a73c_0be5_8f6a_2320);

fn normalized_runtime_owner(owner: &str) -> String {
    let owner = owner.replace('\\', "/");
    let mut parts = Vec::new();
    for part in owner.split('/') {
        match part {
            "" | "." => {}
            ".." => panic!("runtime identity owner must be graph-relative"),
            _ => parts.push(part),
        }
    }
    assert!(
        !parts.is_empty(),
        "runtime identity owner must not be empty"
    );
    parts.join("/")
}

fn deterministic_runtime_uuid(namespace: Uuid, name: &[u8]) -> Uuid {
    let mut hasher = Sha256::new();
    hasher.update(namespace.as_bytes());
    hasher.update((name.len() as u64).to_be_bytes());
    hasher.update(name);
    let digest = hasher.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(digest.get(..16).expect("SHA-256 has 32 bytes"));
    // RFC 9562 variant + version 8 (application-defined deterministic UUID).
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

/// Whether this UUID could be a deterministic runtime block locator. Such
/// locators need not appear in file bytes. Version 8 is application-defined,
/// so this recognizes candidates, not proof that Tine generated the UUID.
pub fn may_be_runtime_block_id(id: &str) -> bool {
    Uuid::parse_str(id)
        .is_ok_and(|id| id.get_version_num() == 8 && id.get_variant() == uuid::Variant::RFC4122)
}

#[cfg(test)]
mod runtime_id_tests {
    use super::*;

    #[test]
    fn visiting_load_ids_matches_assignment_without_changing_live_blocks() {
        let mut roots = vec![DocBlock::new("parent"), DocBlock::new("sibling")];
        roots[0].children.push(DocBlock::new("child"));
        assign_doc_runtime_ids(&mut roots, "pages/old.md");
        let live = roots[0].uuid.to_string();
        let mut visited = Vec::new();
        visit_doc_runtime_ids(&roots, "pages/./new.md", |_, id| {
            visited.push(id.to_string());
            true
        });
        assert_eq!(roots[0].uuid, live);
        let mut loaded = roots;
        loaded[0].uuid.clear();
        loaded[0].children[0].uuid.clear();
        loaded[1].uuid.clear();
        assign_doc_runtime_ids(&mut loaded, "pages/new.md");
        assert_eq!(
            visited,
            vec![
                loaded[0].uuid.to_string(),
                loaded[0].children[0].uuid.to_string(),
                loaded[1].uuid.to_string()
            ]
        );
    }

    #[test]
    fn load_id_visitation_matches_markdown_org_authored_ids_and_empty_pages() {
        fn clear(blocks: &mut [DocBlock]) {
            for block in blocks {
                block.uuid.clear();
                clear(&mut block.children);
            }
        }
        for (path, mut doc) in [
            ("pages/tree.md", doc::parse("- first\n  id:: authored-key\n  - child\n    - grandchild\n      - leaf\n  - second child\n  - third child\n- second\n- third\n")),
            ("pages/tree.org", tine_text::org::parse_org("* first\n:PROPERTIES:\n:ID: AAAAAAAA-0000-4000-8000-000000000001\n:END:\n** child\n*** grandchild\n**** leaf\n** second child\n** third child\n* second\n* third\n")),
            ("pages/empty.md", doc::parse("")),
            ("pages/empty.org", tine_text::org::parse_org("")),
        ] {
            assign_doc_runtime_ids(&mut doc.roots, "pages/live-owner.md");
            let live = doc.clone();
            let mut expected = Vec::new();
            visit_doc_runtime_ids(&doc.roots, path, |block, id| {
                expected.push((id.to_string(), block.property("id")));
                true
            });
            assert_eq!(doc, live, "visitor changed live ids: {path}");
            clear(&mut doc.roots);
            assign_doc_runtime_ids(&mut doc.roots, path);
            let mut actual = Vec::new();
            fn collect(blocks: &[DocBlock], out: &mut Vec<(String, Option<String>)>) {
                for block in blocks {
                    out.push((block.uuid.to_string(), block.property("id")));
                    collect(&block.children, out);
                }
            }
            collect(&doc.roots, &mut actual);
            assert_eq!(actual, expected, "{path}");
        }
    }

    #[test]
    fn runtime_block_candidates_require_version_8_and_rfc_variant() {
        let generated = deterministic_runtime_uuid(FILE_BLOCK_RUNTIME_NAMESPACE_V1, b"probe");
        assert!(may_be_runtime_block_id(&generated.to_string()));
        assert!(may_be_runtime_block_id(
            "FDFC8779-86DE-8FCD-9A9E-6E878F60E594"
        ));
        for id in [
            "fdfc8779-86de-4fcd-9a9e-6e878f60e594",
            "fdfc8779-86de-8fcd-1a9e-6e878f60e594",
            "fdfc8779-86de-8fcd-da9e-6e878f60e594",
            "invalid",
        ] {
            assert!(!may_be_runtime_block_id(id), "{id}");
        }
    }

    #[test]
    fn visit_doc_runtime_ids_stops_on_false() {
        let mut roots = vec![DocBlock::new("a"), DocBlock::new("b"), DocBlock::new("c")];
        roots[0].children.push(DocBlock::new("a1"));
        assign_doc_runtime_ids(&mut roots, "pages/p.md");
        let mut visited = 0usize;
        assert!(!visit_doc_runtime_ids(&roots, "pages/p.md", |_, _| {
            visited += 1;
            false
        }));
        assert_eq!(visited, 1);
    }
}

fn runtime_owner_namespace(domain: &str, owner: &str) -> Uuid {
    let owner = normalized_runtime_owner(owner);
    let mut name = Vec::with_capacity(domain.len() + owner.len() + 16);
    name.extend_from_slice(&(domain.len() as u64).to_be_bytes());
    name.extend_from_slice(domain.as_bytes());
    name.extend_from_slice(&(owner.len() as u64).to_be_bytes());
    name.extend_from_slice(owner.as_bytes());
    deterministic_runtime_uuid(FILE_BLOCK_RUNTIME_NAMESPACE_V1, &name)
}

fn assign_runtime_ids_rec(blocks: &mut [DocBlock], parent: Uuid) {
    for (sibling_index, block) in blocks.iter_mut().enumerate() {
        // Hierarchical derivation is equivalent to hashing the full sibling-index
        // path, while doing constant work per node (O(blocks)).
        let structural = structural_child(parent, sibling_index);
        if block.uuid.is_empty() {
            block.uuid = structural.into();
        }
        assign_runtime_ids_rec(&mut block.children, structural);
    }
}

/// Give each block of a graph-backed document that has no runtime key one,
/// from its normalized, graph-relative physical owner: the one answer for a
/// fresh load and for a saved page (the desktop's own save, a memory graph's
/// submit, Concord's merged review, GH #800). Kept keys stay. A block without
/// one gets its positional key, unless a kept block already holds it (a
/// block moved there); then it gets the next free key derived from it
/// (deterministic, still a runtime locator). A page whose keys repeat would
/// collapse two blocks into one store node, and the next save would write one
/// block's text twice. A fresh parse keeps no key, and its keys are the
/// positional ones ([`visit_doc_runtime_ids`]). O(blocks) expected; a fully
/// keyed document is only scanned, and one that keeps no key allocates no
/// per-block set.
pub fn assign_doc_runtime_ids(roots: &mut [DocBlock], owner_rel_path: &str) {
    fn kept(blocks: &[DocBlock], into: &mut HashSet<BlockId>) {
        for block in blocks {
            if !block.uuid.is_empty() {
                into.insert(block.uuid.clone());
            }
            kept(&block.children, into);
        }
    }
    fn fill(blocks: &mut [DocBlock], parent: Uuid, taken: &mut HashSet<BlockId>) {
        for (sibling_index, block) in blocks.iter_mut().enumerate() {
            let structural = structural_child(parent, sibling_index);
            if block.uuid.is_empty() {
                let mut key = structural;
                while taken.contains(&key.into()) {
                    key = deterministic_runtime_uuid(key, b"taken");
                }
                block.uuid = key.into();
                taken.insert(block.uuid.clone());
            }
            fill(&mut block.children, structural, taken);
        }
    }
    /// Whether the tree holds an unkeyed block and a kept one; stops once both are seen.
    fn keys(blocks: &[DocBlock], seen: &mut (bool, bool)) {
        for block in blocks {
            if block.uuid.is_empty() {
                seen.0 = true;
            } else {
                seen.1 = true;
            }
            if seen.0 && seen.1 {
                return;
            }
            keys(&block.children, seen);
        }
    }
    let mut seen = (false, false);
    keys(roots, &mut seen);
    match seen {
        // Every block is keyed (an ordinary own save): nothing to assign.
        (false, _) => {}
        // A fresh parse keeps no key: the positional keys, nothing allocated.
        (true, false) => {
            let page = file_runtime_namespace(owner_rel_path, roots);
            assign_runtime_ids_rec(roots, page);
        }
        (true, true) => {
            let mut taken = HashSet::new();
            kept(roots, &mut taken);
            let page = file_runtime_namespace(owner_rel_path, roots);
            fill(roots, page, &mut taken);
        }
    }
}

/// Visit the structural ids a fresh load will assign, borrowing the original
/// blocks and their cached projections without copying or changing live ids.
/// Stops early and returns `false` as soon as `visit` returns `false`.
pub fn visit_doc_runtime_ids<'a>(
    roots: &'a [DocBlock],
    owner_rel_path: &str,
    mut visit: impl FnMut(&'a DocBlock, Uuid) -> bool,
) -> bool {
    fn walk<'a>(b: &'a [DocBlock], p: Uuid, f: &mut dyn FnMut(&'a DocBlock, Uuid) -> bool) -> bool {
        b.iter().enumerate().all(|(index, block)| {
            let structural = structural_child(p, index);
            f(block, structural) && walk(&block.children, structural, f)
        })
    }
    walk(
        roots,
        file_runtime_namespace(owner_rel_path, roots),
        &mut visit,
    )
}

// The mutating loader and immutable checkpoint writer share the inputs of a
// key: the file, the texts and nesting of the whole outline it was first read
// in, and the block's place there. So a key given for one outline never names a
// block of another, whoever kept it and whichever way the page was read again.
// O(page bytes).
fn file_runtime_namespace(owner_rel_path: &str, roots: &[DocBlock]) -> Uuid {
    fn feed(blocks: &[DocBlock], mut hash: u64) -> u64 {
        use tine_base::hash::fnv1a64_extend as extend;
        hash = extend(hash, &(blocks.len() as u64).to_le_bytes());
        for block in blocks {
            hash = extend(hash, &(block.raw().len() as u64).to_le_bytes());
            hash = extend(hash, block.raw().as_bytes());
            hash = feed(&block.children, hash);
        }
        hash
    }
    let file = runtime_owner_namespace("file-block-runtime-v2", owner_rel_path);
    let outline = feed(roots, tine_base::hash::fnv1a64(&[]));
    deterministic_runtime_uuid(file, &outline.to_be_bytes())
}

fn structural_child(parent: Uuid, sibling_index: usize) -> Uuid {
    deterministic_runtime_uuid(parent, &(sibling_index as u64).to_be_bytes())
}

fn assign_virtual_doc_runtime_ids(roots: &mut [DocBlock], domain: &str, owner: &str) {
    let owner = runtime_owner_namespace(domain, owner);
    assign_runtime_ids_rec(roots, owner);
}

fn block_runtime_id(b: &DocBlock) -> String {
    assert!(
        !b.uuid.is_empty(),
        "DocBlock must have an explicit runtime owner before DTO projection"
    );
    b.uuid.to_string()
}

/// Convert a frontend DTO block back to a doc block, keeping the frontend's
/// block id as the node uuid so the cache and the editor agree on identity.
/// The one DTO-to-document answer: the store's save path and Concord's live
/// review both use it. O(subtree).
pub fn dto_block_to_doc(b: &BlockDto, is_org: bool) -> DocBlock {
    let mut block = DocBlock::new(&b.raw);
    block.children = b
        .children
        .iter()
        .map(|c| dto_block_to_doc(c, is_org))
        .collect();
    block.uuid = (&b.id).into();
    block.set_org(is_org);
    block
}

/// A whole editor draft as a document (see [`dto_block_to_doc`]).
pub fn page_dto_document(page: &PageDto, is_org: bool) -> doc::Document {
    doc::Document {
        pre_block: page.pre_block.clone(),
        roots: page
            .blocks
            .iter()
            .map(|b| dto_block_to_doc(b, is_org))
            .collect(),
        org: is_org,
    }
}

/// Convert a parsed (cached) block to a DTO, carrying its stable uuid as the id.
/// The node itself is [`block_to_shallow_dto`] (the one facet list); only the
/// recursive children are added here.
pub fn block_to_dto(b: &DocBlock) -> BlockDto {
    let mut dto = block_to_shallow_dto(b);
    dto.children = b.children.iter().map(block_to_dto).collect();
    dto
}

/// Convert one block to the result-row wire shape. Result membership is about
/// block identity, raw text, and facets; descendants belong to the source page
/// and are hydrated once per page by live consumers. Keeping this constructor
/// separate makes it difficult to accidentally reintroduce overlapping subtree
/// amplification in queries, references, search, or batched resolution.
pub fn block_to_shallow_dto(b: &DocBlock) -> BlockDto {
    BlockDto {
        id: block_runtime_id(b),
        has_id: Some(b.projection().regions.id.is_some()),
        own_numbered: b.own_numbered(),
        raw: b.raw().to_string(),
        collapsed: b.collapsed(),
        children: Vec::new(),
        breadcrumb: Vec::new(),
        page_property: false,
        page_preamble: false,
        comment: false,
        // All header facets off the one lsdoc projection (marker/priority/heading/
        // properties/scheduled/deadline) — priority is header-position only, matching
        // the chip, so a loaded block never shows a priority the edit path wouldn't.
        marker: b.marker().map(str::to_string),
        priority: b.priority().map(str::to_string),
        heading_level: b.heading_level(),
        scheduled: b.scheduled().map(str::to_string),
        deadline: b.deadline().map(str::to_string),
        tags: b.tags(),
        properties: b.properties(),
    }
}

/// Count all nodes in a borrowed subtree, including the root. O(subtree nodes)
/// work with an explicit traversal stack; does not construct DTOs.
fn subtree_node_count(root: &DocBlock) -> usize {
    let mut count = 0usize;
    let mut stack = vec![root];
    while let Some(block) = stack.pop() {
        count = count.saturating_add(1);
        stack.extend(block.children.iter());
    }
    count
}

/// Project admitted nodes in preorder using shared node/estimated-byte budgets.
/// Zero budget or an oversized root returns None without consuming budget.
/// Stops each sibling list at its first child that cannot fit; later siblings
/// of an ancestor may still fit. O(admitted nodes + their facets),
/// DTO allocation is bounded by admitted nodes plus rejected shallow candidates.
/// Also answers how many nodes of the subtree were left out. Callers own limit clamping.
pub fn block_to_bounded_dto(
    block: &DocBlock,
    remaining_nodes: &mut usize,
    remaining_bytes: &mut usize,
) -> (Option<BlockDto>, usize) {
    let before = *remaining_nodes;
    let dto = admitted_dto(block, remaining_nodes, remaining_bytes);
    (dto, subtree_node_count(block) - (before - *remaining_nodes))
}

fn admitted_dto(
    block: &DocBlock,
    remaining_nodes: &mut usize,
    remaining_bytes: &mut usize,
) -> Option<BlockDto> {
    if *remaining_nodes == 0 {
        return None;
    }
    let minimum_bytes = block
        .raw()
        .len()
        .saturating_add(if block.uuid.is_empty() {
            36
        } else {
            block.uuid.len()
        })
        .saturating_add(128);
    if minimum_bytes > *remaining_bytes {
        return None;
    }
    let mut dto = block_to_shallow_dto(block);
    let dto_bytes = crate::model::block_dto_estimated_bytes(&dto);
    if dto_bytes > *remaining_bytes {
        return None;
    }
    *remaining_nodes -= 1;
    *remaining_bytes -= dto_bytes;
    for child in &block.children {
        let Some(child_dto) = admitted_dto(child, remaining_nodes, remaining_bytes) else {
            break;
        };
        dto.children.push(child_dto);
    }
    Some(dto)
}

/// Build a Markdown page DTO from raw Logseq Markdown without touching disk.
/// Used by the bundled in-app Guide so it reuses the same document parser and
/// DTO projection as normal graph pages.
pub fn markdown_page_dto(name: &str, title: &str, markdown: &str) -> PageDto {
    let mut doc = doc::parse(markdown);
    assign_virtual_doc_runtime_ids(&mut doc.roots, "bundled-markdown-v1", name);
    PageDto {
        name: name.to_string(),
        kind: PageKind::Page,
        title: title.to_string(),
        pre_block: doc.pre_block.clone(),
        blocks: doc.roots.iter().map(block_to_dto).collect(),
        rev: None,
        format: Format::Md,
        read_only: false,

        guide: false,
    }
}

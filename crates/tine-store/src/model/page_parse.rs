//! One-page parse boundary. Parsed page trees are immutable cache entries, so
//! their block vectors release growth capacity before publication.

use super::*;
use tine_text::block_id::BlockId;
use tine_text::same_blocks::same_blocks;

impl Graph {
    /// Publication eligibility shared by prepared saves and external parses.
    pub(super) fn cacheable_page_entry(&self, path: &Path) -> Option<PageEntry> {
        self.cacheable_page_entry_in(path, None)
    }

    /// [`Self::cacheable_page_entry`] naming the page from `text`, the bytes
    /// already in hand (GH #623).
    pub(super) fn cacheable_page_entry_in(
        &self,
        path: &Path,
        text: Option<&str>,
    ) -> Option<PageEntry> {
        let entry = self.entry_for_path_in(path, text)?;
        if path_is_sync_conflict(path) {
            return None;
        }
        Some(entry)
    }
}

impl Graph {
    /// Isolate lsdoc's deliberate parser panics to one page rather than the
    /// cache. The page is named and parsed from its file: a build leaves a
    /// held page out, and its row is its owner's (`install_built`, (G)).
    pub(super) fn parse_page_entry_isolated(&self, mut e: PageEntry) -> PageParseResult {
        let content = match self.read_parse_input(&e.path) {
            Ok(content) => content,
            Err(error) => {
                return PageParseFailure::unreadable(
                    e.rel_path_str().to_owned(),
                    error,
                    "Tine unreadable file producer=on-demand-build",
                )
            }
        };
        let _ = self.name_from(&mut e, &content);
        isolate_page_parse(e, |entry| Some(parse_page_content(entry, &content)))
    }
}

/// The parse of a page's `content` keyed as a first load.
pub(super) fn parse_page_content(e: &PageEntry, content: &str) -> (Document, DiskObs) {
    let (mut doc, rev) = parse_page_unkeyed(e, content);
    assign_doc_runtime_ids(&mut doc.roots, e.rel_path_str());
    prime_projections(&doc);
    (doc, rev)
}

/// The parse of a page's `content`, its blocks still without runtime ids:
/// the caller decides which ids they keep, then [`Graph::key_blocks`]s it.
pub(super) fn parse_page_unkeyed(e: &PageEntry, content: &str) -> (Document, DiskObs) {
    let rev = DiskObs::of(content);
    let (mut doc, _) = parse_page(Format::from_path(&e.path), content, false);
    #[cfg(any(test, feature = "test-faults"))]
    if content.contains(TEST_PAGE_PARSE_PANIC_SENTINEL)
        || content.contains(TEST_EXTERNAL_SYNC_PARSE_PANIC_SENTINEL)
    {
        panic!("deterministic test sentinel for a page projection panic");
    }
    // A 408-byte DocBlock makes unused doubling capacity costly at 10k pages.
    shrink_blocks(&mut doc.roots);
    (doc, rev)
}

/// Give the blocks, in page order, the `ids` that are there.
fn give(blocks: &mut [DocBlock], ids: &mut impl Iterator<Item = Option<BlockId>>) {
    for block in blocks {
        if let Some(id) = ids.next().flatten() {
            block.uuid = id;
        }
        give(&mut block.children, ids);
    }
}

pub(super) fn forget_keys(blocks: &mut [DocBlock]) {
    for block in blocks {
        block.uuid.clear();
        forget_keys(&mut block.children);
    }
}

/// K09: a parse of a page's bytes keeps `reference`'s ids when it holds its
/// outline (the equality, ids aside, a publication's page delta compares), so the
/// publication reports no change of the page. Bytes that differ only in line
/// terminators, a final terminator or anything else the parse normalizes keep
/// the ids. For another outline, [`keep_written_ids`] and [`follow_ids`] say which
/// stay. Whether it kept them; O(page blocks), with no parse.
pub(super) fn keep_ids(parsed: &mut Document, reference: Option<&Document>) -> bool {
    fn copy(parsed: &mut [DocBlock], reference: &[DocBlock]) {
        for (parsed, reference) in parsed.iter_mut().zip(reference) {
            parsed.uuid.clone_from(&reference.uuid);
            copy(&mut parsed.children, &reference.children);
        }
    }
    let same = reference.filter(|reference| **reference == *parsed);
    if let Some(reference) = same {
        copy(&mut parsed.roots, &reference.roots);
    }
    same.is_some()
}

/// The ids `parsed`, a text that does not come with its document, keeps from `reference`, the
/// page as it was: those of the blocks still there ([`same_blocks`]). Every other block gets a key
/// no block had ([`Graph::key_blocks`]). So a key never says that a text is the same. Whether the
/// outline is the same. O(page bytes).
pub(crate) fn follow_ids(parsed: &mut Document, reference: Option<&Document>) -> bool {
    fn keys<'a>(blocks: &'a [DocBlock], out: &mut Vec<&'a BlockId>) {
        for block in blocks {
            out.push(&block.uuid);
            keys(&block.children, out);
        }
    }
    let same = keep_ids(parsed, reference);
    let Some(reference) = reference.filter(|_| !same) else {
        return same;
    };
    let mut was = Vec::new();
    keys(&reference.roots, &mut was);
    let blocks = same_blocks(reference, parsed).into_iter().skip(1);
    let mut ids = blocks.map(|block| Some(was[block?.line - 1].clone()));
    give(&mut parsed.roots, &mut ids);
    false
}

/// The ids `parsed`, the read-back of the bytes Tine wrote for `submitted`,
/// keeps when it is another outline (K09): a block whose first line is the line
/// `submitted` started a block on is that block, whatever became of the lines
/// after it. Every writer puts one line per line of a block, in outline order,
/// and the reader gives each back to one block, so lines counted from the first
/// block name the same bytes in both. Nothing is kept when the pre-block or the
/// number of lines differs. Never by position among siblings or by equal text:
/// an id names its block or none. O(page bytes).
pub(super) fn keep_written_ids(parsed: &mut Document, submitted: &Document) {
    type Start = (usize, String);
    fn starts<'a>(blocks: &'a [DocBlock], line: &mut usize, out: &mut Vec<(Start, &'a DocBlock)>) {
        for block in blocks {
            let text = doc::normalize_line_endings(block.raw());
            let first = text.split('\n').next().unwrap_or_default().to_owned();
            out.push(((*line, first), block));
            *line += text.split('\n').count();
            starts(&block.children, line, out);
        }
    }
    fn read(doc: &Document) -> (Vec<(Start, &DocBlock)>, usize) {
        let (mut out, mut lines) = (Vec::new(), 0);
        starts(&doc.roots, &mut lines, &mut out);
        // The writer owns the page's final line breaks.
        let last = doc::normalize_line_endings(out.last().map_or("", |(_, block)| block.raw()));
        let open = last.len() - last.trim_end_matches('\n').len();
        (out, lines - open)
    }
    let ((ours, lines), (theirs, read_lines)) = (read(submitted), read(parsed));
    if parsed.pre_block != submitted.pre_block || lines != read_lines {
        return;
    }
    let ours: HashMap<_, _> = ours.into_iter().collect();
    let ids: Vec<_> = (theirs.iter())
        .map(|(start, _)| ours.get(start).map(|block| block.uuid.clone()))
        .collect();
    give(&mut parsed.roots, &mut ids.into_iter());
}

/// Validate every projection a page's readers need: block bodies and the
/// pre-blocks' page properties and prose. Publication, DTO reads and save-base
/// validation share this answer inside their page-level panic boundaries.
/// Block projections are cached on the document; pre-block projections are
/// temporary. Cost O(page bytes + blocks), with no filesystem access.
pub(super) fn prime_projections(doc: &Document) {
    fn walk(blocks: &[DocBlock]) {
        for block in blocks {
            block.projection();
            walk(&block.children);
        }
    }
    for block in tine_text::page_properties::document_pre_blocks(doc) {
        block.projection();
    }
    walk(&doc.roots);
}

fn shrink_blocks(blocks: &mut Vec<DocBlock>) {
    blocks.shrink_to_fit();
    for block in blocks.iter_mut() {
        shrink_blocks(&mut block.children);
    }
}

pub(super) fn isolate_page_parse(
    e: PageEntry,
    parse: impl FnOnce(&PageEntry) -> Option<(Document, DiskObs)>,
) -> PageParseResult {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| parse(&e))) {
        Ok(Some((doc, rev))) => Ok(Some((e, doc, rev))),
        Ok(None) => Ok(None),
        Err(payload) => {
            let detail = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                .unwrap_or("unknown panic payload");
            tine_base::diag_line::diagnostic_line(
                "Tine search index skipped a page after parse/projection panic producer=page-parse",
            );
            Err(PageParseFailure::Panic(
                e,
                format!("page parse/projection panicked: {detail}"),
            ))
        }
    }
}

/// Build a page DTO from a cached document. `read_only` is left false here (the
/// on-disk bytes aren't known at this point); `load_page` sets it from the file
/// it reads.
pub(crate) fn page_dto(entry: &PageEntry, doc: &Document) -> PageDto {
    PageDto {
        name: entry.name.clone(),
        kind: entry.kind,
        title: entry.name.clone(),
        pre_block: doc.pre_block.clone(),
        blocks: doc.roots.iter().map(block_to_dto).collect(),
        rev: None,
        format: Format::from_path(&entry.path),
        read_only: false,

        guide: false,
    }
}

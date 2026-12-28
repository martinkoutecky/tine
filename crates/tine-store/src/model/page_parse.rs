//! One-page parse boundary. Parsed page trees are immutable cache entries, so
//! their block vectors release growth capacity before publication.

use super::*;
use tine_text::block_id::BlockId;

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

/// `block` for each of the blocks, in page order.
pub(super) fn each_block<'a>(blocks: &'a [DocBlock], block: &mut impl FnMut(&'a DocBlock)) {
    for one in blocks {
        block(one);
        each_block(&one.children, block);
    }
}

/// Key the blocks of a joined page: the user's, each with its number in `mine` (`own`), have the keys they have there,
/// the others follow `theirs` ([`follow_ids`]), but never to a key that is taken.
pub(super) fn join_keys(
    joined: &mut Document,
    own: &[Option<usize>],
    mine: &Document,
    theirs: &Document,
) {
    let mut keys = Vec::new();
    each_block(&mine.roots, &mut |block| keys.push(&block.uuid));
    // Number 0 is the text before the first bullet.
    let own = own.iter().skip(1);
    let own: Vec<_> = own.map(|at| Some(keys[(*at)?.checked_sub(1)?])).collect();
    let taken: HashSet<_> = own.iter().flatten().collect();
    follow_ids(joined, Some(theirs));
    let mut followed = Vec::new();
    each_block(&joined.roots, &mut |block| {
        followed.push(block.uuid.clone())
    });
    let keys = own.iter().zip(followed).map(|(own, other)| {
        let free = if taken.contains(&&other) {
            BlockId::default()
        } else {
            other
        };
        Some(own.cloned().unwrap_or(free))
    });
    let keys: Vec<_> = keys.collect();
    give(&mut joined.roots, &mut keys.into_iter());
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
/// page as it was: those of the blocks still there. A block is one that was when
/// - its `id::`, or, without one, its text, not blank, stands once in both; or
/// - no block with its text stands in the changed part of either outline, between the unchanged runs at the
///   top and the bottom of the page, and it lies with all its children in one of those; or
/// - among the children of one parent, it stands between the same two of the blocks found so far (or an end)
///   as before, with as many others, in the same place among them, and nothing tells the two apart: the texts
///   are equal, or neither stands in the other page and not both have an `id::`; and something found stands
///   under both, or nothing found under one of them stands, or stood, under another block that is not found.
///
/// Every other block gets a key no block had ([`Graph::key_blocks`]). So a key never says that a text is the
/// same. The text before the first bullet is a text of the page too. Whether the outline is the same.
/// O(page bytes), no parse.
pub(crate) fn follow_ids(parsed: &mut Document, reference: Option<&Document>) -> bool {
    let same = keep_ids(parsed, reference);
    let Some(reference) = reference.filter(|_| !same) else {
        return same;
    };
    /// The page itself, whose text is the one before its first bullet, or a block of it.
    #[derive(Default)]
    struct Line<'a> {
        depth: usize,
        parent: usize,
        children: Vec<usize>,
        /// After the last line under it.
        end: usize,
        raw: &'a str,
        /// What it is called: its `id::` (`named`), else its text; one number for one name.
        name: usize,
        named: bool,
        key: Option<&'a BlockId>,
    }
    type Out<'a> = (HashMap<String, usize>, Vec<Line<'a>>);
    fn lines<'a>(mut line: Line<'a>, id: Option<String>, under: &'a [DocBlock], out: &mut Out<'a>) {
        let (at, next, depth) = (out.1.len(), out.0.len(), line.depth + 1);
        line.named = id.is_some();
        let name = id.map_or_else(|| line.raw.to_owned(), |id| ["\0", &id].concat());
        line.name = *out.0.entry(name).or_insert(next);
        out.1.push(line);
        for block in under {
            let id = tine_text::authored::AuthoredId::of_doc_block(block).map(|id| id.folded_key());
            let mut line = Line::default();
            (line.depth, line.raw, line.key) = (depth, block.raw(), Some(&block.uuid));
            line.parent = at;
            let child = out.1.len();
            out.1[at].children.push(child);
            lines(line, id, &block.children, out);
        }
        out.1[at].end = out.1.len();
    }
    // The page as it was, and as it is.
    let mut names = HashMap::new();
    let docs = [reference, &*parsed];
    let pages = docs.map(|doc| {
        let (mut line, mut out) = (Line::default(), (std::mem::take(&mut names), Vec::new()));
        line.raw = doc.pre_block.as_deref().unwrap_or_default();
        let id = line.raw.is_empty().then(String::new);
        lines(line, id, &doc.roots, &mut out);
        names = out.0;
        out.1
    });
    let [was, now] = &pages;
    let same = |(a, b): &(&Line, &Line)| a.depth == b.depth && a.raw == b.raw;
    let top = 1 + was[1..].iter().zip(&now[1..]).take_while(same).count();
    let left = was.len().min(now.len()) - top;
    let ends = was.iter().rev().zip(now.iter().rev());
    let bottom = ends.take(left).take_while(same).count();
    // How often a name stands in each page, where it stood last, and whether it stands in the
    // changed part of one: such a block may have come from a run.
    let mut names = vec![([0; 2], 0, false); names.len()];
    for page in [1, 0] {
        for (at, line) in pages[page].iter().enumerate() {
            let (times, place, moved) = &mut names[line.name];
            (times[page], *place) = (times[page] + 1, at);
            *moved |= at >= top && at + bottom < pages[page].len();
        }
    }
    // For each line of a page, the one it is in the other.
    let mut found = [vec![None; was.len()], vec![None; now.len()]];
    (found[0][0], found[1][0]) = (Some(0), Some(0));
    for (at, line) in now.iter().enumerate().skip(1) {
        let (times, place, moved) = names[line.name];
        let once = times == [1, 1] && (line.named || !line.raw.trim().is_empty());
        let run = !moved && !line.named && (line.end <= top || at + bottom >= now.len());
        let old = match once {
            true => place,
            _ if line.end <= top => at,
            _ => (at + was.len()).saturating_sub(now.len()),
        };
        if old > 0 && (once || run && was[old].end - old == line.end - at) {
            (found[1][at], found[0][old]) = (Some(old), Some(at));
        }
    }
    // The blocks under a line. A first bullet that is the other page's text before its first bullet, or has
    // page properties alone where the other has such a text, is none: a save makes the one into the other.
    let blocks = |page: usize, at: usize| {
        let (lines, other) = (&pages[page], &pages[1 - page][0]);
        let first = lines[at].children.first().map(|first| &lines[*first]);
        let head = first.filter(|_| at == 0 && lines[0].raw.is_empty() && !other.raw.is_empty());
        let head = head.filter(|f| f.name == other.name || docs[page].roots[0].is_header_root());
        &lines[at].children[usize::from(head.is_some_and(|first| first.children.is_empty()))..]
    };
    for at in 0..now.len() {
        let Some(old) = found[1][at] else { continue };
        let (olds, news) = (blocks(0, old), blocks(1, at));
        let (mut o, mut n) = (0, 0);
        while n < news.len() {
            let lost = |page: usize, all: &[usize]| {
                (all.iter().take_while(|at| found[page][**at].is_none())).count()
            };
            let old = &olds[o..][..lost(0, &olds[o..])];
            let new = &news[n..][..lost(1, &news[n..])];
            let next = news.get(n + new.len()).copied();
            let ends = olds.get(o + old.len()).map(|at| found[0][*at]) == next.map(Some);
            let pairs = usize::from(ends && old.len() == new.len()) * new.len();
            for (&a, &b) in old.iter().zip(new).take(pairs) {
                let told = was[a].raw != now[b].raw
                    && (names[was[a].name].0[1] + names[now[b].name].0[0] > 0
                        || was[a].named && now[b].named);
                // Where the lines found under a line of `page` stand in the other.
                let under = |page: usize, at: usize| {
                    found[page][at + 1..pages[page][at].end].iter().flatten()
                };
                let astray = |page: usize, at: usize| {
                    let mut over = under(page, at).map(|at| pages[1 - page][*at].parent);
                    over.any(|over| found[1 - page][over].is_none())
                };
                let shared = under(0, a).any(|at| (b..now[b].end).contains(at));
                if !told && (shared || !astray(0, a) && !astray(1, b)) {
                    (found[1][b], found[0][a]) = (Some(a), Some(b));
                }
            }
            n += new.len() + 1;
            let after = next.and_then(|next| olds.binary_search(&found[1][next]?).ok());
            o = after.map_or(olds.len(), |at| at + 1);
        }
    }
    let ids = found[1][1..].iter().map(|old| was[(*old)?].key.cloned());
    let ids: Vec<_> = ids.collect();
    give(&mut parsed.roots, &mut ids.into_iter());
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

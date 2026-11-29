//! The page-outline authority: which physical lines of a Markdown or Org page
//! open a block, and at which structural level.
//!
//! The physical layer of the page is `tine_text::PageText` (lsdoc's outline
//! read once, under the bound of `tine_text::bound`): which bytes are which
//! block's layout, text and breaks. This module builds the block forest and
//! the reader's [`SourceMap`] from it; a refused page has no blocks (the
//! whole text is the pre-block). `doc::parse` and `org::parse_org` build every
//! [`Document`](crate::doc::Document) from [`page`]; nothing else decides
//! where a block starts (I-12).
//!
//! Cost: one lsdoc outline parse of the page, O(page bytes), plus O(lines).

use crate::doc::DocBlock;
use tine_text::{Format, PageText, Refusal, Slot};

#[cfg(feature = "test-counters")]
thread_local! {
    pub(crate) static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Where the reader took its answer from (`doc::parse_outlined`): the
/// physical layer it read ([`tine_text::Layout`], whose answers it derefs to)
/// and how many of its lines are the pre-block. LF, CRLF and lone-CR lines
/// share line indices, so offsets in the reader's LF text map to native bytes
/// by line.
#[derive(Debug)]
pub struct SourceMap {
    page: tine_text::Layout,
    /// Lines of the pre-block.
    pre_block: usize,
}

impl std::ops::Deref for SourceMap {
    type Target = tine_text::Layout;
    fn deref(&self) -> &tine_text::Layout {
        &self.page
    }
}

impl SourceMap {
    /// The map of `page` as the reader read it, with `pre_block` lines of
    /// pre-block. O(1).
    pub(crate) fn new(page: PageText<'_>, pre_block: usize) -> Self {
        Self {
            page: page.into_layout(),
            pre_block,
        }
    }
    /// The lines of the pre-block.
    pub fn pre_block(&self) -> std::ops::Range<usize> {
        0..self.pre_block
    }
    /// The native byte of offset `at` in the reader's text of the pre-block
    /// (`block` none) or of block `block`'s `raw`. O(log lines).
    pub fn native(&self, block: Option<usize>, at: usize) -> usize {
        let lines = block.map_or(self.pre_block(), |n| self.block(n));
        self.to_file(lines, at)
    }
}

/// The physical layer of `text` with one block per header line, or why the
/// page has none. One bounded lsdoc outline parse, O(page bytes).
pub(crate) fn page(text: &str, format: Format) -> Result<PageText<'_>, Refusal> {
    page_lf(text, &tine_text::lf_form(text), format)
}

/// [`page`] for a caller holding `lf`, the LF form of `text`.
fn page_lf<'a>(text: &'a str, lf: &str, format: Format) -> Result<PageText<'a>, Refusal> {
    #[cfg(feature = "test-counters")]
    READS.with(|n| n.set(n.get() + 1));
    PageText::read(text, lf, format)
}

/// [`page`] of `text` (whose LF form is `lf`), or (with a diagnostic) the
/// whole text as the pre-block when the outline is not representable.
pub(crate) fn page_or_preamble<'a>(text: &'a str, lf: &str, format: Format) -> PageText<'a> {
    page_lf(text, lf, format).unwrap_or_else(|refusal| {
        tine_base::diag_line::diagnostic_line(match refusal {
            Refusal::Invalid => "page outline events invalid; shown as page text",
            Refusal::Unowned => "page outline not owned by lsdoc; shown as page text",
            Refusal::SharedLine => "page outline has two blocks on one line; shown as page text",
        });
        PageText::preamble_only(text, format)
    })
}

/// The block-opening lines of `text`, in source order. `Err` names why no
/// outline is representable.
pub(crate) fn headers(text: &str, format: Format) -> Result<Vec<Slot>, Refusal> {
    page(text, format).map(|page| page.slots().to_vec())
}

/// Byte offset of the first block-opening line of `text`, or `None` when
/// there is none or the outline is not representable: `doc::parse`/
/// `org::parse_org` then read the whole text as the preamble. Silent (the
/// page parse reports refusals).
pub(crate) fn first_header_start(text: &str, format: Format) -> Option<usize> {
    page(text, format).ok()?.block_start(0)
}

/// Headers, or none (with a diagnostic) when the outline is not representable.
pub(crate) fn headers_or_none(text: &str, format: Format) -> Vec<Slot> {
    page_or_preamble(text, &tine_text::lf_form(text), format)
        .slots()
        .to_vec()
}

/// The blocks of `page`, one per slot: its content, nested by level.
pub(crate) fn blocks(page: &PageText<'_>, is_org: bool) -> Vec<DocBlock> {
    let flat = (0..page.slots().len()).map(|n| {
        let mut block = DocBlock::new(page.content(page.block(n)));
        block.is_org = is_org;
        (page.slots()[n].level, block)
    });
    build_tree(flat.collect())
}

/// Nest a source-order `(level, block)` list: each block goes under the
/// nearest earlier block of a smaller level. Iterative, O(blocks).
fn build_tree(flat: Vec<(u32, DocBlock)>) -> Vec<DocBlock> {
    fn attach(stack: &mut [(u32, DocBlock)], roots: &mut Vec<DocBlock>, done: DocBlock) {
        match stack.last_mut() {
            Some((_, parent)) => parent.children.push(done),
            None => roots.push(done),
        }
    }
    let mut roots = Vec::new();
    let mut stack: Vec<(u32, DocBlock)> = Vec::new();
    for (level, block) in flat {
        while stack.last().is_some_and(|(open, _)| *open >= level) {
            let (_, done) = stack.pop().expect("checked nonempty");
            attach(&mut stack, &mut roots, done);
        }
        stack.push((level, block));
    }
    while let Some((_, done)) = stack.pop() {
        attach(&mut stack, &mut roots, done);
    }
    roots
}

/// Whether lsdoc reads `line`, alone, as an unbulleted Markdown heading.
pub(crate) fn is_unbulleted_heading_line(line: &str) -> bool {
    !line.contains(['\n', '\r'])
        && tine_text::bound::parse_outline_bounded(line, false).is_some_and(|events| {
            matches!(events.as_slice(), [only]
                if only.kind == lsdoc::OutlineHeaderKind::MarkdownUnbulletedAtxHeading
                    && only.header_start == 0)
        })
}

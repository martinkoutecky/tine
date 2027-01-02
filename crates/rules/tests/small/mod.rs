//! Small pages for tests, written as outlines: a line for each block, two blanks for each depth.
#![allow(dead_code)]
use rules::{Block, BlockId, Edit, Fate, Letters, Page, PageId, Pages, Run, Spot, Stamp, Stamps, Standing, apply};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub(crate) const PAGE: PageId = PageId(Stamp::new(0, 1));
pub(crate) const OTHER: PageId = PageId(Stamp::new(0, 2));

/// As read from a file: the letters of a block are one run. Different pages of a test have different first letters.
pub(crate) fn page(id: PageId, outline: &str) -> Page {
    let mut stamps = Stamps::given(Run::new(Stamp::new(1, id.0.count() as u32 * 1_000_000), 1_000_000));
    let mut row = vec![Arc::new(Block::new(stamps.block(), 0, String::new(), id.0))];
    for line in outline.lines() {
        let text = line.trim_start();
        let depth = (line.len() - text.len()) / 2;
        row.push(Arc::new(Block::new(stamps.block(), depth as u16, text.to_owned(), stamps.take(text.len()).first)));
    }
    Page::of(id, "test".to_owned(), rules::Kind::Markdown, row)
}

pub(crate) fn pages(outline: &str) -> Pages {
    let mut pages = Pages::default();
    pages.put(Arc::new(page(PAGE, outline)));
    pages
}

/// The outline of what stands on the page.
pub(crate) fn shown(pages: &Pages, id: PageId) -> String {
    let lines = pages.get(id).unwrap().blocks().map(|b| format!("{}{}\n", "  ".repeat(b.depth.into()), b.text()));
    lines.collect()
}

/// The block with this text.
pub(crate) fn block(pages: &Pages, text: &str) -> Arc<Block> {
    let found = pages.iter().flat_map(|p| p.blocks()).find(|b| b.text() == text);
    found.unwrap_or_else(|| panic!("no block {text:?}")).clone()
}
pub(crate) fn id(pages: &Pages, text: &str) -> BlockId {
    block(pages, text).id
}

/// `ab|cd`: the spot between, in the block `abcd` of the page `PAGE`.
pub(crate) fn spot(pages: &Pages, text: &str) -> Spot {
    let block = block(pages, &text.replace('|', ""));
    Spot { page: PAGE, block: block.id, behind: block.behind(text.find('|').unwrap()) }
}

/// `a[bc]d`: the letters between, in the block `abcd` of the page `PAGE`.
pub(crate) fn letters(pages: &Pages, text: &str) -> Letters {
    let block = block(pages, &text.replace(['[', ']'], ""));
    Letters { page: PAGE, block: block.id, runs: block.letters(text.find('[').unwrap()..text.find(']').unwrap() - 1) }
}

pub(crate) fn done(pages: &Pages, changes: impl Into<Vec<rules::Change>>) -> Pages {
    let pages = apply(pages, &Edit(changes.into()));
    check(&pages);
    pages
}

/// What always holds, whatever was done.
pub(crate) fn check(pages: &Pages) {
    let (mut blocks, mut letters) = (HashSet::new(), HashMap::new());
    for page in pages.iter() {
        assert!(page.head().is_here() && page.head().depth == 0);
        let mut deepest = 0;
        for block in page.row() {
            if block.is_here() && block.id != page.head().id {
                assert!(block.depth <= deepest, "too deep: {:?}", block.text());
                deepest = block.depth + 1;
            }
            if !matches!(block.standing, Standing::Moved(_)) {
                assert!(blocks.insert(block.id), "a block stands twice");
            }
            let mut standing = 0;
            for stretch in block.stretches() {
                assert!(stretch.run.len > 0);
                match &stretch.fate {
                    Fate::Stands => standing += stretch.run.len as usize,
                    Fate::Erased(text) | Fate::Hidden(text) => assert_eq!(text.len(), stretch.run.len as usize),
                    Fate::Taken(_) => continue,
                }
                for n in 0..stretch.run.len {
                    assert!(letters.insert(stretch.run.first.plus(n), block.id).is_none(), "a letter stands twice");
                }
            }
            assert_eq!(standing, block.text().len(), "each letter has a stamp");
        }
    }
}

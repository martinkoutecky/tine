//! A Tine with one page and one file, and somebody who types on it.
use crate::adopt::{adopt, adopted};
use crate::join::Goal;
use crate::steps::steps;
use crate::{Seen, Version, shown, take_in, with_all_lines};
use acts::Told;
use page::{Kind, read};
use rules::{Block, Change, Edit, Fresh, Letters, Page, PageId, Pages, Place, Run, Spot, Stamp, Stamps, apply};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

const PAGE: PageId = PageId(Stamp::new(0, 0));
const OTHER: PageId = PageId(Stamp::new(0, u32::MAX - 1));

pub(crate) struct Device {
    pages: Pages,
    versions: Vec<Version>,
    came: HashMap<String, Arc<Page>>,
    files: Stamps,
    pub(crate) hand: Stamps,
    file: String,
    pub(crate) told: Vec<Told>,
    pub(crate) kept: Vec<String>,
    pub(crate) old: Vec<String>,
}

pub(crate) fn text_of(row: &[Arc<Block>]) -> String {
    let line = |b: &Arc<Block>| format!("{}- {}\n", "\t".repeat(b.depth.into()), b.text().replace('\n', "\n  "));
    let head = Some(row[0].text()).filter(|h| !h.is_empty()).map(|h| format!("{h}\n")).unwrap_or_default();
    head + &row[1..].iter().filter(|b| b.is_here()).map(line).collect::<String>()
}

/// For signs that stand around hidden lines only while one looks at them.
const UNUSED: u32 = 99;

/// What comes from a file, as it is on the page.
fn on_page(row: &[Arc<Block>]) -> Vec<Arc<Block>> {
    page::on_page(row, Kind::Markdown, page::Quiet::USUAL)
}

impl Device {
    /// `writer`: his number as a maker of letters.
    pub(crate) fn of(writer: u32, text: &str) -> Self {
        let mut files = Stamps::given(Run::new(Stamp::new(0, 1), u32::MAX >> 1));
        let row = read(text.as_bytes(), Kind::Markdown, &mut files).row;
        let mut pages = Pages::default();
        pages.put(Arc::new(Page::of(PAGE, "a".into(), "pages/a.md", on_page(&row))));
        let file = text_of(&row);
        let first = Version { row, ours: false, age: Duration::ZERO };
        let (versions, hand) = (vec![first], Stamps::of(writer));
        Device { pages, versions, came: HashMap::new(), files, hand, file, told: vec![], kept: vec![], old: vec![] }
    }
    pub(crate) fn without_a_file(writer: u32) -> Self {
        let mut device = Self::of(writer, "");
        device.versions[0].row.clear();
        device
    }
    pub(crate) fn page(&self) -> &Arc<Page> {
        self.pages.get(PAGE).unwrap()
    }
    pub(crate) fn text(&self) -> String {
        text_of(&self.in_file())
    }
    /// The blocks that stand on the page, with all their lines.
    fn in_file(&self) -> Vec<Arc<Block>> {
        shown(self.page(), &mut Stamps::of(UNUSED)).0.with_head().cloned().collect()
    }
    /// What the user makes of the page, word by word.
    pub(crate) fn edit(&mut self, text: &str) {
        let new = read(text.as_bytes(), Kind::Markdown, &mut self.hand).row;
        let goal = |line| Goal { line, is_here: true };
        let page = self.page().clone();
        let (edit, ()) = with_all_lines(&page, page::Quiet::USUAL, &mut self.hand, |page, _| {
            let here: Vec<_> = page.with_head().cloned().collect();
            let goals: Vec<Goal> = adopted(&here, &new).row.into_iter().map(goal).collect();
            (steps(page, &goals), ())
        });
        self.pages = apply(&self.pages, &edit);
        assert_eq!(self.text(), text_of(&new));
    }
    pub(crate) fn moves_to_another_page(&mut self, block: rules::BlockId) {
        self.pages.put(Arc::new(Page::of(
            OTHER,
            "b".into(),
            Kind::Markdown,
            read(b"", Kind::Markdown, &mut self.files).row,
        )));
        let place = Place { page: OTHER, under: None, after: None };
        self.pages = apply(&self.pages, &Edit(vec![Change::Move { page: PAGE, roots: vec![block], place }]));
    }
    /// A block with this text, read from the file of another page, is moved to the end of this one.
    pub(crate) fn moves_back(&mut self, block: rules::BlockId) {
        let place = Place { page: PAGE, under: None, after: None };
        self.pages = apply(&self.pages, &Edit(vec![Change::Move { page: OTHER, roots: vec![block], place }]));
    }
    pub(crate) fn moves_here(&mut self, text: &str) {
        let row = read(format!("- {text}\n").as_bytes(), Kind::Markdown, &mut self.files).row;
        let block = row[1].id;
        self.pages.put(Arc::new(Page::of(OTHER, "b".into(), Kind::Markdown, row)));
        let last = self.page().blocks().rfind(|b| b.depth == 0).map(|b| b.id);
        let place = Place { page: PAGE, under: None, after: last };
        self.pages = apply(&self.pages, &Edit(vec![Change::Move { page: OTHER, roots: vec![block], place }]));
    }
    /// Backspace at the start of the lower one.
    pub(crate) fn joins(&mut self, upper: rules::BlockId, lower: rules::BlockId) {
        let (up, low) = (self.page().block(upper).unwrap(), self.page().block(lower).unwrap());
        let letters = Letters { page: PAGE, block: lower, runs: low.letters(0..low.text().len()) };
        let to = Spot { page: PAGE, block: upper, behind: up.behind(up.text().len()) };
        let edit = vec![Change::Take { letters, to }, Change::Remove { page: PAGE, blocks: vec![lower] }];
        self.pages = apply(&self.pages, &Edit(edit));
    }
    /// Enter behind so many letters of the last block: what is only remembered there goes along.
    pub(crate) fn splits_last(&mut self, at: usize) {
        let page = self.page().clone();
        let block = page.blocks().last().unwrap();
        let (spot, id) = (Spot { page: PAGE, block: block.id, behind: block.behind(at) }, self.hand.block());
        let fresh = Fresh { id, depth: 0, first: id.0, text: String::new() };
        let place = Place { page: PAGE, under: None, after: Some(block.id) };
        let letters = Letters { page: PAGE, block: block.id, runs: block.all_behind(spot.behind) };
        let to = Spot { page: PAGE, block: id, behind: None };
        let edit = vec![Change::Put { place, blocks: vec![fresh] }, Change::Take { letters, to }];
        self.pages = apply(&self.pages, &Edit(edit));
    }
    /// Behind the last letter of the text before the first bullet.
    pub(crate) fn types_in_the_head(&mut self, text: &str) {
        let head = self.page().head().clone();
        let spot = Spot { page: PAGE, block: head.id, behind: head.behind(head.text().len()) };
        let first = self.hand.take(text.len()).first;
        self.pages = apply(&self.pages, &Edit(vec![Change::Type { spot, first, text: text.into() }]));
    }
    pub(crate) fn erases_blank(&mut self, at: usize) {
        let block = self.page().blocks().next().unwrap();
        let letters = Letters { page: PAGE, block: block.id, runs: block.letters(at..at + 1) };
        self.pages = apply(&self.pages, &Edit(vec![Change::Erase { letters }]));
    }
    /// Redo of what was typed in the first block and taken back.
    pub(crate) fn has_again_what_went(&mut self) {
        let block = self.page().blocks().next().unwrap().clone();
        let went = block.stretches().iter().filter(|s| matches!(s.fate, rules::Fate::Erased(_))).map(|s| s.run);
        let letters = vec![Letters { page: PAGE, block: block.id, runs: went.collect() }];
        self.pages = apply(&self.pages, &Edit(vec![Change::Wake { page: PAGE, blocks: vec![], letters }]));
    }
    /// All letters of the block are new ones.
    pub(crate) fn retypes(&mut self, block: rules::BlockId, text: &str) {
        let old = self.page().block(block).unwrap();
        let letters = rules::Letters { page: PAGE, block, runs: old.letters(0..old.text().len()) };
        let first = self.hand.take(text.len()).first;
        let typed = Change::Type { spot: Spot { page: PAGE, block, behind: None }, first, text: text.into() };
        self.pages = apply(&self.pages, &Edit(vec![typed, Change::Erase { letters }]));
    }
    /// The page and its file go, and come again as they were.
    pub(crate) fn is_away_for_a_while(&mut self) {
        let last = self.versions.last().unwrap().clone();
        self.versions.extend([Version { row: vec![], ..last.clone() }, last]);
    }
    /// What he had written last comes once more, as what an errand of ours has swapped out (D3).
    pub(crate) fn has_swapped_out_what_he_wrote(&mut self) {
        let page = self.page().clone();
        let row = self.versions.last().unwrap().row.clone();
        let new = read(text_of(&row).as_bytes(), Kind::Markdown, &mut self.files).row;
        let read = Some(self.versions.len() - 1);
        let seen = Seen {
            quiet: page::Quiet::USUAL,
            page: &page,
            versions: &self.versions,
            new: &new,
            read,
            before: None,
            young: Duration::from_secs(600),
        };
        self.pages = apply(&self.pages, &take_in(&seen, &mut self.files).edit);
    }
    pub(crate) fn finds(&mut self, text: &str) {
        let new = read(text.as_bytes(), Kind::Markdown, &mut self.files).row;
        let text = text_of(&new);
        self.file.clone_from(&text);
        if self.versions.last().is_some_and(|v| !v.row.is_empty() && text == text_of(&v.row)) {
            return;
        }
        let page = self.page().clone();
        let before = self.came.get(&text).map(|p| &**p);
        let seen = Seen {
            quiet: page::Quiet::USUAL,
            page: &page,
            versions: &self.versions,
            new: &new,
            read: None,
            before,
            young: Duration::from_secs(600),
        };
        let taken = take_in(&seen, &mut self.files);
        let after = apply(&self.pages, &taken.edit);
        assert_eq!(text_of(&taken.base), text, "the base is his text");
        self.pages = after;
        self.old.extend(taken.old.clone());
        self.told.extend(taken.told);
        self.kept.extend(taken.kept);
        if self.text() != text || !taken.old.is_empty() {
            self.came.insert(text.clone(), self.page().clone());
        }
        // the same file once more changes nothing
        let base = [Version { row: taken.base.clone(), ours: false, age: Duration::ZERO }];
        let once_more = Seen {
            quiet: page::Quiet::USUAL,
            page: self.page(),
            versions: &base,
            new: &new,
            read: Some(0),
            before: None,
            young: Duration::from_secs(600),
        };
        let once_more = apply(&self.pages, &take_in(&once_more, &mut self.files.clone()).edit);
        assert_eq!(once_more.get(PAGE).unwrap().row(), self.page().row(), "{text:?} came once more");
        self.versions.push(Version { row: taken.base, ours: false, age: Duration::ZERO });
    }
    /// The page as it is read from the versions: nothing else is remembered.
    pub(crate) fn starts_again(&mut self) {
        self.came.clear();
        let text = self.text();
        let mut typed = Stamps::of(self.hand.take(1).first.writer() + 10);
        let text_of_version = |v: &Version| (!v.row.is_empty()).then(|| text_of(&v.row));
        let texts: Vec<_> =
            self.versions.iter().map(|v| (text_of_version(v), v.ours)).chain([(Some(text), true)]).collect();
        let mut rows: Vec<Vec<Arc<Block>>> = vec![];
        for (text, ours) in texts {
            let stamps = if ours { &mut typed } else { &mut self.files };
            let row = text.map(|text| read(text.as_bytes(), Kind::Markdown, stamps).row).unwrap_or_default();
            let last = rows.last().filter(|r| !r.is_empty() && !row.is_empty());
            rows.push(last.map_or(row.clone(), |last| adopt(last, &row)));
        }
        self.pages.put(Arc::new(Page::of(PAGE, "a".into(), "pages/a.md", on_page(&rows.pop().unwrap()))));
        self.versions.iter_mut().zip(rows).for_each(|(version, row)| version.row = row);
    }
    pub(crate) fn save(&mut self) -> String {
        if self.text() != self.file {
            self.file = self.text();
            let row = self.in_file();
            let seen =
                |b: &Arc<Block>| Arc::new(Block::of(b.id, b.depth, b.text().into(), b.letters(0..b.text().len())));
            self.versions.push(Version { row: row.iter().map(seen).collect(), ours: true, age: Duration::ZERO });
        }
        self.file.clone()
    }
}

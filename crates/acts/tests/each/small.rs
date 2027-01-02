//! A small graph for tests: pages written as Markdown, wishes done on them, and the pages as Markdown again.
use super::back::there_and_back;
use acts::{
    Cursor, Edited, Expects, Given, MayChange, Outcome, Reason, Seen, Told, What, Who, Wish, World, act, has_own_text,
};
use page::{Answer, Day, Directory, Look, Moment, PropertyName, Settings, card_of, print_of, read, write};
use rules::{Block, BlockId, Letters, Page, PageId, Pages, Place, Spot, Stamp, Stamps, apply};
use std::sync::Arc;

pub(crate) const A: &str = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";
pub(crate) const B: &str = "6a3f0c1e-0002-4c2b-9d5a-7e10b2c40002";
pub(crate) const BEDS: &str =
    "- Beds\n\t- Dig\n\t  depth:: 30\n\t- Paths\n\t\t- gravel\n\t\t- edging\n\t- Plant\n- Shed\n";
pub(crate) const PAGE: PageId = PageId(Stamp::new(0, 1));
pub(crate) const OTHER: PageId = PageId(Stamp::new(0, 2));
/// The day that is to begin: an empty page.
pub(crate) const DAY: PageId = PageId(Stamp::new(0, 4));

pub(crate) struct Graph {
    pub(crate) pages: Pages,
    pub(crate) directory: Directory,
    pub(crate) settings: Settings,
    pub(crate) stamps: Stamps,
    pub(crate) cursor: Cursor,
    pub(crate) told: Vec<Told>,
    pub(crate) time: Moment,
    pub(crate) from: Who,
    /// The root of the section (C15).
    pub(crate) within: Option<BlockId>,
    /// Those on which the hand of `law.rs` acts: also in the graph of `authority/tests/whole_take.rs`, which has other numbers.
    pub(crate) page: PageId,
    pub(crate) other: PageId,
    pub(crate) day: PageId,
}

pub(crate) fn as_page(id: PageId, path: &str, source: &str, stamps: &mut Stamps) -> Page {
    let kind = page::Kind::of(path).unwrap();
    let row = page::on_page(&read(source.as_bytes(), kind, stamps).row, kind, page::Quiet::USUAL);
    let name = Directory::new(&Settings::default()).name_of_file(path);
    Page::of(id, name, path, row)
}

impl Graph {
    pub(crate) fn of(source: &str) -> Self {
        Graph::at("pages/a.md", source)
    }
    pub(crate) fn at(path: &str, source: &str) -> Self {
        let settings = Settings { later_now: false, ..Settings::default() };
        let time = Moment { day: Day::new(2026, 7, 7).unwrap(), hour: 14, minute: 30, second: 5 };
        let mut graph = Graph {
            pages: Pages::default(),
            directory: Directory::new(&settings),
            settings,
            stamps: Stamps::of(8),
            cursor: Cursor::Stays,
            told: vec![],
            time,
            from: Who::Me,
            within: None,
            page: PAGE,
            other: OTHER,
            day: DAY,
        };
        graph.and(PAGE, path, source);
        graph
    }
    /// One page more.
    pub(crate) fn and(&mut self, id: PageId, path: &str, source: &str) {
        let count = self.pages.iter().count() as u32;
        let page = as_page(
            id,
            path,
            source,
            &mut Stamps::given(rules::Run::new(Stamp::new(0, 1000 + count * 100_000), 100_000)),
        );
        self.directory.read(&page, card_of(&page));
        self.pages.put(Arc::new(page));
    }

    /// These properties are not to be shown, on the pages that are there and those that come.
    pub(crate) fn hides(&mut self, names: impl Iterator<Item = PropertyName>) {
        self.settings.quiet = page::Quiet(names.collect());
        for page in self.pages.iter().cloned().collect::<Vec<_>>() {
            let edit = page::hiding_anew(&page, &self.settings.quiet, &mut self.stamps);
            self.pages = apply(&self.pages, &edit);
        }
    }

    /// One that has no file, as only something names it.
    pub(crate) fn named(&mut self, id: PageId, name: &str) {
        self.and(id, &format!("journals/{name}.md"), "");
        let mut page = (**self.pages.get(id).unwrap()).clone();
        page.file = None;
        self.directory.read(&page, card_of(&page));
        self.pages.put(Arc::new(page));
    }

    pub(crate) fn wish(&mut self, what: What) -> Wish {
        let stamps = self.stamps.take(ENOUGH);
        let given = Given {
            time: self.time,
            stamps,
            cursor: Cursor::Stays,
            within: self.within,
            composition: None,
            pressed: None,
            links: vec![],
        };
        Wish {
            what,
            given,
            from: self.from.clone(),
            because_of: None,
            expects: Expects::Nothing,
            may_change: MayChange::Everything,
        }
    }
    pub(crate) fn outcome(&self, wish: &Wish) -> Outcome {
        done(&self.pages, &self.directory, &self.settings, wish)
    }
    pub(crate) fn takes(&mut self, wish: &Wish) {
        match self.outcome(wish) {
            Outcome::Edited(done) => {
                there_and_back(&self.pages, &self.directory, &self.settings, wish);
                self.has_not_to_wait(wish, &done);
                self.make(done);
            }
            other => panic!("{:?}: {other:?}", wish.what),
        }
    }
    /// An act over several files may wait (T17), and nothing of its wish is safe until it is done.
    fn has_not_to_wait(&self, wish: &Wish, done: &Edited) {
        let after = apply(&self.pages, &done.edit);
        let files = |pages: &Pages| pages.iter().map(|p| (p.id, p.file.clone())).collect::<Vec<_>>();
        let is_over_files = after.differing(&self.pages).len() > 1 || files(&after) != files(&self.pages);
        assert!(!(has_own_text(&wish.what) && is_over_files), "a text would have to wait: {:?}", wish.what);
    }
    pub(crate) fn make(&mut self, done: Edited) {
        let after = apply(&self.pages, &done.edit);
        let before = std::mem::replace(&mut self.pages, after);
        for page in self.pages.iter() {
            self.directory.change(before.get(page.id).unwrap(), page);
        }
        (self.cursor, self.told) = (done.cursor, done.told);
    }
    pub(crate) fn does(&mut self, what: What) {
        let wish = self.wish(what);
        self.takes(&wish);
    }
    pub(crate) fn refuses(&mut self, what: What) -> Reason {
        let wish = self.wish(what);
        match self.outcome(&wish) {
            Outcome::Refused(reason) => reason,
            other => panic!("{:?}: {other:?}", wish.what),
        }
    }

    pub(crate) fn text_of(&self, id: PageId) -> String {
        let page = self.pages.get(id).unwrap();
        let look = Look::new(page.kind());
        String::from_utf8(write(page, &look, &mut Stamps::of(20)).unwrap().bytes).unwrap()
    }
    pub(crate) fn text(&self) -> String {
        self.text_of(PAGE)
    }

    /// The block whose first line this is, and its page.
    pub(crate) fn found(&self, first_line: &str) -> (PageId, Arc<Block>) {
        let all = self.pages.iter().flat_map(|p| p.row().iter().filter(|b| b.is_here()).map(|b| (p.id, b.clone())));
        let is_it = |b: &Block| b.text().lines().next().unwrap_or_default() == first_line;
        all.into_iter()
            .filter(|(_, b)| is_it(b))
            .last()
            .unwrap_or_else(|| panic!("no {first_line:?} in {}", self.text()))
    }
    pub(crate) fn id(&self, first_line: &str) -> BlockId {
        self.found(first_line).1.id
    }
    /// `ab|cd`: the spot between, in the block that begins with the line `abcd`.
    pub(crate) fn spot(&self, line: &str) -> Spot {
        let (page, block) = self.found(&line.replace('|', ""));
        Spot { page, block: block.id, behind: block.behind(line.find('|').unwrap()) }
    }
    /// The same, given the whole text of the block.
    pub(crate) fn spot_in(&self, text: &str) -> Spot {
        let (page, block) = self.found(text.replace('|', "").lines().next().unwrap());
        assert!(block.text().starts_with(&text.replace('|', "")), "{:?}", block.text());
        Spot { page, block: block.id, behind: block.behind(text.find('|').unwrap()) }
    }
    pub(crate) fn letters(&self, line: &str) -> Letters {
        let (page, block) = self.found(&line.replace(['[', ']'], ""));
        Letters { page, block: block.id, runs: block.letters(line.find('[').unwrap()..line.find(']').unwrap() - 1) }
    }
    pub(crate) fn seen(&self, lines: &[&str]) -> Vec<Seen> {
        let seen = |line: &&str| {
            let (page, block) = self.found(line);
            Seen { block: block.id, print: print_of(&block, self.pages.get(page).unwrap().kind()) }
        };
        lines.iter().map(seen).collect()
    }
    /// The page with `|` where the cursor is.
    pub(crate) fn with_cursor(&self) -> String {
        let Cursor::At(spot) = self.cursor else { panic!("{:?}", self.cursor) };
        let mut graph = Graph {
            pages: self.pages.clone(),
            directory: Directory::default(),
            settings: self.settings.clone(),
            stamps: Stamps::of(30),
            told: vec![],
            cursor: Cursor::Stays,
            from: self.from.clone(),
            ..*self
        };
        graph.does(What::Type(acts::Type { spot, text: "|".to_owned(), instead_of: None }));
        graph.text()
    }
    pub(crate) fn links_to(&self, id: &str) -> usize {
        let Answer::Is(who) = self.directory.who_refers(&id.into()) else { panic!() };
        who.len()
    }
}

/// More than any act here takes.
pub(crate) const ENOUGH: usize = 1 << 20;

/// As the core does it: what the act asks for is looked up.
pub(crate) fn done(pages: &Pages, directory: &Directory, settings: &Settings, wish: &Wish) -> Outcome {
    let home = |page: &rules::Page| match directory.file_for(&page.name) {
        page::FileFor::Free(file) => Some(file),
        page::FileFor::Taken(_) | page::FileFor::LeftOut => None,
    };
    let world = World {
        pages,
        directory: Some(directory),
        settings,
        stamps: None,
        uses: None,
        gone: None,
        shut: &[],
        home: Some(&home),
    };
    match act(world, wish) {
        Outcome::Seeks(seek) => act(World { uses: Some(&seek.everywhere(pages)), ..world }, wish),
        outcome => outcome,
    }
}

/// The outline, the wish that is made for it, and the outline after.
pub(crate) fn makes(before: &str, what: impl Fn(&Graph) -> What, after: &str) {
    let mut g = Graph::of(before);
    g.does(what(&g));
    assert_eq!(g.text(), after, "{before:?}");
}

/// The outline, the wish, and why it is refused.
pub(crate) fn cannot(before: &str, what: impl Fn(&Graph) -> What, reason: Reason) {
    let mut g = Graph::of(before);
    assert_eq!(g.refuses(what(&g)), reason, "{before:?}");
}

/// The first line of a block after a wish about it.
pub(crate) fn state_after(line: &str, what: impl Fn(BlockId) -> What) -> String {
    let mut g = Graph::of(&format!("- {line}\n"));
    g.does(what(g.id(line)));
    g.text().lines().next().unwrap().trim_start_matches("- ").to_owned()
}

pub(crate) fn place(under: Option<BlockId>, after: Option<BlockId>) -> Place {
    Place { page: PAGE, under, after }
}

pub(crate) fn with_ids(text: &str) -> String {
    text.replace('A', A).replace('B', B)
}

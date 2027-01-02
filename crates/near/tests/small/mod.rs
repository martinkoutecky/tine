//! A core that does one wish after the other, and screens that draw what `near` tells them.
#![allow(dead_code)]
use acts::{Accepted, Answers, Hello, News, Outcome, PageNews, Refused, Sender, What, Who, World, act};
use near::{Brought, Caret, Done, Embed, Near, PasteAs, Pastes, Row, RowState, Shown, Submission};
use page::{Day, Directory, Kind, Moment, Settings, card_of, in_file, on_page, read};
use rules::{BlockId, Page, PageId, Pages, Run, Spot, Stamp, Stamps, TYPED_NOW, apply};
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) const PAGE: PageId = PageId(Stamp::new(0, 1));
pub(crate) const OTHER: PageId = PageId(Stamp::new(0, 2));
pub(crate) const ME: Sender = Sender { log: 1, count: 1 };
pub(crate) const YOU: Sender = Sender { log: 1, count: 2 };

pub(crate) fn now() -> Moment {
    Moment { day: Day::new(2026, 7, 7).unwrap(), hour: 14, minute: 30, second: 5 }
}

pub(crate) struct Core {
    pub(crate) pages: Pages,
    pub(crate) directory: Directory,
    pub(crate) settings: Settings,
    pub(crate) revision: u64,
    stamps: Stamps,
}

impl Core {
    pub(crate) fn of(sources: &[&str]) -> Self {
        let settings = Settings { later_now: false, ..Settings::default() };
        let mut core = Core {
            pages: Pages::default(),
            directory: Directory::new(&settings),
            settings,
            stamps: Stamps::of(TYPED_NOW),
            revision: 0,
        };
        for (i, source) in sources.iter().enumerate() {
            let n = 1 + i as u32;
            let mut stamps = Stamps::given(Run::new(Stamp::new(0, 100_000 * n), 100_000));
            let row =
                on_page(&read(source.as_bytes(), Kind::Markdown, &mut stamps).row, Kind::Markdown, page::Quiet::USUAL);
            let page = Page::of(PageId(Stamp::new(0, n)), format!("p{n}"), &*format!("pages/p{n}.md"), row);
            core.directory.read(&page, card_of(&page));
            core.pages.put(Arc::new(page));
        }
        core
    }
    pub(crate) fn hello(&self, sender: Sender) -> Hello {
        Hello { sender, writer: TYPED_NOW + 1 + sender.count, settings: self.settings.clone(), renames: 0 }
    }
    pub(crate) fn page(&self, id: PageId) -> News {
        let page = self.pages.get(id).unwrap().clone();
        News::Page(PageNews { revision: self.revision, page, read_only: None, unread: false })
    }
    /// Does a wish; the answer goes to every window.
    pub(crate) fn take(&mut self, sender: Sender, wish: &Submission) -> News {
        let answers = Answers::Wish { sender, number: wish.number };
        let world = World {
            stamps: Some(&self.stamps),
            pages: &self.pages,
            directory: Some(&self.directory),
            settings: &self.settings,
            uses: None,
            gone: None,
            shut: &[],
            home: None,
        };
        match act(world, &wish.wish) {
            Outcome::Edited(done) => {
                let after = apply(&self.pages, &done.edit);
                for page in after.iter() {
                    self.directory.change(self.pages.get(page.id).unwrap(), page);
                }
                self.pages = after;
                self.every_stamp_once();
                self.revision += 1;
                News::Accepted(Accepted {
                    revision: self.revision,
                    answers,
                    from: Who::Me,
                    because_of: None,
                    edit: done.edit,
                    whole: vec![],
                    cursor: done.cursor,
                    told: done.told,
                })
            }
            Outcome::Refused(reason) => News::Refused(Refused { answers, reason }),
            Outcome::NotHere | Outcome::Seeks(_) | Outcome::TooLate(_) => panic!("the core has everything: {wish:?}"),
        }
    }
    /// Two letters of one stamp are one to Undo, to a join and to the cursor.
    fn every_stamp_once(&self) {
        let blocks = self.pages.iter().flat_map(|p| p.blocks().cloned().collect::<Vec<_>>());
        let stamps: Vec<Stamp> = blocks
            .flat_map(|b| b.letters(0..b.text().len()))
            .flat_map(|run| (0..run.len).map(move |i| run.first.plus(i)))
            .collect();
        let once: std::collections::HashSet<&Stamp> = stamps.iter().collect();
        assert_eq!(once.len(), stamps.len(), "a stamp stands twice: {:?}", self.pages);
    }
    /// Without ids, folds and hours.
    pub(crate) fn visible(&self, id: PageId) -> String {
        self.pages.get(id).unwrap().blocks().map(|b| page::visible(b, Kind::Markdown) + "\n").collect()
    }
    /// As it is in the file; also what stands in its head.
    pub(crate) fn whole(&self, id: PageId) -> String {
        in_file(self.pages.get(id).unwrap())[0].text().to_owned() + "\n" + &self.text(id)
    }
    pub(crate) fn text(&self, id: PageId) -> String {
        let line = |b: &Arc<rules::Block>| format!("{}{}\n", "\t".repeat(b.depth.into()), b.text().replace('\n', "/"));
        in_file(self.pages.get(id).unwrap())[1..].iter().map(line).collect()
    }
}

/// A window whose screen does only what it is told.
pub(crate) struct Screen {
    pub(crate) near: Near,
    pub(crate) me: Sender,
    pub(crate) rows: BTreeMap<u32, Vec<Row>>,
    pub(crate) caret: Option<Caret>,
    pub(crate) out: Vec<Submission>,
    pub(crate) last: Shown,
    embeds: Vec<Embed>,
    draws: usize,
}

impl Screen {
    pub(crate) fn of(core: &Core, me: Sender, pages: &[PageId]) -> Self {
        let near = Near::new(core.hello(me));
        let mut screen = Screen {
            near,
            me,
            rows: BTreeMap::new(),
            caret: None,
            out: vec![],
            last: Shown::default(),
            embeds: vec![],
            draws: 0,
        };
        for page in pages {
            let section = screen.near.show(*page);
            screen.rows.insert(section, vec![]);
        }
        for page in screen.near.pages() {
            screen.hear(core.page(page));
        }
        screen
    }
    /// A window whose first section is the block with this text, and what is under it; and after it these pages.
    pub(crate) fn of_block(core: &Core, me: Sender, page: PageId, text: &str, pages: &[PageId]) -> Self {
        let mut screen = Screen::of(core, me, &[]);
        let held = core.pages.get(page).unwrap();
        let block = held.blocks().find(|b| b.text() == text).unwrap().id;
        let section = screen.near.show_block(page, block);
        screen.rows.insert(section, vec![]);
        for page in pages {
            let section = screen.near.show(*page);
            screen.rows.insert(section, vec![]);
        }
        for page in screen.near.pages() {
            screen.hear(core.page(page));
        }
        screen
    }
    pub(crate) fn hear(&mut self, news: News) {
        // it comes as text
        let shown = self.near.hear(serde_json::from_str(&serde_json::to_string(&news).unwrap()).unwrap());
        self.draw(shown);
    }
    /// A block of a page in a section of its own, as an answer shows it.
    pub(crate) fn shows_block(&mut self, page: PageId, block: BlockId) -> u32 {
        let section = self.near.show_block(page, block);
        self.rows.insert(section, self.near.rows(section));
        section
    }
    /// Only the words of a block, as a cell shows them, with the cursor behind them.
    pub(crate) fn writes_words_of(&mut self, page: PageId, block: BlockId) -> u32 {
        let section = self.near.show_words(page, block);
        self.rows.insert(section, self.near.rows(section));
        let at = self.rows[&section][0].text.encode_utf16().count();
        self.goes(Some(Caret { section, block, at }));
        section
    }
    pub(crate) fn answers_stand(&mut self) {
        let shown = self.near.answers_stand();
        self.draw(shown);
    }
    pub(crate) fn draw(&mut self, shown: Shown) {
        for change in &shown.rows {
            let rows = self.rows.get_mut(&change.section).unwrap();
            rows.splice(change.at..change.at + change.gone, change.rows.iter().cloned());
        }
        self.caret = shown.caret;
        let embeds = self.near.embeds().to_vec();
        assert!(shown.embeds || embeds == self.embeds, "the window was not told of other embeds");
        self.embeds = embeds;
        self.last = shown;
        for (section, rows) in &self.rows {
            assert_eq!(*rows, self.near.rows(*section), "the screen is not what near thinks it is");
        }
        // not each time: this makes all anew, and what is kept of what was kept has to be right too
        self.draws += 1;
        let wrong = if self.draws.is_multiple_of(3) { self.near.wrongly_kept() } else { vec![] };
        assert_eq!(wrong, [], "rows were not made again although what they are made of has changed");
        if let Some(caret) = self.caret {
            let row = self.row(caret);
            assert!(row.is_some_and(|r| caret.at <= r.text.encode_utf16().count()), "{caret:?} {:?}", self.rows);
        }
    }
    pub(crate) fn done(&mut self, done: Done) {
        self.out.extend(done.submit);
        self.draw(done.shown);
    }
    fn row(&self, at: Caret) -> Option<&Row> {
        self.rows.values().flatten().find(|r| (r.section, r.block) == (at.section, at.block))
    }
    /// The hand puts letters into a row, in place of others.
    pub(crate) fn types(&mut self, at: Caret, to: usize, text: &str) {
        let units: Vec<u16> = self.row(at).unwrap().text.encode_utf16().collect();
        let new = [&units[..at.at], &text.encode_utf16().collect::<Vec<_>>(), &units[to..]].concat();
        let done = self.near.typed(at, to, text, None, 0, now());
        let mut rows = self.rows.values_mut().flatten();
        let row = rows.find(|r| (r.section, r.block) == (at.section, at.block)).unwrap();
        row.text = String::from_utf16(&new).unwrap();
        self.done(done);
    }
    pub(crate) fn writes(&mut self, text: &str) {
        let at = self.caret.expect("a cursor");
        self.types(at, at.at, text);
    }
    pub(crate) fn wishes(&mut self, what: What) {
        let done = self.near.wish(what, acts::Expects::Nothing, self.caret.map(|c| c.section), &[], now());
        self.done(done);
    }
    /// What the screen does with a text that is pasted in place of a part of a row.
    pub(crate) fn pastes(&mut self, at: Caret, to: usize, text: &str, clip: Option<acts::Clip>) {
        match self.near.pasted(at, to, Brought { text: text.into(), web: None, clip, how: PasteAs::Usual }) {
            Some(Pastes::Letters(words)) => self.types(at, to, &words),
            Some(Pastes::Wish(what)) => self.wishes(what),
            None => panic!("no such row"),
        }
    }
    pub(crate) fn enters(&mut self) {
        let spot: Spot = self.near.spot(self.caret.unwrap()).unwrap();
        self.wishes(What::Enter(acts::Enter { spot }));
    }
    pub(crate) fn goes(&mut self, to: Option<Caret>) {
        let done = self.near.go(to, now());
        self.done(done);
    }
    pub(crate) fn goes_to_the_end(&mut self) {
        let done = self.near.write_at_end(1, now());
        self.done(done);
    }
    pub(crate) fn comes_to(&mut self, block: BlockId) {
        let done = self.near.enter(1, block, now());
        self.done(done);
    }
    /// `ab|c` in the first section: the place in the row `abc`.
    pub(crate) fn at(&self, text: &str) -> Caret {
        let at = text.find('|').unwrap();
        let all = &self.rows[&1];
        let row = all.iter().find(|r| r.text == text.replace('|', "")).unwrap_or_else(|| panic!("{text}: {all:?}"));
        Caret { section: 1, block: row.block, at: text[..at].encode_utf16().count() }
    }
    pub(crate) fn block(&self, text: &str) -> BlockId {
        self.at(&format!("{text}|")).block
    }
    pub(crate) fn sends(&mut self, core: &mut Core) -> Vec<News> {
        self.out.drain(..).map(|s| core.take(self.me, &s)).collect()
    }
    /// The first section, a line for each row, with the cursor.
    pub(crate) fn shows(&self) -> String {
        self.shows_in(1)
    }
    pub(crate) fn shows_in(&self, section: u32) -> String {
        let line = |r: &Row| {
            let mut units: Vec<u16> = r.text.encode_utf16().collect();
            if let Some(caret) = self.caret.filter(|c| (c.section, c.block) == (section, r.block)) {
                units.insert(caret.at, u16::from(b'|'));
            }
            let sign = match r.state {
                RowState::Block if r.folded => "+",
                RowState::Block => "-",
                RowState::Head => "=",
                RowState::Empty => "?",
                RowState::Removed => "x",
            };
            format!(
                "{}{sign} {}\n",
                "\t".repeat(r.depth.into()),
                String::from_utf16(&units).unwrap().replace('\n', "/")
            )
        };
        self.rows[&section].iter().map(line).collect()
    }
}

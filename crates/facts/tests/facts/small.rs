//! A small graph, written as files, that can be changed.
use facts::{Answer, Asked, Clock, Found, Lists, Name, Question, answer, ask};
use page::{Day, Directory, Kind, Moment, Settings, Snapshot, card_of, changes, read};
use rules::{Block, Page, PageId, Pages, Stamps};
use std::sync::Arc;

pub(crate) struct Small {
    pub(crate) graph: Snapshot,
    pub(crate) stamps: Stamps,
}

impl Small {
    pub(crate) fn of(files: &[(&str, &str)]) -> Small {
        Small::with(Settings::default(), files)
    }

    pub(crate) fn with(settings: Settings, files: &[(&str, &str)]) -> Small {
        let directory = Arc::new(Directory::new(&settings));
        let graph = Snapshot {
            revision: 1,
            pages: Pages::default(),
            directory,
            settings: Arc::new(settings),
            settings_broken: false,
            reading: false,
            not_read: vec![],
        };
        let mut small = Small { graph, stamps: Stamps::of(1) };
        for (path, text) in files {
            small.write(path, text);
        }
        small
    }

    pub(crate) fn page(&self, path: &str) -> Option<&Arc<Page>> {
        self.graph.pages.iter().find(|p| p.file.as_deref() == Some(path))
    }

    /// The file has this text now.
    pub(crate) fn write(&mut self, path: &str, text: &str) {
        let kind = Kind::of(path).unwrap();
        let row = page::on_page(&read(text.as_bytes(), kind, &mut self.stamps).row, kind, &self.graph.settings.quiet);
        let old = self.page(path).cloned();
        let id = old.as_ref().map_or_else(|| PageId(self.stamps.one()), |p| p.id);
        self.put(Page::of(id, self.graph.directory.name_of_file(path), path, row));
    }

    pub(crate) fn put(&mut self, page: Page) {
        match self.graph.pages.get(page.id) {
            Some(before) => {
                let changes = changes(before, &page);
                // as the authority does: else the lists would see another directory after every change, and none could stay old
                if !changes.is_nothing() {
                    Arc::make_mut(&mut self.graph.directory).take(&page, changes);
                }
            }
            None => Arc::make_mut(&mut self.graph.directory).read(&page, card_of(&page)),
        }
        self.graph.pages.put(Arc::new(page));
        self.graph.revision += 1;
    }

    /// The first block of the page says this now, and is the same block: so it is when somebody types in it.
    pub(crate) fn types(&mut self, path: &str, text: &str) {
        let page = self.page(path).unwrap().clone();
        let mut row = page.row().to_vec();
        let now = Block::new(row[1].id, row[1].depth, text.to_owned(), self.stamps.take(text.len()).first);
        row[1] = page::on_page(&[Arc::new(now)], page.kind(), &self.graph.settings.quiet).remove(0);
        self.put(page.with_row(row));
    }

    /// What the page of this name says of itself is this now.
    pub(crate) fn sets_head(&mut self, name: &str, text: &str) {
        let page = self.graph.pages.iter().find(|p| p.name == name).unwrap().clone();
        let mut row = page.row().to_vec();
        row[0] = Arc::new(Block::new(row[0].id, 0, text.to_owned(), self.stamps.take(text.len()).first));
        self.put(page.with_row(row));
    }

    pub(crate) fn remove(&mut self, page: PageId) {
        Arc::make_mut(&mut self.graph.directory).forget(page);
        self.graph.pages.remove(page);
        self.graph.revision += 1;
    }

    pub(crate) fn ask(&self, lists: &mut Lists, question: &Question) -> Answer {
        ask(&self.graph, clock(), lists, question, usize::MAX)
    }
}

/// The last answer to each, whatever was told before. `None`: one of them has none.
pub(crate) fn answers(graph: &Snapshot, clock: Clock, lists: &mut Lists, asked: &mut [Asked]) -> Option<Vec<Answer>> {
    asked.iter_mut().for_each(Asked::is_told_anew);
    let mut last = asked.iter().map(|_| None).collect::<Vec<_>>();
    told(graph, clock, lists, asked, &mut last);
    last.into_iter().collect()
}

/// `shown`: what whoever has asked was told last; it stands unless another answer comes. Answers how often one came.
pub(crate) fn told(
    graph: &Snapshot,
    clock: Clock,
    lists: &mut Lists,
    asked: &mut [Asked],
    shown: &mut [Option<Answer>],
) -> usize {
    let mut count = 0;
    answer(graph, clock, lists, &mut asked.iter_mut().collect::<Vec<_>>(), |i, answer| {
        shown[i] = Some(answer);
        count += 1;
    });
    count
}

/// Half past nine on the day of the examples, where clocks show Greenwich's time.
pub(crate) fn clock() -> Clock {
    let now = Moment { day: Day::new(2026, 12, 10).unwrap(), hour: 9, minute: 30, second: 0 };
    Clock { now, since_1970 }
}
fn since_1970(at: Moment) -> i64 {
    let start = Day::new(1970, 1, 1).unwrap();
    let days = (0..).step_by(1).find(|n| start.plus(*n) >= at.day).unwrap();
    1000 * (((days * 24 + i64::from(at.hour)) * 60 + i64::from(at.minute)) * 60 + i64::from(at.second))
}

pub(crate) fn names(answer: Answer) -> Vec<Name> {
    let Found::Names(names) = answer.rows else { panic!("these are no names") };
    names
}

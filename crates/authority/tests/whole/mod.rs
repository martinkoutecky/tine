//! A graph in a folder of its own, the running authority, and windows over `near` that do what a real one does.
#![allow(clippy::disallowed_methods)] // the test puts files where the store finds them
use authority::{Connection, KeptId, KeptText, News, PageId, Running, What};
use near::{Caret, Done, Near, Row, RowState, Shown};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(8);

pub(crate) struct Place {
    graph: PathBuf,
    drawers: PathBuf,
}

impl Place {
    pub(crate) fn new(files: &[(&str, &str)]) -> Self {
        static EVER: AtomicU32 = AtomicU32::new(0);
        let since_1970 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
        let name = format!("{}-{}", since_1970.as_nanos(), EVER.fetch_add(1, Ordering::Relaxed));
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let place = Place { graph: folder.join("graph"), drawers: folder.join("drawers") };
        for folder in ["pages", "journals", "logseq"] {
            fs::create_dir_all(place.graph.join(folder)).unwrap();
        }
        fs::create_dir_all(&place.drawers).unwrap();
        files.iter().for_each(|(path, text)| place.put(path, text));
        place
    }
    pub(crate) fn put(&self, path: &str, text: &str) {
        fs::write(self.graph.join(path), text).unwrap();
    }
    pub(crate) fn removes(&self, path: &str) {
        fs::remove_file(self.graph.join(path)).unwrap();
    }
    pub(crate) fn allows(&self, path: &str, mode: u32) {
        fs::set_permissions(self.graph.join(path), fs::Permissions::from_mode(mode)).unwrap();
    }
    pub(crate) fn text(&self, path: &str) -> String {
        fs::read_to_string(self.graph.join(path)).unwrap_or_default()
    }
    pub(crate) fn has(&self, path: &str) -> bool {
        self.graph.join(path).exists()
    }
    pub(crate) fn open(&self) -> Running {
        Running::open(&self.graph, &self.drawers, false).unwrap()
    }
    #[track_caller]
    pub(crate) fn waits_for(&self, path: &str, text: &str) {
        let until = Instant::now() + PATIENCE;
        while self.text(path) != text {
            assert!(Instant::now() < until, "{path} is {:?} and not {text:?}", self.text(path));
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

pub(crate) struct Window {
    running: Running,
    connection: Connection,
    opened: std::time::Instant,
    pub(crate) near: Near,
    rows: Vec<Row>,
    caret: Option<Caret>,
    pub(crate) refused: Vec<authority::Reason>,
    pub(crate) told: Vec<authority::Told>,
    pub(crate) kept: Vec<KeptText>,
}

impl Window {
    /// A window on one page, by its name.
    pub(crate) fn on(running: &Running, name: &str) -> Self {
        let connection = running.connect();
        let near = Near::new(connection.hello.clone());
        let running = running.clone();
        let mut window = Window {
            running,
            connection,
            opened: std::time::Instant::now(),
            near,
            rows: vec![],
            caret: None,
            refused: vec![],
            told: vec![],
            kept: vec![],
        };
        let page = window.page(name);
        window.near.show(page);
        window.listens();
        window.until("the page", |w| w.near.page(1).is_some_and(|p| !p.waiting));
        window
    }
    pub(crate) fn page(&mut self, name: &str) -> PageId {
        self.running.page_of(self.connection.hello.sender, name.to_owned());
        loop {
            match self.connection.news.recv_timeout(PATIENCE).unwrap() {
                News::Named { page, .. } => return page,
                news => self.hears(news),
            }
        }
    }
    fn listens(&self) {
        self.running.listen(self.connection.hello.sender, self.near.pages());
    }
    fn hears(&mut self, news: News) {
        if let News::YourLast { request } = news {
            self.running.last_number(self.connection.hello.sender, request, self.near.last_number());
        }
        if let News::Kept(texts) = &news {
            self.kept.clone_from(texts);
        }
        let shown = self.near.hear(news);
        self.draw(shown);
        self.listens();
    }
    pub(crate) fn hears_what_comes(&mut self) {
        while let Ok(news) = self.connection.news.recv_timeout(Duration::from_millis(20)) {
            self.hears(news);
        }
    }
    #[track_caller]
    pub(crate) fn until(&mut self, what: &str, is_so: impl Fn(&Self) -> bool) {
        let until = Instant::now() + PATIENCE;
        while !is_so(self) {
            match self.connection.news.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(news) => self.hears(news),
                Err(_) => panic!("{what} did not come; it shows\n{}{:?}", self.shows(), self.refused),
            }
        }
    }
    /// Everything it has sent was answered.
    pub(crate) fn settles(&mut self) {
        self.until("an answer", |w| w.near.unanswered().is_empty());
    }
    #[track_caller]
    pub(crate) fn waits_for(&mut self, rows: &str) {
        self.until(&format!("this:\n{rows}\n"), |w| w.shows() == rows);
    }
    fn draw(&mut self, shown: Shown) {
        for change in shown.rows.into_iter().filter(|r| r.section == 1) {
            self.rows.splice(change.at..change.at + change.gone, change.rows);
        }
        assert_eq!(self.rows, self.near.rows(1));
        self.caret = shown.caret;
        self.refused.extend(shown.refused);
        self.told.extend(shown.told);
    }
    fn done(&mut self, done: Done) {
        for submission in done.submit {
            self.running.submit(self.connection.hello.sender, submission.number, submission.wish);
        }
        self.draw(done.shown);
        self.listens();
    }
    pub(crate) fn wishes(&mut self, what: What) {
        let done = self.near.wish(what, authority::Expects::Nothing, None, &[], Running::now());
        self.done(done);
    }
    /// The app has it, and this window not yet.
    pub(crate) fn is_given_a_key(&self) {
        self.running.given(self.connection.hello.sender);
    }
    pub(crate) fn asks_for_kept_texts(&self) {
        self.running.kept_texts(self.connection.hello.sender);
    }
    pub(crate) fn forgets(&self, text: KeptId) {
        self.running.forget(text);
    }
    pub(crate) fn goes(&mut self, text: &str) {
        let done = self.near.go(Some(self.at(text)), Running::now());
        self.done(done);
    }
    pub(crate) fn writes(&mut self, text: &str) {
        text.chars().for_each(|letter| self.exchanges(0, &letter.to_string(), None));
    }
    /// `number`: as a window counts what comes all at once (T10).
    pub(crate) fn pastes(&mut self, text: &str, number: u32) {
        self.exchanges(0, text, Some(number));
    }
    /// Backspace.
    pub(crate) fn erases(&mut self) {
        self.exchanges(1, "", None);
    }
    /// So many letters before the cursor for these.
    fn exchanges(&mut self, before: usize, text: &str, number: Option<u32>) {
        let caret = self.caret.expect("a cursor");
        let at = Caret { at: caret.at - before, ..caret };
        let row = self.rows.iter_mut().find(|r| r.block == at.block).unwrap();
        let byte = |at: usize| row.text.char_indices().nth(at).map_or(row.text.len(), |(i, _)| i);
        let part = byte(at.at)..byte(caret.at);
        row.text.replace_range(part, text);
        let pressed = self.opened.elapsed().as_millis() as u32;
        let done = self.near.typed(at, caret.at, text, number, pressed, Running::now());
        self.done(done);
    }
    pub(crate) fn enters(&mut self) {
        let spot = self.near.spot(self.caret.unwrap()).unwrap();
        self.wishes(What::Enter(authority::Enter { spot }));
    }
    pub(crate) fn stands_at(&self, text: &str) -> bool {
        self.caret == Some(self.at(text))
    }
    /// `ab|c`: the place in the row `abc`. (All letters of these tests are one unit long.)
    pub(crate) fn at(&self, text: &str) -> Caret {
        let at = text.find('|').unwrap();
        let row = self.rows.iter().find(|r| r.text == text.replace('|', ""));
        Caret { section: 1, block: row.unwrap_or_else(|| panic!("{text}: {}", self.shows())).block, at }
    }
    /// `- ` a block, `= ` the head, `? ` a row that is no block yet, `x ` a removed one.
    pub(crate) fn shows(&self) -> String {
        let sign = |r: &Row| match r.state {
            RowState::Block => '-',
            RowState::Head => '=',
            RowState::Empty => '?',
            RowState::Removed => 'x',
        };
        let line = |r: &Row| format!("{}{} {}\n", "\t".repeat(r.depth.into()), sign(r), r.text.replace('\n', "/"));
        self.rows.iter().map(line).collect()
    }
}

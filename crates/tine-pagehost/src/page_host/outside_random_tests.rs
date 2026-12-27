//! What a page keeps when its user types while other programs write it: real
//! files, a clock the test moves, and sequences made by the thousand from a
//! seed. The rule is about words, each written once: the test knows who put
//! each one in and who took it out, and never computes the page.
use super::native_cost::ManualClock;
use super::production::ProductionIo;
use super::progress::Progress;
use super::*;
use page_cases::{read, rows, write, Case, Words};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use tine_text::doc::{DocBlock, Document};
use tine_text::layout_retention::save_page;
use tine_text::same_blocks::same_blocks;

#[path = "../../../tine-text/tests/page_cases.rs"]
mod page_cases;

/// What the window shows: its text, the text it was typed on, and that text's
/// version.
#[derive(Default)]
struct Window {
    text: String,
    from: String,
    /// The two with the keys of their blocks, as a window has them.
    page: Arc<Document>,
    typed_on: Arc<Document>,
    version: u64,
    open: bool,
    /// A word is being composed: what the host has waits until it is done.
    composing: bool,
}

/// A word's story: whether it should be on the page, who wrote it, and the
/// words of the block it was written in.
struct Word {
    there: bool,
    mine: bool,
    with: HashSet<String>,
    /// When this Tine put it in the file.
    saved: Option<u64>,
    /// A program wrote it again under a window that still shows the first one:
    /// taking that one out there may leave this one in.
    again: bool,
}

struct World {
    case: Case,
    key: &'static str,
    graph: PathBuf,
    app: PathBuf,
    p: Progress<ProductionIo, ManualClock>,
    window: Window,
    /// Every word a side wrote in what the host or the file got.
    words: HashMap<String, Word>,
    /// Texts the file had, with the time each was replaced.
    older: Vec<String>,
    /// Every word the file ever had.
    filed: HashSet<String>,
    /// Texts a program had only begun, and whether the user typed on one: what
    /// becomes of the block it was cut off in is nobody's promise.
    cut: HashSet<String>,
    typed_on_cut: bool,
    /// What a program is still to write into the file it has open, when, and
    /// the whole text and the part of it that is there.
    rest: Option<(u64, fs::File, String, [String; 2])>,
    /// The file changed at this time, and nobody has told the host.
    seen: Option<u64>,
    /// Since when the host has text that is not in the file.
    held: Option<u64>,
    /// The save of a closed page is still to come: it does not wait for a
    /// program, so one that writes in parts then is not waited for.
    closing: bool,
    /// When a program last wrote the file, until Tine saves it.
    written: Option<u64>,
    /// Words the user took out in text that is not in the file yet.
    unsaved: HashSet<String>,
    /// Words a program took out again within a minute of their save.
    taken: HashSet<String>,
    /// Words Tine wrote a second time, as the other side of a clash: one of
    /// the two is its own, whoever wrote the first, and may go alone.
    double: HashSet<String>,
    /// Words the user took out of their own side of a clash: when the other
    /// side goes, theirs stands, without them.
    halved: HashSet<String>,
    /// Words the file had before, which the user kept in an answer, and those
    /// they left out: the notice is not about them.
    kept: HashSet<String>,
    /// What a command of Tine's is making of the page: until the host has it,
    /// a kill may lose it.
    landing: Option<(String, String)>,
    /// Words a command took out of text that is not in the file yet.
    undone: HashSet<String>,
    /// The user's block, when the sides stay in blocks of their own: nothing
    /// may ask.
    apart: Option<usize>,
    /// There the other side is Tine's commands, not programs.
    commands: bool,
    log: Vec<String>,
    /// Words the user put back.
    put_back: HashSet<String>,
    /// The words of blocks that an older page, written by a program, brought
    /// back: when one goes again within the minute, the notice may not name it.
    brought_back: HashSet<String>,
    /// What came out as nobody promises it, and is counted.
    assumed: Vec<&'static str>,
    /// What went wrong on the way.
    wrong: Option<String>,
    _root: tempfile::TempDir,
}

macro_rules! must {
    ($holds:expr, $($why:tt)+) => {
        if !$holds {
            return Err(format!($($why)+));
        }
    };
}

fn host(graph: &std::path::Path, app: &std::path::Path, key: &str) -> Host<ProductionIo> {
    let io = ProductionIo::attach(graph, app, "test-graph", graph);
    let keys = [key.to_owned(), other(key, 0), other(key, 1)];
    let locks = keys.map(|key| (key, Arc::new(Mutex::new(())))).into();
    Host::new(io, locks)
}

/// The two names of a page that `key` links to.
fn other(key: &str, name: usize) -> String {
    format!("{}{key}", ["old", "new"][name])
}

/// Who wrote a word: `w` the first page, `m` the user, `c` a command, `p` a
/// program.
fn by(word: &str) -> char {
    let before = word.split(|c: char| c.is_ascii_digit()).next().unwrap();
    before.chars().last().unwrap_or(' ')
}

fn text_of(text: &Text) -> String {
    String::from_utf8(text.as_deref().unwrap_or_default().to_vec()).unwrap()
}

impl World {
    fn new(seed: u64) -> Self {
        let org = seed % 3 == 0;
        let key = if org { "a.org" } else { "a.md" };
        let mut case = Case::new(org, seed);
        let root = match std::env::var_os("TINE_HOST_FS_ROOT") {
            Some(base) => tempfile::tempdir_in(base).unwrap(),
            None => tempfile::tempdir().unwrap(),
        };
        let (graph, app) = (root.path().join("graph"), root.path().join("app"));
        fs::create_dir_all(&graph).unwrap();
        fs::create_dir_all(&app).unwrap();
        let mut page = case.page();
        let apart = case.rng.below(3) == 0;
        while apart && page.iter().filter(|row| long(&row.1)).count() < 2 {
            page = case.page();
        }
        let mut text = write(&case.read(&page));
        if !org && case.rng.below(6) == 0 {
            text = text.replace('\n', "\r\n");
        }
        if apart || case.rng.below(8) > 0 {
            fs::write(graph.join(key), &text).unwrap();
        } else {
            text.clear();
        }
        fs::write(graph.join(other(key, 0)), "* it\n").unwrap();
        let p = Progress::new(host(&graph, &app, key), ManualClock(0.into()));
        let words = blocks(&text, org).into_iter().map(|(word, with)| {
            let (there, mine, saved, again) = (true, false, None, false);
            (
                word,
                Word {
                    there,
                    mine,
                    with,
                    saved,
                    again,
                },
            )
        });
        let filed = Words::split(&text);
        let mut world = Self {
            case,
            key,
            graph,
            app,
            p,
            window: Window::default(),
            words: words.collect(),
            older: vec![text],
            filed,
            cut: HashSet::new(),
            typed_on_cut: false,
            rest: None,
            seen: None,
            held: None,
            closing: false,
            written: Some(0),
            unsaved: HashSet::new(),
            taken: HashSet::new(),
            double: HashSet::new(),
            halved: HashSet::new(),
            kept: HashSet::new(),
            landing: None,
            undone: HashSet::new(),
            apart: page.iter().position(|row| long(&row.1)).filter(|_| apart),
            commands: apart && seed % 2 == 0,
            log: Vec::new(),
            put_back: HashSet::new(),
            brought_back: HashSet::new(),
            assumed: Vec::new(),
            wrong: None,
            _root: root,
        };
        world.open();
        world
    }

    fn now(&self) -> u64 {
        self.p.clock.0.get()
    }

    fn file(&self) -> String {
        fs::read_to_string(self.graph.join(self.key)).unwrap_or_default()
    }

    fn page(&self) -> Option<&Page> {
        self.p.host.pages.get(self.key)
    }

    fn asks(&self) -> bool {
        self.page().is_some_and(|page| page.conflict)
    }

    fn request(&mut self, kind: RequestKind) {
        let host = &self.p.host;
        let request = Request {
            id: host.last_admitted + 1,
            generation: host.generation,
            page: self.key.into(),
            kind,
        };
        let taken = self.p.with_host(|host| host.admit(request));
        assert_eq!(taken, Disposition::Applied);
    }

    fn open(&mut self) {
        self.request(RequestKind::Open);
        self.window.open = true;
        self.run();
    }

    /// The host does all it can do now, and the window hears of it.
    fn run(&mut self) {
        self.settle();
        self.hear();
        self.p.take_events();
    }

    fn settle(&mut self) {
        for _ in 0..400 {
            let step = self.poll();
            if !matches!(step, Disposition::Applied | Disposition::Pending) {
                return;
            }
        }
        panic!("the host never rests");
    }

    /// One step of the host.
    fn poll(&mut self) -> Disposition {
        let file = self.file();
        self.filed.extend(Words::split(&file));
        let step = self.p.poll();
        self.lands();
        let now = self.file();
        self.filed.extend(Words::split(&now));
        self.asks_from_files();
        if now != file {
            self.written = None;
            self.undone.clear();
            let there = Words::split(&now);
            let saved = self.page().is_none_or(Page::clean);
            self.unsaved.retain(|word| !saved || there.contains(word));
            self.double.extend(twice(&now, self.case.org).into_keys());
            // Tine saved: only its host runs here.
            let at = Some(self.now());
            for word in there.difference(&Words::split(&file)) {
                if let Some(word) = self.words.get_mut(word) {
                    word.saved = at;
                }
            }
            self.older.push(file.clone());
        }
        // A command whose page asks before its change is in the file hears
        // that it is not: what it took out may be there again.
        if self.asks() {
            for word in std::mem::take(&mut self.undone) {
                self.words
                    .entry(word)
                    .and_modify(|story| story.again = true);
            }
        }
        let clean = self.page().is_none_or(Page::clean);
        self.held = self.held.or(Some(self.now())).filter(|_| !clean);
        let saved = |page: &Page| page.clean() || now != file && text_of(&page.buf) == now;
        self.closing &= !self.page().is_none_or(saved);
        step
    }

    /// What a question is asked from has only words that some file had: a file
    /// without the others would count as a program having removed them.
    fn asks_from_files(&mut self) {
        let base = self.page().filter(|page| page.conflict);
        let base = base.map(|page| page.base.clone());
        if let Some(Base::Known(base)) = base {
            let never = &Words::split(&text_of(&base)) - &self.filed;
            let never = never.into_iter().next();
            let never = never.map(|word| format!("{word} was in no file, and it asks from it"));
            self.wrong = self.wrong.take().or(never);
        }
    }

    /// The host has what the command made.
    fn lands(&mut self) {
        let page = self.page().map(|page| text_of(&page.buf));
        let landed = |(_, made): &mut (String, String)| page.as_ref() == Some(made);
        if let Some((was, now)) = self.landing.take_if(landed) {
            // Both texts come with the keys their blocks have in the window.
            let from = keyed(&was, self.case.org, &self.window.page);
            let made = keyed(&now, self.case.org, &from);
            let documents = self.p.host.documents.of(self.key);
            for (text, page) in [(&was, &from), (&now, &made)] {
                documents.keep(&Some(Arc::from(text.as_bytes())), page);
            }
            self.note(&was, &now, true);
            self.undone = &Words::split(&was) - &Words::split(&now);
        }
    }

    /// A command of Tine's changes the page, a rename that of another page
    /// with it. It is refused while the page has unsaved text.
    fn command(&mut self, renames: bool) -> bool {
        let clean = self.page().filter(|page| page.clean() && !page.conflict);
        let Some(page) = clean.filter(|_| self.apart.is_none() || self.commands) else {
            return false;
        };
        let old = page.buf.clone();
        let was = text_of(&old);
        let before = rows(&read(&was, self.case.org));
        let now = match self.block(&before, false) {
            Some(at) => {
                let mut now = before.clone();
                self.case.words(&mut now[at].1, "c");
                now
            }
            None if self.apart.is_some() => return false,
            None => self.case.change(&before, "c"),
        };
        let mut made = self.case.read(&now);
        let (from, opts) = tine_text::doc::parse_page(self.format(), &was, true);
        let opts = opts.unwrap_or_default();
        let base = (!was.is_empty()).then_some((&*was, &from, &opts));
        let Ok((made, _)) = save_page(&mut made, self.case.org, base) else {
            return false;
        };
        if made == was {
            return false;
        }
        let text = |text: &str| -> Text { Some(Arc::from(text.as_bytes())) };
        let mut effects = BTreeMap::from([(self.key.to_owned(), (text(&made), old))]);
        let mut moves = Vec::new();
        if renames {
            let at = usize::from(self.graph.join(other(self.key, 1)).exists());
            let (from, to) = (other(self.key, at), other(self.key, 1 - at));
            effects.insert(from.clone(), (None, text("* it\n")));
            effects.insert(to.clone(), (text("* it\n"), None));
            moves.push((to, from));
        }
        let taken = self.p.with_host(|host| host.apply(&effects, &moves));
        if !matches!(taken, Disposition::Applied | Disposition::Pending) {
            return false;
        }
        let what = ["a command", "a rename"][usize::from(renames)];
        self.log.push(format!("{what} makes it\n{made}"));
        self.typed_on_cut |= self.cut.contains(&was);
        self.landing = Some((was, made));
        self.lands();
        true
    }

    /// The command's change is in the host, and hardly more has happened.
    fn host_has_it(&mut self) {
        while self.landing.is_some() {
            self.steps(1);
        }
    }

    /// A program writes what the rename just made of this page, in another
    /// layout or with more, before its save: in the blocks the file has.
    fn links_there(&mut self) {
        self.host_has_it();
        let made = self.page().map_or(String::new(), |page| text_of(&page.buf));
        let new = |block: &HashSet<String>| block.iter().all(|word| by(word) == 'c');
        if self.rest.is_some() || blocks(&made, self.case.org).values().any(new) {
            return;
        }
        let text = match self.case.rng.below(2) {
            0 if made.contains("\r\n") => made.replace("\r\n", "\n"),
            0 => made.replace('\n', "\r\n"),
            _ => {
                let mut more = String::new();
                self.case.words(&mut more, "p");
                let bullet = ["-", "*"][usize::from(self.case.org)];
                format!("{}\n{bullet} {more}\n", made.trim_end())
            }
        };
        self.log.push(format!("a program makes the same\n{text}"));
        let only_here = &Words::split(&made) - &Words::split(&self.file());
        self.put(&text, false);
        // The host may see a later write only: its own change then stands.
        for word in only_here {
            let story = self.words.get_mut(&word);
            story.map(|story| story.again = true);
        }
    }

    /// A file nobody can join stands at the new name: the rename is given up,
    /// and what it made of this page goes back, whatever a program added there.
    fn name_taken(&mut self) {
        self.host_has_it();
        let new = [0, 1].map(|at| other(self.key, at));
        let new = new.into_iter().find(|key| !self.graph.join(key).exists());
        let (Some(new), None) = (new, &self.rest) else {
            return;
        };
        let taken = "<<<<<<< a\n- one\n=======\n- two\n>>>>>>> b\n";
        fs::write(self.graph.join(&new), taken).unwrap();
        let _ = self.p.with_host(|host| host.observe_read(&new));
        let was = self.file();
        let made = self.page().map_or(String::new(), |page| text_of(&page.buf));
        let own = &Words::split(&made) - &self.filed;
        self.log.push("the new name is taken".into());
        if self.case.rng.below(3) > 0 {
            self.program();
        }
        self.wait(11_000);
        let page = &self.p.host.pages[&new];
        if !page.conflict || self.rest.is_some() {
            self.wrong = Some("a rename over a taken name does not ask".into());
            return;
        }
        let version = page.version;
        let host = &self.p.host;
        let request = Request {
            id: host.last_admitted + 1,
            generation: host.generation,
            page: new.clone(),
            kind: RequestKind::Discard(version, None),
        };
        let given_up = self.p.with_host(|host| host.admit(request));
        assert_eq!(given_up, Disposition::Applied);
        self.log.push("the rename is given up".into());
        let (was, made) = (Words::split(&was), Words::split(&made));
        for word in made.symmetric_difference(&was) {
            if let Some(story) = self.words.get_mut(word) {
                (story.there, story.again) = (false, true);
            }
        }
        self.run();
        let page = self.page().map_or(String::new(), |page| text_of(&page.buf));
        let left = &own & &Words::split(&page);
        if !self.asks() && !left.is_empty() {
            self.wrong = Some("what a rename made stays without the rename".into());
        }
        fs::remove_file(self.graph.join(&new)).unwrap();
        let _ = self.p.with_host(|host| host.observe_read(&new));
        self.run();
    }

    fn format(&self) -> Format {
        [Format::Md, Format::Org][usize::from(self.case.org)]
    }

    /// The user answers what the page says a program took out.
    fn answers(&mut self) {
        self.send();
        let Some(taken) = self.p.written.taken(self.key) else {
            return;
        };
        let put_back = self.case.rng.below(3) > 0;
        if put_back
            && !self
                .page()
                .is_some_and(|page| page.clean() && !page.conflict)
        {
            return;
        }
        let named = Words::split(&taken.blocks.join(" "));
        let there = Words::split(&self.file());
        // It makes the change again: what that took out goes too, and only what
        // it put in comes back, not what the user took out since.
        let [from, saved] = [&taken.from, &taken.saved].map(|text| Words::split(&text_of(text)));
        let (without, put_in) = (&from - &saved, &saved - &from);
        for word in without.iter().filter(|_| put_back) {
            if let Some(story) = self.words.get_mut(word) {
                (story.there, story.again) = (false, true);
            }
        }
        if put_back {
            self.unsaved.extend(without);
        }
        if !put_back {
            self.kept.extend(named.iter().cloned());
        }
        if put_back {
            self.put_back.extend(named.iter().cloned());
        }
        for word in &named {
            let gone = !there.contains(word);
            if gone {
                self.taken.remove(word);
            }
            if let Some(story) = self.words.get_mut(word).filter(|_| put_back) {
                let back = gone && put_in.contains(word);
                (story.there, story.again) = (story.there || back, true);
                story.mine |= back;
            }
        }
        self.log
            .push(["leaves it out", "puts it back"][usize::from(put_back)].into());
        if put_back {
            self.request(RequestKind::Submit {
                bytes: taken.saved,
                version: 0,
                resolve: None,
                from: Some(taken.from),
            });
        }
        self.p.written.answered(self.key, put_back);
        self.run();
    }

    /// The user keeps one side of what the page asks about, as the window has
    /// both: a program may have written again since.
    fn chooses(&mut self) {
        self.send();
        let sides = self.page().filter(|page| page.conflict);
        let Some((mine, Some(theirs))) = sides.map(|page| (page.buf.clone(), page.obs.clone()))
        else {
            return;
        };
        let keeps = self.case.rng.below(2) == 0;
        let (kept, left) = match keeps {
            true => (mine, theirs.clone()),
            false => (theirs.clone(), mine),
        };
        if kept.is_none() {
            return;
        }
        self.log
            .push(["takes the file's", "keeps mine"][usize::from(keeps)].into());
        self.gives_up();
        self.typed_on_cut |= self.cut.contains(&text_of(&theirs));
        // What a program took out since, unseen, is not put back by this.
        let mut unseen = &Words::split(&text_of(&theirs)) - &Words::split(&self.file());
        unseen.retain(|word| !keeps && self.words.contains_key(word));
        let stories = unseen
            .into_iter()
            .map(|word| self.words.remove_entry(&word).unwrap());
        let stories: Vec<_> = stories.collect();
        self.note(&text_of(&left), &text_of(&kept), true);
        self.words.extend(stories);
        // What that side has the user accepts as it is there.
        let page = Words::of(&read(&text_of(&kept), self.case.org));
        let older: HashSet<_> = self
            .older
            .iter()
            .flat_map(|text| Words::split(text))
            .collect();
        for word in page.0.keys() {
            if older.contains(word) {
                self.kept.insert(word.clone());
            }
            if let Some(story) = self.words.get_mut(word) {
                story.again |= !story.there || page.1.contains(word);
            }
        }
        self.window.text = text_of(&kept);
        self.window.from = self.window.text.clone();
        self.window.page = keyed(&self.window.text, self.case.org, &self.window.page);
        self.window.typed_on = self.window.page.clone();
        let none = keeps && theirs.is_none() && self.case.rng.below(2) == 0;
        if none {
            // The save fails, and runs again later.
            let fault = [std::io::ErrorKind::Other].into();
            (self.p.host.fs.faults).insert(super::io::Phase::PageTemp, fault);
        }
        self.request(RequestKind::Submit {
            bytes: kept,
            version: 0,
            resolve: Some(theirs.clone()),
            from: None,
        });
        self.run();
        let none = none && !self.graph.join(self.key).exists();
        let older = self.older.iter().filter(|text| !text.is_empty()).cloned();
        let older: Vec<_> = older.collect();
        if none && !older.is_empty() {
            self.comes_back(&older);
        }
    }

    /// The user kept their page, whose file is gone, and a program brings an
    /// older one back before the save ends: the page asks about it.
    fn comes_back(&mut self, older: &[String]) {
        let wait = self.case.rng.below(300) as u64;
        self.wait(wait);
        if self.graph.join(self.key).exists() {
            return;
        }
        let older = self.case.rng.one(older).clone();
        self.log
            .push(format!("{wait} ms\nan older page is back\n{older}"));
        let back = blocks(&older, self.case.org).into_values();
        self.brought_back.extend(back.flatten());
        self.put(&older, false);
        self.wait(11_000);
        if !self.asks() && self.page().is_some_and(|page| text_of(&page.buf) != older) {
            self.wrong = Some("it does not ask about a page that came back".into());
        }
    }

    /// The page goes before a clash with a command's change was asked about:
    /// that change was not in the file, and its command hears so.
    fn gives_up(&mut self) {
        let Some((first, buf)) = self.page().and_then(|page| {
            let first = page.first.as_ref()?;
            Some((text_of(&first.text), text_of(&page.buf)))
        }) else {
            return;
        };
        let (first, buf) = (Words::split(&first), Words::split(&buf));
        for word in first.symmetric_difference(&buf) {
            if let Some(story) = self.words.get_mut(word) {
                (story.there, story.again) = (story.there && buf.contains(word), true);
            }
        }
    }

    /// The host takes some steps, and the window hears of nothing yet.
    fn steps(&mut self, steps: usize) {
        for _ in 0..steps {
            self.poll();
        }
    }

    /// Mail: a window with nothing typed since shows the host's text.
    fn hear(&mut self) {
        let Some(mail) = self.p.host.receive(self.key) else {
            return;
        };
        let Some(page) = mail.page.filter(|_| self.window.open) else {
            return;
        };
        if self.window.text == self.window.from && !self.window.composing {
            let before = std::mem::replace(&mut self.window.text, text_of(&page.buf));
            self.window.from = self.window.text.clone();
            let known = self.p.host.documents.page(self.key, &page.buf).cloned();
            let read = || keyed(&self.window.text, self.case.org, &self.window.page);
            let known = known.unwrap_or_else(read);
            let old = std::mem::replace(&mut self.window.page, known.clone());
            self.window.typed_on = known;
            self.typed_block_stays(&before, &old);
            self.window.version = page.version;
        }
    }

    /// The block the user typed in is the same one, whatever a program did to
    /// the others, or to other words of it.
    fn typed_block_stays(&mut self, before: &str, old: &Document) {
        let mut now = HashMap::new();
        each(&self.window.page.roots, &mut |block| {
            let words = Words::split(block.raw());
            now.extend(words.into_iter().map(|word| (word, block.uuid.clone())));
        });
        // Nor is it promised for the block a program's write is cut off in.
        let cut = [&*self.window.text, before].map(|text| self.cut.contains(text));
        let cut = cut.contains(&true) || self.typed_on_cut || self.apart.is_none();
        let mut lost = None;
        each(&old.roots, &mut |block| {
            let own = Words::split(block.raw()).into_iter();
            let mut own = own.filter(|word| by(word) == 'm' && !cut);
            if own.any(|word| now.get(&word).is_some_and(|key| *key != block.uuid)) {
                lost = Some(block.raw().to_owned());
            }
        });
        let lost = lost.map(|lost| format!("another block than the one typed in: {lost:?}"));
        self.wrong = self.wrong.take().or(lost);
    }

    fn wait(&mut self, ms: u64) {
        let end = self.now() + ms;
        while self.now() < end {
            let rest = self.rest.as_ref().map(|rest| rest.0);
            let due = [self.p.next_deadline(), rest, self.seen];
            let next = due.into_iter().flatten().min().unwrap_or(end);
            let next = next.clamp(self.now() + 1, end);
            self.p.clock.0.set(next);
            if self.rest.as_ref().is_some_and(|rest| rest.0 <= next) {
                let (_, mut file, text, _) = self.rest.take().unwrap();
                file.write_all(text.as_bytes()).unwrap();
                self.seen = Some(next + 50);
                self.written = Some(next);
            }
            if let Some(written) = self.written {
                // The test's clock runs ahead of the file system's.
                let age = std::time::Duration::from_millis(next - written);
                let file = fs::File::options()
                    .append(true)
                    .open(self.graph.join(self.key));
                let date = std::time::SystemTime::now() - age;
                let _ = file.map(|file| file.set_modified(date).unwrap());
            }
            if self.seen.is_some_and(|at| at <= next) {
                self.seen = None;
                let key = self.key;
                let _ = self.p.with_host(|host| host.observe_read(key));
            }
            self.run();
        }
    }

    /// The user changes the page the window shows.
    fn types(&mut self) {
        let was = rows(&read(&self.window.text, self.case.org));
        let now = match self.block(&was, true) {
            Some(at) => {
                let mut now = was.clone();
                self.case.words(&mut now[at].1, "m");
                now
            }
            None if self.apart.is_some() => return,
            None => self.case.change(&was, "m"),
        };
        let mut page = self.case.read(&now);
        let from = read(&self.window.text, self.case.org);
        let opts = tine_text::doc::parse_page(Default::default(), &self.window.text, true).1;
        let opts = opts.unwrap_or_default();
        let base = (!self.window.text.is_empty()).then_some((&*self.window.text, &from, &opts));
        let Ok((text, _)) = save_page(&mut page, self.case.org, base) else {
            return;
        };
        self.typed_on_cut |= self.cut.contains(&self.window.text);
        self.log.push(format!("types\n{text}"));
        self.window.page = keyed(&text, self.case.org, &self.window.page);
        self.window.text = text;
        self.window.composing = false;
    }

    /// The user deletes the page, which may not end at once, and it stays open:
    /// what is typed there next is typed on an empty page.
    fn deletes(&mut self) {
        self.send();
        // Nor while a command's change is on its way: that comes first, and the
        // deletion is refused.
        let behind = self.window.version != self.page().map_or(0, |page| page.version);
        if behind || self.landing.is_some() || self.asks() {
            return;
        }
        let fails = self.case.rng.below(2) * 4;
        self.log
            .push(format!("deletes the page, failing {fails} times"));
        let faults = vec![std::io::ErrorKind::Other; fails];
        (self.p.host.fs.faults).insert(super::io::Phase::TrashMove, faults.into());
        self.gives_up();
        let was = std::mem::take(&mut self.window.text);
        self.note(&was, "", true);
        let (version, resolve, from) = (self.window.version, None, None);
        self.request(RequestKind::Submit {
            bytes: None,
            version,
            resolve,
            from,
        });
        self.window.from.clear();
        self.window.page = Arc::default();
        self.window.typed_on = Arc::default();
        self.run();
    }

    /// In a page the sides stay apart on: a long block of one side's own.
    fn block(&mut self, rows: &page_cases::Rows, mine: bool) -> Option<usize> {
        let own = self.apart?;
        let long = |at: &usize| (*at == own) == mine && long(&rows[*at].1);
        let long: Vec<_> = (0..rows.len()).filter(long).collect();
        (!long.is_empty()).then(|| *self.case.rng.one(&long))
    }

    /// The window sends what was typed.
    fn send(&mut self) {
        if self.window.text == self.window.from || !self.window.open {
            return;
        }
        self.log.push("sends".into());
        let (from, to) = (self.window.from.clone(), self.window.text.clone());
        self.note(&from, &to, true);
        // What stands there twice, as after a clash, may be changed in one place.
        for word in Words::of(&read(&from, self.case.org)).1 {
            self.words
                .entry(word)
                .and_modify(|story| story.again = true);
        }
        // A block with a new key is a new one, also with words that a program
        // took out of the page since.
        let mut keys = HashSet::new();
        each(&self.window.typed_on.roots, &mut |block| {
            keys.insert(block.uuid.clone());
        });
        each(&self.window.page.roots, &mut |block| {
            for word in Words::split(block.raw()) {
                let story = self.words.get_mut(&word).filter(|word| !word.there);
                if let Some(story) = story.filter(|_| !keys.contains(&block.uuid)) {
                    story.again = true;
                }
            }
        });
        // The keys of both come with each request.
        let keep = |world: &mut Self| {
            let documents = world.p.host.documents.of(world.key);
            for (text, page) in [(&from, &world.window.typed_on), (&to, &world.window.page)] {
                documents.keep(&Some(Arc::from(text.as_bytes())), page);
            }
        };
        keep(self);
        let version = self.window.version;
        // A window made for a page without a file sends the empty page it shows
        // as it writes one.
        let empty = from.is_empty() && self.case.rng.below(2) == 0;
        let typed_on = if empty { "\n" } else { &*from };
        let new = self
            .page()
            .is_some_and(|page| page.buf.is_none() && page.clean());
        let new = new && self.rest.is_none() && !self.graph.join(self.key).exists();
        let sent = |from: Option<&str>| RequestKind::Submit {
            bytes: Some(Arc::from(to.as_bytes())),
            version,
            resolve: None,
            from: from.map(|from| Some(Arc::from(from.as_bytes()))),
        };
        self.request(sent(empty.then_some(typed_on)));
        self.settle();
        if new && self.asks() {
            self.wrong = Some("it asks about a page that has no file".into());
        }
        // Behind: again, with the text it was typed on.
        if self
            .p
            .host
            .events
            .iter()
            .any(|event| matches!(event, Event::Refused { .. }))
        {
            keep(self);
            self.request(sent(Some(typed_on)));
        }
        self.window.from = to;
        self.window.typed_on = self.window.page.clone();
        self.run();
    }

    /// Who wrote what: the words that differ.
    fn note(&mut self, was: &str, now: &str, mine: bool) {
        // "TODO DONE m1z" is a block of two words, and "TODO DONE p2z" keeps half.
        let two = |line: &&str| line.contains("TODO DONE") || line.contains("DONE TODO");
        let two = Words::split(&was.lines().filter(two).collect::<Vec<_>>().join("\n"));
        let mut with = blocks(now, self.case.org);
        let (shared, still) = (twice(was, self.case.org), twice(now, self.case.org));
        let (was, now) = (Words::split(was), Words::split(now));
        let clash = |page: &Page| page.conflict || page.first.is_some();
        let clash = mine && self.page().is_some_and(clash);
        for (word, both) in shared {
            if clash && now.contains(&word) && !still.contains_key(&word) {
                self.halved.insert(word.clone());
            }
            // Either block may lose it: with it stands what both have.
            let story = self.words.get_mut(&word);
            story.map(|story| story.with.retain(|word| both.contains(word)));
        }
        // One put in again is with the words of the block it is in now.
        for story in self.words.values_mut() {
            story
                .with
                .retain(|word| was.contains(word) || !now.contains(word));
        }
        if self.page().is_none_or(Page::clean) {
            self.unsaved.clear();
        }
        if mine {
            self.unsaved.extend(was.difference(&now).cloned());
            // What the user takes out too is not owed a word.
            self.taken
                .retain(|word| !was.contains(word) || now.contains(word));
        }
        let shown = Words::split(&self.window.from);
        // A block changed there, whose words a program has taken out since, is
        // a new block of the user's words when it shares few with the old one.
        for block in with.values().filter(|block| mine && !block.is_subset(&was)) {
            for word in block.intersection(&was) {
                if let Some(word) = self.words.get_mut(word).filter(|word| !word.there) {
                    word.again = true;
                }
            }
        }
        // A block a program writes on, it has read: its words are no longer
        // only Tine's, and a later write that lacks them took them out knowingly.
        for (word, block) in with.iter().filter(|_| !mine) {
            let wrote = block
                .iter()
                .any(|word| by(word) == 'p' && !was.contains(word));
            if let Some(word) = self.words.get_mut(word).filter(|_| wrote) {
                word.saved = None;
            }
        }
        for word in now.difference(&was) {
            // One that a program writes twice, as on an older page, may stay so.
            let again = shown.contains(word) || self.unsaved.contains(word);
            let again = !mine && (again || still.contains_key(word));
            // One written back that the user is taking out may go or stay.
            let (there, saved) = (mine || !self.unsaved.contains(word), None);
            let with = with.remove(word).unwrap_or_default();
            self.words.insert(
                word.clone(),
                Word {
                    there,
                    mine,
                    with,
                    saved,
                    again,
                },
            );
            self.taken.remove(word);
            if mine {
                self.brought_back.remove(word);
            }
        }
        // A little less: the host sees the write after it is made.
        let minute = self.now().saturating_sub(59_000);
        for word in was.difference(&now) {
            let Some(old) = self.words.get_mut(word) else {
                continue;
            };
            old.there = false;
            // Tine's own new block that a program wrote on, it had read.
            let with: Vec<_> = old.with.iter().filter(|word| was.contains(*word)).collect();
            let left = with.iter().filter(|word| now.contains(**word)).count();
            let others = with.iter().filter(|word| ['w', 'p'].contains(&by(word)));
            let new = 2 * others.count() < with.len();
            if new && (2 * left >= with.len() || with.len() < 2 && two.contains(word)) {
                continue;
            }
            let brought = old.mine && !self.kept.contains(word);
            if !mine && brought && old.saved.is_some_and(|at| at >= minute) {
                self.taken.insert(word.clone());
            }
        }
    }

    /// A program writes the file, whole or in two parts.
    fn put(&mut self, text: &str, half: bool) {
        let was = self.file();
        self.note(&was, text, false);
        self.older.push(was);
        let half = (0..=text.len() / 2).rev().filter(|_| half);
        let at = half.into_iter().find(|at| text.is_char_boundary(*at));
        let (now, rest) = text.split_at(at.unwrap_or(text.len()));
        let mut file = fs::File::create(self.graph.join(self.key)).unwrap();
        file.write_all(now.as_bytes()).unwrap();
        // The test's clock went on since Tine's save, the file system's may not
        // have: a write of the same length would pass for that save.
        let date = std::time::SystemTime::now() - std::time::Duration::from_millis(50);
        file.set_modified(date).unwrap();
        self.written = Some(self.now());
        if !rest.is_empty() {
            self.cut.insert(now.into());
            let pause = 100 + self.case.rng.below(1700) as u64;
            let texts = [text, now].map(str::to_owned);
            self.rest = Some((self.now() + pause, file, rest.into(), texts));
        }
        self.seen = Some(self.now() + 50 + self.case.rng.below(500) as u64);
    }

    fn program(&mut self) {
        if self.rest.is_some() || self.commands {
            return;
        }
        let file = self.file();
        let was = rows(&read(&file, self.case.org));
        let pick = self.case.rng.below(12);
        let text = match self.block(&was, false).filter(|_| pick != 1 && pick != 2) {
            Some(at) => {
                let mut now = was.clone();
                self.case.words(&mut now[at].1, "p");
                write(&self.case.read(&now))
            }
            None if self.apart.is_some() && pick != 1 && pick != 2 => return,
            None if pick == 0 => {
                let older = self.case.rng.one(&self.older).clone();
                self.log.push("(an older page)".into());
                let there = Words::split(&file);
                let blocks = blocks(&older, self.case.org).into_values();
                let back = blocks.filter(|block| !block.is_subset(&there));
                self.brought_back.extend(back.flatten());
                older
            }
            None if pick == 1 => file.replace("\r\n", "\n").replace('\n', "\r\n"),
            None if pick == 2 => format!("{}\n\n", file.trim_end()),
            None => {
                let now = self.case.change(&was, "p");
                write(&self.case.read(&now))
            }
        };
        // Text waits ten seconds for a program to be done, no longer.
        let held = self.held.map_or(0, |since| self.now() - since);
        let waits = held < 8000 && !self.closing;
        let half = self.case.rng.below(4) == 0 && text.len() > 8 && waits;
        self.log.push(format!(
            "{}\n{text}",
            if half { "half of" } else { "a program writes" }
        ));
        self.put(&text, half);
    }

    fn step(&mut self) {
        match self.case.rng.below(19) {
            0..=3 => {
                self.types();
                if self.case.rng.below(4) > 0 {
                    self.send();
                }
            }
            4..=7 => self.program(),
            8 => self.send(),
            9 if self.apart.is_none() => {
                // Text that is not saved at once is recorded twice a second.
                if self.page().is_some_and(|page| !page.clean()) {
                    self.wait(600);
                }
                if self.command(true) {
                    let steps = self.case.rng.below(20);
                    self.steps(steps);
                    if self.case.rng.below(2) == 0 {
                        self.types();
                        self.send();
                        self.wait(600);
                    }
                }
                self.log.push("killed".into());
                // A record that outlives its save is joined once more.
                let recorded = self.p.host.durable.values();
                let recorded: String = recorded.map(|record| text_of(&record.bytes)).collect();
                for word in Words::split(&recorded) {
                    self.words
                        .entry(word)
                        .and_modify(|story| story.again = true);
                }
                // So is what it takes out.
                for record in self.p.host.durable.values() {
                    if let Base::Known(base) = &record.base {
                        let kept = Words::split(&text_of(&record.bytes));
                        let gone = &Words::split(&text_of(base)) - &kept;
                        for word in &gone {
                            let story = self.words.get_mut(word);
                            story.map(|story| (story.there, story.again) = (false, true));
                        }
                        self.unsaved.extend(gone);
                    }
                }
                // A deletion is recorded by its operation, not in this test.
                let undone = self
                    .page()
                    .is_some_and(|page| page.buf.is_none() && !page.clean());
                self.taken.clear();
                for word in self.words.values_mut() {
                    word.saved = None;
                    word.again |= undone;
                }
                self.p.host.stop();
                let clock = ManualClock(self.now().into());
                let mut host = host(&self.graph, &self.app, self.key);
                host.stop();
                host.launch();
                // As the real launch does, before any window has the page.
                let _ = host.observe_read(self.key);
                self.p = Progress::new(host, clock);
                self.window = Window::default();
                self.open();
                if let Some((was, now)) = self.landing.take() {
                    let words = &Words::split(&now) - &Words::split(&was);
                    let page = self.page().map_or(String::new(), |page| text_of(&page.buf));
                    if words.is_empty() {
                        // It wrote no word: nothing says whether it was made.
                        for word in Words::split(&was) {
                            self.words
                                .entry(word)
                                .and_modify(|story| story.again = true);
                        }
                    }
                    if words.is_empty() || !words.is_disjoint(&Words::split(&page)) {
                        self.note(&was, &now, true);
                    }
                }
            }
            10 => {
                self.log.push("closes".into());
                self.send();
                self.p.save_now(&[self.key.into()]);
                self.closing = true;
                // Nothing waits now, for the rest of a program's write either.
                if let Some((.., [whole, cut])) = &self.rest {
                    let rest = &Words::split(whole) - &Words::split(cut);
                    self.words.retain(|word, _| !rest.contains(word));
                    self.typed_on_cut = true;
                }
                self.request(RequestKind::Close);
                self.window = Window::default();
                self.run();
                self.open();
            }
            11 => {
                self.log.push("the next save is not confirmed".into());
                let faults = &mut self.p.host.fs.faults;
                faults.insert(
                    super::io::Phase::PageSync,
                    [std::io::ErrorKind::Other].into(),
                );
            }
            12 => {
                self.log.push("composes".into());
                self.window.composing = true;
            }
            13 if self.apart.is_none() => {
                // Its file, whatever a program has open.
                self.log.push("the file is deleted".into());
                if let Some((.., [whole, cut])) = self.rest.take() {
                    self.note(&whole, &cut, false);
                }
                let was = self.file();
                self.note(&was, "", false);
                self.older.push(was);
                let _ = fs::remove_file(self.graph.join(self.key));
                self.written = None;
                self.seen = Some(self.now() + 50);
            }
            14 if self.apart.is_none() && self.window.open => self.deletes(),
            // What is typed while the command runs is typed on the page before.
            17 => self.answers(),
            18 => self.chooses(),
            15 | 16 => {
                let renames = self.case.rng.below(2) == 0;
                if self.command(renames) {
                    match self.case.rng.below(4) {
                        // Else both sides change one block.
                        0 if renames && self.apart.is_none() => self.links_there(),
                        1 if renames => self.name_taken(),
                        _ => {
                            let steps = self.case.rng.below(20);
                            self.steps(steps);
                            self.types();
                            self.send();
                        }
                    }
                }
            }
            _ => {}
        }
        let waits = [
            0, 50, 300, 700, 1000, 1900, 2100, 4000, 9900, 10_100, 59_000, 61_000,
        ];
        let wait = *self.case.rng.one(&waits);
        self.log.push(format!("{wait} ms"));
        self.wait(wait);
    }

    /// The rule, once all has settled.
    fn check(&mut self) -> Result<(), String> {
        self.window.composing = false;
        self.p.host.fs.faults.clear();
        self.send();
        self.wait(31_000);
        self.send();
        self.wait(31_000);
        if let Some(wrong) = self.wrong.take() {
            return Err(wrong);
        }
        let (file, asks) = (self.file(), self.asks());
        let names = [0, 1].map(|at| self.graph.join(other(self.key, at)).exists());
        must!(asks || names[0] != names[1], "a rename did not end");
        let page = self.page().map_or(file.clone(), |page| text_of(&page.buf));
        if asks && self.apart.is_some() && !self.typed_on_cut {
            let equal = |text: &String| {
                let rows = rows(&read(text, self.case.org));
                let mut seen = HashSet::new();
                !rows
                    .iter()
                    .all(|row| seen.insert(row.1.trim_end().to_owned()))
            };
            let equal = equal(&page) || self.older.iter().any(equal);
            must!(equal, "it asks about blocks only one side changed");
            self.assumed.push("a needless question beside equal blocks");
        }
        must!(asks || page == file, "the page is not in its file:\n{page}");
        let twice = Words::of(&read(&page, self.case.org)).1;
        let mut twice = twice.iter().filter(|word| {
            let story = self.words.get(*word);
            story.is_some_and(|word| word.there && !word.again)
        });
        must!(
            asks || self.typed_on_cut || twice.next().is_none(),
            "a word is there twice"
        );
        let (on_page, in_file) = (Words::split(&page), Words::split(&file));
        // What a program wrote into a page the user was deleting went with it.
        let binned = fs::read_dir(self.graph.join("logseq/.recycle"));
        let binned = binned.into_iter().flatten().map(|entry| {
            let text = fs::read(entry.unwrap().path()).unwrap();
            Words::split(&String::from_utf8_lossy(&text))
        });
        let binned: HashSet<_> = binned.flatten().collect();
        for (word, story) in &self.words {
            let Word {
                there,
                mine,
                again,
                saved,
                ..
            } = story;
            let has = on_page.contains(word) || in_file.contains(word);
            // A command whose change came in between two others hears that it
            // is not in the file.
            if asks && by(word) == 'c' && saved.is_none() {
                continue;
            }
            let in_bin = !*mine && binned.contains(word);
            if *there && !self.halved.contains(word) && !in_bin {
                must!(has, "{word} is gone");
                must!(*mine || in_file.contains(word), "{word} is not in the file");
            } else if !*there && !asks && !self.typed_on_cut && !again {
                must!(!has, "{word} is back");
            }
        }
        for text in [&page, &file].into_iter().filter(|_| !self.typed_on_cut) {
            let words = Words::split(text);
            let twice = Words::of(&read(text, self.case.org)).1;
            for (word, block) in blocks(text, self.case.org) {
                let again = self.words.get(&word).is_some_and(|word| word.again);
                // A question may show two texts of its block.
                let two = asks && block.iter().any(|word| twice.contains(word));
                if two || twice.contains(&word) && again {
                    continue;
                }
                let was = self.words.get(&word).map(|word| &word.with);
                let there = |word: &&String| {
                    let story = self.words.get(*word);
                    words.contains(*word) && story.is_some_and(|word| word.there && !word.again)
                };
                let mut left = was.into_iter().flatten().filter(there);
                must!(
                    left.all(|word| block.contains(word)),
                    "{word} is in another block"
                );
            }
        }
        let named = named(self);
        let noticed = Words::split(&named.join(" "));
        for word in &self.taken {
            let shown = on_page.contains(word) || noticed.contains(word);
            let again = self.put_back.contains(word);
            let older = self.brought_back.contains(word);
            must!(
                shown || again || older,
                "{word} was taken out without a word"
            );
            if !shown {
                self.assumed.push(match again {
                    true => "words put back are not named again",
                    false => "a block of an older page, gone again, is not named",
                });
            }
        }
        for block in &named {
            // Tine wrote the user's words, and all that the user kept.
            let ours = |word: &String| {
                let story = self.words.get(word);
                !['w', 'p'].contains(&by(word)) || story.is_some_and(|word| word.mine)
            };
            let gone = |word: &String| ours(word) && !in_file.contains(word);
            let lost = |word: &String| self.double.contains(word) || gone(word);
            let words = Words::split(block);
            let state = block.contains("TODO") || block.contains("DONE");
            if !words.is_empty() && !state && !words.iter().any(lost) {
                let theirs = words.iter().any(|word| !ours(word));
                must!(theirs, "it names words nobody took out: {block:?}");
                self.assumed.push("the notice names a program's words");
            }
        }
        Ok(())
    }
}

fn each(blocks: &[DocBlock], visit: &mut dyn FnMut(&DocBlock)) {
    for block in blocks {
        visit(block);
        each(&block.children, visit);
    }
}

/// `text` with the keys its blocks have in `was`.
fn keyed(text: &str, org: bool, was: &Document) -> Arc<Document> {
    fn give(blocks: &mut [DocBlock], ids: &mut impl Iterator<Item = tine_text::block_id::BlockId>) {
        for block in blocks {
            block.uuid = ids.next().unwrap();
            give(&mut block.children, ids);
        }
    }
    let mut page = read(text, org);
    let mut old = vec![Default::default()];
    each(&was.roots, &mut |block| old.push(block.uuid.clone()));
    let same = same_blocks(was, &page).into_iter().skip(1);
    let mut ids = same.map(|was| match was {
        Some(was) => old[was.line].clone(),
        None => uuid::Uuid::new_v4().into(),
    });
    give(&mut page.roots, &mut ids);
    Arc::new(page)
}

/// Long enough to keep half its words when one changes.
fn long(text: &str) -> bool {
    Words::split(text).len() > 3
}

/// Each word of a page with the words of its block.
fn blocks(text: &str, org: bool) -> HashMap<String, HashSet<String>> {
    let words = Words::of(&read(text, org)).0.into_iter();
    words.map(|(word, (block, ..))| (word, block)).collect()
}

/// The words that stand in more than one block, each with what those share.
fn twice(text: &str, org: bool) -> HashMap<String, HashSet<String>> {
    let page = read(text, org);
    let mut twice: HashMap<_, _> = Words::of(&page).1.into_iter().map(|w| (w, None)).collect();
    each(&page.roots, &mut |block| {
        let words = Words::split(block.raw());
        for word in &words {
            if let Some(shared) = twice.get_mut(word) {
                *shared = Some(
                    shared
                        .take()
                        .map_or(words.clone(), |s: HashSet<_>| &s & &words),
                );
            }
        }
    });
    let shared = |(word, shared): (String, Option<_>)| (word, shared.unwrap_or_default());
    twice.into_iter().map(shared).collect()
}

/// The blocks the page says a program took words out of.
fn named(world: &World) -> Vec<String> {
    let taken = world.p.written.taken.get(world.key).into_iter().flatten();
    taken.flat_map(|taken| taken.blocks.clone()).collect()
}

/// `Err`: what went wrong, and how it came to it.
fn run(seed: u64, steps: usize) -> Result<(bool, Vec<&'static str>), String> {
    let mut world = World::new(seed);
    world.log.push(format!("the file\n{}", world.file()));
    for _ in 0..steps {
        world.step();
    }
    let result = world.check();
    let asks = world.asks();
    let end = format!(
        "the page\n{}\nthe file\n{}",
        world.window.text,
        world.file()
    );
    result
        .map(|()| (asks, world.assumed.clone()))
        .map_err(|why| format!("{why}\n{}\n{end}", world.log.join("\n")))
}

#[test]
fn typing_beside_programs_loses_and_restores_nothing() {
    let cases = std::env::var("TINE_OUTSIDE_CASES").ok();
    let cases = cases.map_or(300, |n| n.parse().unwrap());
    let from = std::env::var("TINE_OUTSIDE_FROM").ok();
    let from = from.map_or(1, |n| n.parse().unwrap());
    let next = std::sync::atomic::AtomicU64::new(from);
    let found = Mutex::new((0_u64, BTreeMap::<String, (u64, String)>::new()));
    let assumed = Mutex::new(BTreeMap::<&str, Vec<u64>>::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| loop {
                let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if seed >= from + cases {
                    return;
                }
                // The shortest run of the seed that fails.
                let failed = match run(seed, 8) {
                    Ok((asks, taken_for_granted)) => {
                        found.lock().unwrap().0 += u64::from(asks);
                        let mut assumed = assumed.lock().unwrap();
                        for what in taken_for_granted {
                            let seeds = assumed.entry(what).or_default();
                            seeds.extend((seeds.last() != Some(&seed)).then_some(seed));
                        }
                        None
                    }
                    Err(_) => (1..=8).find_map(|steps| {
                        let why = run(seed, steps).err()?;
                        Some(format!("seed {seed}, {steps} steps: {why}"))
                    }),
                };
                if let Some(why) = failed {
                    let what = why.lines().next().unwrap().split(": ").nth(1).unwrap();
                    let what: Vec<_> = what.split(' ').filter(|w| !w.ends_with('z')).collect();
                    let mut found = found.lock().unwrap();
                    let kind = found.1.entry(what.join(" ")).or_insert((0, why.clone()));
                    kind.0 += 1;
                    if why.len() < kind.1.len() {
                        kind.1 = why;
                    }
                }
            });
        }
    });
    let (asked, failed) = found.into_inner().unwrap();
    println!("{cases} sequences, {asked} ended with a question");
    println!("taken for granted, by seed: {:?}", assumed.lock().unwrap());
    for (what, (times, smallest)) in &failed {
        println!("==== {times} times {what}\n{smallest}\n");
    }
    assert!(failed.is_empty(), "{} kinds of fault", failed.len());
}

/// What comes of a late text: whether it clashed with one that was in no file,
/// what the page and the file have, and what it asks from.
struct Late {
    clash: bool,
    asks: Option<Base>,
    page: String,
    file: String,
    log: String,
}

/// Text typed on the page before a command's change arrives when that change is
/// in the file, or while its save waits for a program that has just written.
fn late(seed: u64, saved: bool) -> Option<Late> {
    let mut world = World::new(seed);
    world.wait(3000);
    world.window.composing = true;
    let file = world.file();
    world.put(&file, false);
    if !world.command(seed % 2 == 0) {
        return None;
    }
    while world.landing.is_some() {
        world.steps(1);
    }
    if saved {
        world.wait(5000);
        assert!(world.page()?.clean(), "{}", world.log.join("\n"));
    }
    world.types();
    world.send();
    let clash = world.page()?.first.is_some();
    world.wait(31_000);
    let page = world.page()?;
    Some(Late {
        clash,
        asks: page.conflict.then(|| page.base.clone()),
        page: text_of(&page.buf),
        file: world.file(),
        log: world.log.join("\n"),
    })
}

#[test]
fn a_late_text_ends_the_same_before_and_after_the_other_change_is_saved() {
    let env = |name, or| std::env::var(name).map_or(or, |n| n.parse::<u64>().unwrap());
    let (cases, from) = (env("TINE_OUTSIDE_CASES", 300), env("TINE_OUTSIDE_FROM", 1));
    let next = std::sync::atomic::AtomicU64::new(from);
    let count = Mutex::new([0, 0, 0]);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| loop {
                let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if seed >= from + cases {
                    return;
                }
                let (Some(before), Some(after)) = (late(seed, false), late(seed, true)) else {
                    continue;
                };
                let one = [true, before.asks.is_some(), before.clash];
                let mut count = count.lock().unwrap();
                (count.iter_mut().zip(one)).for_each(|(all, one)| *all += u64::from(one));
                drop(count);
                assert!(
                    (&before.asks, &before.page, &before.file)
                        == (&after.asks, &after.page, &after.file),
                    "seed {seed}\n{}\nbefore: asks {}\n{}\nfile\n{}\nafter: asks {}\n{}\nfile\n{}",
                    before.log,
                    before.asks.is_some(),
                    before.page,
                    before.file,
                    after.asks.is_some(),
                    after.page,
                    after.file
                );
            });
        }
    });
    let [done, asked, clashed] = count.into_inner().unwrap();
    println!(
        "{done} late texts, {asked} ended with a question, {clashed} clashed with text in no file"
    );
    assert!(done > cases / 2 && (clashed > 0 || cases < 100));
}

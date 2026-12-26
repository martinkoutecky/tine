//! What a page does when another program writes it while its user types: named
//! cases on real files, with a clock the test moves. The thousands made from a
//! seed are in `outside_random_tests`.
use super::native_cost::ManualClock;
use super::production::ProductionIo;
use super::progress::Progress;
use super::*;
use std::fs;

struct W {
    p: Progress<ProductionIo, ManualClock>,
    root: tempfile::TempDir,
    key: &'static str,
    written: Option<u64>,
    version: u64,
    shown: String,
}

impl W {
    fn new(key: &'static str, text: Option<&str>) -> Self {
        let root = tempfile::tempdir().unwrap();
        for dir in ["graph", "app"] {
            fs::create_dir_all(root.path().join(dir)).unwrap();
        }
        if let Some(text) = text {
            fs::write(root.path().join("graph").join(key), text).unwrap();
        }
        let p = Progress::new(Self::host(root.path(), key), ManualClock(100_000.into()));
        let mut w = Self {
            p,
            root,
            key,
            written: Some(0),
            version: 0,
            shown: String::new(),
        };
        w.request(RequestKind::Open);
        w.wait(3000);
        w.look();
        w
    }

    fn host(root: &std::path::Path, key: &str) -> Host<ProductionIo> {
        let (graph, app) = (root.join("graph"), root.join("app"));
        let io = ProductionIo::attach(&graph, &app, "test-graph", &graph);
        let locks = [key, "x.md", "y.md"].map(|key| (key.to_owned(), Arc::new(Mutex::new(()))));
        Host::new(io, locks.into())
    }

    fn path(&self) -> std::path::PathBuf {
        self.root.path().join("graph").join(self.key)
    }

    fn file(&self) -> Option<String> {
        fs::read_to_string(self.path()).ok()
    }

    fn page(&self) -> &Page {
        &self.p.host.pages[self.key]
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(self.page().buf.as_deref().unwrap_or_default()).into_owned()
    }

    fn asks(&self) -> bool {
        self.page().conflict
    }

    fn look(&mut self) {
        (self.version, self.shown) = (self.page().version, self.text());
    }

    fn request(&mut self, kind: RequestKind) {
        let host = &self.p.host;
        let request = Request {
            id: host.last_admitted + 1,
            generation: host.generation,
            page: self.key.into(),
            kind,
        };
        assert_eq!(
            self.p.with_host(|host| host.admit(request)),
            Disposition::Applied
        );
        self.run();
    }

    fn run(&mut self) {
        let mut file = self.file();
        for _ in 0..500 {
            let step = self.p.poll();
            let now = self.file();
            if now != file {
                (self.written, file) = (None, now);
            }
            if !matches!(step, Disposition::Applied | Disposition::Pending) {
                self.p.take_events();
                return;
            }
        }
        panic!("the host never rests");
    }

    /// Typed on what the window shows (`look`).
    fn types(&mut self, text: &str) {
        let (version, from) = (self.version, self.shown.clone());
        let bytes: Text = Some(Arc::from(text.as_bytes()));
        let held = self.page().version == version;
        let from = (!held).then(|| Some(Arc::from(from.as_bytes())));
        self.request(RequestKind::Submit {
            bytes,
            version,
            resolve: None,
            from,
        });
        self.shown = text.into();
        if held {
            // The answer names its version, unless the save joined it already.
            self.version = self.page().version;
        }
    }

    fn program(&mut self, text: Option<&str>) {
        match text {
            Some(text) => fs::write(self.path(), text).unwrap(),
            None => fs::remove_file(self.path()).unwrap(),
        }
        self.written = Some(self.p.clock.0.get());
        let key = self.key;
        let _ = self.p.with_host(|host| host.observe_read(key));
        self.run();
    }

    fn wait(&mut self, ms: u64) {
        let end = self.p.clock.0.get() + ms;
        while self.p.clock.0.get() < end {
            let now = self.p.clock.0.get();
            let next = self.p.next_deadline().unwrap_or(end).clamp(now + 1, end);
            self.p.clock.0.set(next);
            if let Some(written) = self.written {
                let date =
                    std::time::SystemTime::now() - std::time::Duration::from_millis(next - written);
                if let Ok(file) = fs::File::options().append(true).open(self.path()) {
                    file.set_modified(date).unwrap();
                }
            }
            self.run();
        }
    }

    fn kill(&mut self) {
        self.p.host.stop();
        let clock = ManualClock(self.p.clock.0.get().into());
        let mut host = Self::host(self.root.path(), self.key);
        host.stop();
        host.launch();
        self.p = Progress::new(host, clock);
        self.request(RequestKind::Open);
        let key = self.key;
        let _ = self.p.with_host(|host| host.observe_read(key));
        self.run();
        self.look();
    }

    fn notice(&self) -> Vec<String> {
        self.p
            .notice(self.key)
            .taken
            .map_or_else(Vec::new, |taken| taken.blocks)
    }

    /// [`PageHost::answer_taken`].
    fn answer(&mut self, put_back: bool) {
        let taken = self.p.written.taken(self.key);
        if let Some(taken) = taken.filter(|_| put_back) {
            assert!(self.page().clean(), "what was typed is saved first");
            let (bytes, from) = (taken.saved, Some(taken.from));
            self.request(RequestKind::Submit {
                bytes,
                version: u64::MAX,
                resolve: None,
                from,
            });
        }
        self.p.written.answered(self.key, put_back);
    }
}

fn saved(before: &str, typed: &str) -> W {
    let mut w = W::new("a.md", Some(before));
    w.types(typed);
    w.wait(3000);
    assert_eq!(w.file().as_deref(), Some(typed));
    w.look();
    w
}

fn held(before: &str, typed: &str) -> W {
    let mut w = W::new("a.md", Some(""));
    w.program(Some(before));
    w.look();
    w.wait(200);
    w.types(typed);
    assert_eq!(w.file().as_deref(), Some(before));
    w
}

/// The page is `was`, the user makes it `mine` and a program `theirs`: the
/// same comes of it when the program wrote first, and when it wrote while the
/// user's text waited.
fn meet(key: &'static str, was: &str, mine: &str, theirs: &str) -> (Option<String>, bool) {
    let ends = [true, false].map(|first| {
        let mut w = W::new(key, Some(was));
        if first {
            w.program(Some(theirs));
            w.types(mine);
        } else {
            fs::write(w.path(), was).unwrap();
            w.written = Some(w.p.clock.0.get());
            w.types(mine);
            w.program(Some(theirs));
        }
        w.wait(20_000);
        assert!(w.asks() || w.file() == Some(w.text()), "it is not saved");
        assert!(!w.asks() || w.file().as_deref() == Some(theirs));
        (Some(w.text()), w.asks())
    });
    assert_eq!(ends[0], ends[1], "{was:?} {mine:?} {theirs:?}");
    ends.into_iter().next().unwrap()
}

#[test]
fn both_changes_are_in_the_page_and_in_its_file() {
    let four = "- one\n- two\n- three\n- four\n";
    let two = "- one\n- two typed\n- three\n- four\n";
    let end = "- one\n- two at the end\n";
    for (key, was, mine, theirs, want) in [
        (
            "a.md",
            four,
            two,
            "- one\n- two\n- three\n- four agent\n",
            "- one\n- two typed\n- three\n- four agent\n",
        ),
        (
            "a.md",
            end,
            "- one\n- two at the end typed\n",
            "- one\n- agent two at the end\n",
            "- one\n- agent two at the end typed\n",
        ),
        (
            "a.org",
            "* one\n* two\n** three\n",
            "* one\n* two typed\n** three\n",
            "* one\n* two\n** three agent\n* four agent\n",
            "* one\n* two typed\n** three agent\n* four agent\n",
        ),
        // New blocks in one place: the user's first.
        (
            "a.md",
            "- one\n",
            "- one\n- typed\n",
            "- one\n- agent\n",
            "- one\n- typed\n- agent\n",
        ),
        // Layout only: the file keeps its own.
        (
            "a.md",
            four,
            two,
            "- one\r\n- two\r\n- three\r\n- four\r\n",
            "- one\r\n- two typed\r\n- three\r\n- four\r\n",
        ),
        (
            "a.md",
            four,
            two,
            "- one\n- two\n- three\n- four",
            "- one\n- two typed\n- three\n- four",
        ),
        (
            "a.md",
            four,
            two,
            "- one\n- two\n\n- three\n- four\n",
            "- one\n- two typed\n\n- three\n- four\n",
        ),
        (
            "a.md",
            four,
            two,
            "- one\n- two\n- three  \n- four\n",
            "- one\n- two typed\n- three  \n- four\n",
        ),
    ] {
        assert_eq!(meet(key, was, mine, theirs), (Some(want.into()), false));
    }
}

#[test]
fn a_place_both_changed_asks() {
    let was = "- one\n- call Ann today\n";
    let ann = |with: &str| format!("- one\n{with}\n");
    for (mine, theirs) in [
        ("- call Eve today", "- call Bob today"),
        ("- DONE call Ann today", "- call Bob today"),
        ("- call Ann today\n  due:: now", "- call Ann today please"),
        (
            "- call Ann today please",
            "<<<<<<< HEAD\n- call Ann today\n=======\n- call Bob\n>>>>>>> x",
        ),
        // Whose task it was typed at, nobody can say.
        (
            "- call Ann today please",
            "- call Bob today\n- call Ann tonight",
        ),
        (
            "- call Ann today\n\t- her number",
            "- call Bob today\n- call Ann tonight",
        ),
    ] {
        let (text, asks) = meet("a.md", was, &ann(mine), &ann(theirs));
        assert_eq!((text, asks), (Some(ann(mine)), true));
    }
    // Removed there, changed here.
    let (text, asks) = meet("a.md", was, &ann("- call Ann today please"), "- one\n");
    assert_eq!((text, asks), (Some(ann("- call Ann today please")), true));
}

/// Killed at any step of a joined save, and the file written again since:
/// both texts are there at the end, each once.
#[test]
fn a_kill_in_a_joined_save_loses_nothing() {
    let before = "- a b c d\n- e f g h\n- i j k l\n";
    let (typed, theirs) = (
        "- a b c d typed\n- e f g h\n- i j k l\n",
        "- a b c d\n- e f g h theirs\n- i j k l\n",
    );
    let both = "- a b c d typed\n- e f g h theirs\n- i j k l\n";
    let more = "- i j k l later\n";
    for again in [false, true] {
        for cut in 0..40 {
            let mut w = held(before, typed);
            w.program(Some(theirs));
            w.wait(1990);
            w.p.clock.0.set(w.p.clock.0.get() + 20);
            for _ in 0..cut {
                w.p.poll();
            }
            let mut want = both.to_owned();
            if again {
                let now = w.file().unwrap().replace("- i j k l\n", more);
                fs::write(w.path(), now).unwrap();
                want = want.replace("- i j k l\n", more);
            }
            w.kill();
            w.wait(20_000);
            assert_eq!((w.text(), w.asks()), (want.clone(), false), "step {cut}");
            assert_eq!(w.file(), Some(want));
        }
    }
}

/// The words a program took out are named while they are out, and not again
/// once they were left out.
#[test]
fn only_words_that_are_gone_are_named() {
    let (old, new) = ("- a b c d\n", "- a b c d typed\n");
    let named = ["a b c d typed"];
    // Emptied, or an older page, and then written whole.
    for first in ["", old] {
        let mut w = saved(old, new);
        w.program(Some(first));
        assert_eq!(w.notice(), named);
        w.wait(100);
        w.program(Some(new));
        assert!(w.notice().is_empty());
    }
    let mut w = saved(old, new);
    w.program(Some(old));
    w.answer(false);
    w.program(Some("- a b c d\n- unrelated\n"));
    assert!(w.notice().is_empty());
    // Written by a program, and taken out by it.
    let mut w = saved(old, "- a b c d typed\n");
    w.program(Some("- a b c d typed\n- log line\n"));
    w.wait(3000);
    w.look();
    w.types("- a b c d typed on\n- log line\n");
    w.wait(3000);
    w.program(Some("- a b c d typed on\n"));
    assert!(w.notice().is_empty());
    // Taken out twice, and put back twice.
    let mut w = saved(old, new);
    for _ in 0..2 {
        w.program(Some(old));
        assert_eq!(w.notice(), named);
        w.wait(3000);
        w.answer(true);
        w.wait(3000);
        assert_eq!(w.file().as_deref(), Some(new));
        assert!(w.notice().is_empty() && !w.asks());
    }
}

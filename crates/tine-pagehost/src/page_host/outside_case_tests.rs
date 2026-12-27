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

/// The page asks about a block, and a program that had read the file before all
/// that writes it: nobody disputes the block any more, and what that program
/// took out is named. It is the same whether the first program's write was seen
/// before the user typed or after.
#[test]
fn a_late_program_while_the_page_asks() {
    let page = |one: &str, two: &str| format!("- one{one}\n- {two}\n- three\n- four");
    for seen_first in [true, false] {
        let mut w = saved(&(page("", "two") + "\n"), &(page(" saved", "two") + "\n"));
        let (typed, agent) = (
            page(" saved", "typed") + "\n",
            page(" saved", "agent") + "\n",
        );
        if seen_first {
            w.program(Some(&agent));
            w.types(&typed);
        } else {
            fs::write(w.path(), &agent).unwrap();
            w.written = Some(w.p.clock.0.get());
            w.types(&typed);
            w.program(Some(&agent));
        }
        w.wait(3000);
        assert_eq!((w.text(), w.asks()), (typed, true));
        w.program(Some(&(page("", "two") + " late\n")));
        w.wait(20_000);
        assert_eq!((w.text(), w.asks()), (page("", "typed") + " late\n", false));
        assert_eq!(w.file(), Some(w.text()));
        assert_eq!(w.notice(), ["one saved"]);
    }
}

/// The page asks, and a text typed on an older page clashes with it too: both
/// stand there. They do not stay both without an answer when the program takes
/// its change back.
#[test]
fn two_texts_of_one_block_ask_until_the_user_answers() {
    let (was, x) = ("- one two three\n- x\n", "- one two mine\n- x\n");
    let mut w = W::new("a.md", Some(was));
    let version = w.version;
    w.program(Some("- one two theirs\n- x\n"));
    w.types(x);
    w.wait(3000);
    assert_eq!((w.text().as_str(), w.asks()), (x, true));
    (w.version, w.shown) = (version, was.into());
    w.types("- one two other\n- x\n");
    let both = "- one two other\n- x\n- one two mine\n";
    assert_eq!((w.text().as_str(), w.asks()), (both, true));
    w.program(Some(was));
    w.wait(20_000);
    assert_eq!((w.text().as_str(), w.asks()), (both, true));
    assert_eq!(w.file().as_deref(), Some(was));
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
    // The rest of the page goes later: that is another change.
    let mut w = saved("- a\n- b\n", "- a typed\n- b too\n");
    w.program(Some("- a\n- b too\n"));
    assert_eq!(w.notice(), ["a typed"]);
    w.wait(70_000);
    w.program(Some(""));
    assert_eq!(w.notice(), ["a typed"]);
    w.program(Some("- a typed\n"));
    assert!(w.notice().is_empty());
    // What stood there before stays so when the user leaves theirs out.
    let mut w = saved(old, "- a b c typed\n- e\n");
    w.program(Some("- a b c d\n- e\n"));
    w.look();
    w.types("- a b c d\n- e f\n");
    w.wait(3000);
    w.answer(false);
    w.program(Some(""));
    assert_eq!(w.notice(), ["e f"]);
}

/// Two texts clash that are both in no file yet, and Tine is killed once they
/// are recorded: both are there afterwards.
#[test]
fn a_kill_after_a_clash_keeps_both_texts() {
    let mut w = held("- a b c d\n", "- a b c d other\n");
    (w.version, w.shown) = (0, "- a b c d\n".into());
    w.types("- a b c d typed\n");
    w.wait(900);
    assert_eq!(w.file().as_deref(), Some("- a b c d\n"));
    w.kill();
    w.wait(20_000);
    assert!(w.asks());
    assert!(w.text().contains("typed") && w.text().contains("other"));
}

/// A page asks though its file has the same text, as after a crash: what is
/// typed on it is recorded all the same.
#[test]
fn text_typed_while_the_page_asks_about_its_own_file_outlives_a_kill() {
    let mine = "- new b c\n-\n\t- same\n- x y\n";
    let mut w = held("- old b c\n-\n- x y\n", mine);
    w.wait(900);
    fs::write(w.path(), format!("{mine}- e f\n")).unwrap();
    w.kill();
    w.wait(20_000);
    assert_eq!((w.asks(), w.file()), (true, Some(w.text())));
    w.look();
    w.types(&format!("{mine}- e f\n- typed\n"));
    w.wait(20_000);
    w.kill();
    w.wait(20_000);
    assert!(w.text().contains("typed"), "{}", w.text());
}

/// Typed on a page whose deletion has not taken the file away: what was
/// deleted is not back beside it without a question, nor is it after a kill,
/// and nothing asks once the file is gone.
#[test]
fn deleted_blocks_come_back_with_a_question_only() {
    let (old, new) = ("- deleted\n", "- typed\n");
    for (fails, killed, agent) in [
        (0, false, false),
        (1, false, false),
        (9, false, false),
        (9, true, false),
        (9, false, true),
        (9, true, true),
    ] {
        let case = format!("fails {fails} times, killed {killed}, written on {agent}");
        let mut w = W::new("a.md", Some(old));
        let faults = vec![std::io::ErrorKind::Other; fails];
        (w.p.host.fs.faults).insert(super::io::Phase::TrashMove, faults.into());
        let version = w.version;
        w.request(RequestKind::Submit {
            bytes: None,
            version,
            resolve: None,
            from: None,
        });
        w.look();
        w.types(new);
        if agent {
            w.program(Some("- deleted\n- agent\n"));
        }
        w.wait(900);
        if killed {
            w.kill();
        }
        w.wait(40_000);
        assert_eq!(w.text(), new, "{case}");
        let file = w.file();
        assert!(w.asks() || file.as_deref() == Some(new), "{case}: {file:?}");
        assert_eq!(w.asks(), fails > 0, "{case}: {file:?}");
    }
}

/// Recovered text whose base nobody knows is asked about when the file has
/// other text, and is the page when the file has the same.
#[test]
fn text_over_an_unknown_base_asks() {
    for (file, asks) in [("- other\n", true), ("- typed\n", false)] {
        let mut w = W::new("a.md", Some("- a\n"));
        w.program(Some("- b\n"));
        w.look();
        w.types("- typed\n");
        w.p.with_host(|host| {
            let mut page = host.pages["a.md"].clone();
            page.base = Base::Unknown;
            let keys = BTreeSet::from(["a.md".into()]);
            host.with_locks(&keys, |host| host.set_page("a.md", Some(page)));
        });
        w.program(Some(file));
        w.wait(20_000);
        assert_eq!((w.text().as_str(), w.asks()), ("- typed\n", asks));
        assert_eq!(w.file().as_deref(), Some(file));
    }
}

/// What a question is asked from was in a file: words that never were, there,
/// would go without a word when a program writes a page without them.
#[test]
fn a_question_is_asked_from_text_a_file_had() {
    let mut w = held("- a\n- b\n", "- a mine\n- b\n");
    w.program(Some("- a theirs\n- b\n"));
    w.wait(20_000);
    assert!(w.asks());
    w.look();
    w.types("- a mine\n- b new\n");
    w.types("- a mine\n- b new one\n");
    (w.version, w.shown) = (0, "- a mine\n- b new\n".into());
    w.types("- a mine\n- b new two\n");
    let Base::Known(Some(from)) = &w.page().base else {
        panic!("it has a file");
    };
    let from = String::from_utf8_lossy(from).into_owned();
    assert_eq!(from, "- a\n- b\n");
    w.program(Some("- a theirs\n- b\n- c\n"));
    w.wait(20_000);
    let text = w.text();
    assert!(w.asks() && ["new", "one", "two"].iter().all(|word| text.contains(word)));
}

/// "Keep mine" was said to a page that had no file. A program has written one
/// by then, seen or not, or writes it before the save ends: the page asks about it,
/// and neither text stands twice.
#[test]
fn keep_mine_over_no_file_asks_about_one_written_since() {
    for when in ["seen", "unseen", "since", "since, typed on"] {
        let (old, mine) = ("- a\n- b\n", "- typed here\n- b\n");
        let mut w = held(old, mine);
        w.program(None);
        w.wait(20_000);
        assert!(w.asks());
        match when {
            "seen" => w.program(Some(old)),
            "unseen" => fs::write(w.path(), old).unwrap(),
            _ => {}
        }
        if when.starts_with("since") {
            // Its save fails, and runs again later.
            let faults = &mut w.p.host.fs.faults;
            let fault = [std::io::ErrorKind::Other].into();
            faults.insert(super::io::Phase::PageTemp, fault);
        }
        let version = w.page().version;
        w.request(RequestKind::Submit {
            bytes: Some(Arc::from(mine.as_bytes())),
            version,
            resolve: Some(None),
            from: None,
        });
        if when.starts_with("since") {
            assert_eq!(w.file(), None, "its save is still to come");
            w.program(Some(old));
        }
        let mut mine = mine.to_owned();
        if when.ends_with("on") {
            w.look();
            mine += "- on\n";
            w.types(&mine);
        }
        w.wait(20_000);
        assert_eq!((w.text(), w.asks()), (mine, true), "{when}");
        assert_eq!(w.file().as_deref(), Some(old), "{when}");
    }
}

/// A block the user removed while half a program's write was in the file, which
/// had it no more either, does not come back with the rest of that write.
#[test]
fn a_block_removed_during_a_half_write_stays_removed() {
    let (whole, half) = ("- a\n- gone\n", "- a\n");
    let mut w = saved("- a\n", whole);
    w.look();
    w.program(Some(half));
    w.types(half);
    w.program(Some(whole));
    w.wait(20_000);
    assert_eq!((w.text().as_str(), w.asks()), (half, false));
    assert_eq!(w.file().as_deref(), Some(half));
}

/// Two writes, one after the other, change other blocks under a blank one while
/// the user's text waits: the second asks no more than the first.
#[test]
fn a_second_write_beside_unsaved_text_asks_nothing() {
    let page = |mine: &str, theirs: &str, last: &str| {
        format!("-\n\t- one two {mine} three\n\t- four five {theirs} six\n- end {last}\n")
    };
    let read = |text: &str| {
        let mut page = tine_text::doc::parse_page(Format::Md, text, false).0;
        for (block, key) in page.roots.iter_mut().zip(["blank", "end"]) {
            block.uuid = key.into();
            for (at, child) in block.children.iter_mut().enumerate() {
                child.uuid = format!("child {at}").into();
            }
        }
        Arc::new(page)
    };
    let (old, typed) = (page("a", "b", "c"), page("typed", "b", "c"));
    let mut w = W::new("a.md", Some(&old));
    let documents = w.p.host.documents.of("a.md");
    for text in [&old, &typed] {
        documents.keep(&Some(Arc::from(text.as_bytes())), &read(text));
    }
    w.program(Some(&page("a", "b", "first")));
    w.types(&typed);
    // The two are joined, and the save of that has not begun.
    let file = fs::File::options().append(true).open(w.path()).unwrap();
    let date = std::time::SystemTime::now() - std::time::Duration::from_secs(9);
    file.set_modified(date).unwrap();
    w.p.clock.0.set(w.p.clock.0.get() + 9_000);
    while w.page().unjoined {
        w.p.poll();
    }
    w.program(Some(&page("a", "second", "first")));
    w.wait(20_000);
    assert_eq!(
        (w.text(), w.asks()),
        (page("typed", "second", "first"), false)
    );
}

/// The late text was typed on an older page than its file has: a program that
/// writes that file once more does not answer for the user.
#[test]
fn a_file_written_again_does_not_end_a_question_about_a_late_text() {
    let (old, file) = ("- a b c d\n- x\n", "- a theirs b c d\n- x\n");
    let mut w = W::new("a.md", Some(old));
    w.program(Some(file));
    w.look();
    w.types("- a theirs b c d here\n- x\n");
    (w.version, w.shown) = (0, old.into());
    w.types("- a mine b c d\n- x\n");
    w.wait(20_000);
    assert!(w.asks());
    w.program(Some(file));
    w.wait(20_000);
    assert!(w.asks() && w.text().contains("mine"));
    assert_eq!(w.file().as_deref(), Some(file));
}

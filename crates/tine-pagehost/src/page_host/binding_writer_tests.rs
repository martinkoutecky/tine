//! Another program is still writing the page's file: no save goes over it
//! (`Timing::settled`), against a real Store.
use super::*;
use std::io::Write;

impl Live {
    /// Whether the page's file or a draft of it has `word`.
    fn keeps(&self, key: &str, word: &str) -> bool {
        let drafts = self.app().join("drafts-v2").join("test-graph");
        let drafted = |name: &String| {
            let bytes = fs::read(drafts.join(name)).unwrap_or_default();
            String::from_utf8_lossy(&bytes).contains(word)
        };
        self.disk(key).contains(word) || self.drafts().iter().any(drafted)
    }

    /// File times move in steps (4 ms on Linux). A write of the same length in
    /// the step of Tine's save cannot be told from that save.
    fn until_file_times_move(&self, key: &str) {
        let probe = self.app().join("probe");
        let time = |path: &Path| fs::metadata(path).unwrap().modified().unwrap();
        loop {
            fs::write(&probe, "probe").unwrap();
            if time(&probe) > time(&self.root.join(key)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn until_kept(&self, key: &str, word: &str, bound: Duration) {
        let deadline = Instant::now() + bound;
        while !self.keeps(key, word) {
            assert!(Instant::now() < deadline, "{word:?} is in no file");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

const FIRST: &str = "- one\n";
const SAVED: &str = "- one\n- two\n";

/// The user saved `SAVED` over `FIRST`. A program then empties the file, or
/// appends to it, writes `first`, waits a second and writes the rest through the
/// same handle, while the user types.
fn written_in_two_parts(truncate: bool, first: &str) {
    let live = Live::new(&[("pages/a.md", FIRST)]);
    let (key, page) = live.open("pages/a.md");
    let id = live.submit(&key, SAVED, page.version, None).unwrap();
    live.answer(&key, id);
    live.until_indexed(&key, SAVED);
    live.until_file_times_move(&key);
    let mut options = fs::OpenOptions::new();
    let mut program = (options.write(true).append(!truncate).truncate(truncate))
        .open(live.root.join(&key))
        .unwrap();
    program.write_all(first.as_bytes()).unwrap();
    let now = live.disk(&key);
    if now != SAVED {
        live.wait(&key, "the first part", |mail| {
            (mail.page.as_ref()).is_some_and(|page| page.disk == Some(token(&now)))
        });
    }
    let typed = format!("{now}- typed\n");
    live.submit(&key, &typed, live.version(&key), None).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    live.until_kept(&key, "typed", Duration::from_millis(500));
    program.write_all(b"- the rest\n").unwrap();
    drop(program);
    std::thread::sleep(Duration::from_secs(4));
    let disk = live.disk(&key);
    assert!(disk.contains("the rest"), "{first:?}: lost from {disk:?}");
    assert!(live.keeps(&key, "typed"), "{first:?}: the typed word");
    live.host.stop();
}

#[test]
fn a_program_that_empties_the_file_first_keeps_the_rest_of_its_text() {
    written_in_two_parts(true, "");
}

#[test]
fn a_program_that_appends_in_two_parts_keeps_the_rest_of_its_text() {
    written_in_two_parts(false, "- three\n");
}

/// The first part is the text Tine saw last before its own save.
#[test]
fn a_first_part_equal_to_the_text_before_tines_save_is_another_programs() {
    written_in_two_parts(true, FIRST);
}

/// The first part is the text Tine has just saved: no byte tells it apart.
#[test]
fn a_first_part_equal_to_the_text_tine_just_saved_is_another_programs() {
    written_in_two_parts(true, SAVED);
}

/// After Tine's own save there is nothing to wait for.
#[test]
fn a_page_nobody_else_writes_is_saved_without_a_wait() {
    let live = Live::new(&[("pages/a.md", FIRST)]);
    let (key, _) = live.open("pages/a.md");
    for n in 0..4 {
        let typed = format!("- typed {n}\n");
        let started = Instant::now();
        live.submit(&key, &typed, live.version(&key), None).unwrap();
        live.until_disk(&key, &typed);
        let took = started.elapsed();
        assert!(took < Duration::from_millis(1900), "save {n}: {took:?}");
        live.until_indexed(&key, &typed);
    }
    assert!(live.drafts().is_empty());
    live.host.stop();
}

/// A page that waits has its text in a draft at once, also in a stop, which
/// waits for the save and leaves no draft.
#[test]
fn a_page_that_waits_has_a_draft_also_while_tine_stops() {
    for stop in [None, Some(StopMode::Switch), Some(StopMode::Restore)] {
        let live = Live::new(&[("pages/a.md", FIRST)]);
        let (key, _) = live.open("pages/a.md");
        let theirs = live.external(&key, SAVED);
        let typed = "- one\n- two typed\n";
        let started = Instant::now();
        let id = live.submit(&key, typed, theirs.version, None).unwrap();
        live.answer(&key, id);
        if let Some(mode) = stop {
            assert!(live.host.stop_begin(id, mode));
        }
        live.until_kept(&key, "typed", Duration::from_millis(1000));
        assert_eq!(live.disk(&key), SAVED, "the save waits");
        if stop.is_some() {
            assert_eq!(live.until_stop(), StopState::Ready);
            assert!(live.drafts().is_empty());
        } else {
            live.until_disk(&key, typed);
        }
        assert_eq!(live.disk(&key), typed);
        assert!(started.elapsed() > Duration::from_millis(1500), "it waited");
        live.host.stop();
    }
}

/// The word typed on `key`, which another program has just written, is on disk
/// within the time a save takes on any page, though no draft of it can be made.
fn kept_without_a_draft(live: &Live, key: &str, case: &str) {
    let theirs = live.external(key, SAVED);
    let typed = "- one\n- two typed\n";
    let id = live.submit(key, typed, theirs.version, None).unwrap();
    live.answer(key, id);
    let started = Instant::now();
    while !live.keeps(key, "typed") {
        let took = started.elapsed();
        assert!(took < Duration::from_millis(1700), "{case}: in memory only");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// No draft can be made: the one draft worker still removes another page's
/// draft, the page's own draft fails, or the draft folder takes none. The save
/// then waits no longer than on a page nobody else writes.
#[test]
fn a_page_whose_draft_cannot_be_made_does_not_wait() {
    use crate::page_host::io::Phase;
    let files = [("pages/a.md", FIRST), ("pages/b.md", FIRST)];

    let live = Live::new(&files);
    let (a, _) = live.open("pages/a.md");
    let (b, _) = live.open("pages/b.md");
    let theirs = live.external(&b, SAVED);
    live.faults(Phase::DraftUnlink, 1000);
    live.submit(&b, "- other\n", theirs.version, None).unwrap();
    live.until_disk(&b, "- other\n");
    // Its draft's removal has failed often enough to be tried seldom.
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(live.drafts().len(), 1, "the old draft stays");
    kept_without_a_draft(&live, &a, "the worker is occupied");
    live.host.stop();

    let live = Live::new(&files);
    let (a, _) = live.open("pages/a.md");
    live.faults(Phase::DraftTemp, 1000);
    kept_without_a_draft(&live, &a, "the draft fails");
    live.host.stop();

    let live = Live::unowned(&files);
    let (a, _) = live.open("pages/a.md");
    kept_without_a_draft(&live, &a, "no draft folder");
    live.host.stop();
}

/// A file that is gone is no text: its removal starts no wait and ends one that
/// runs. Kept by the user, the typed text is a file again at once.
#[test]
fn a_removed_file_is_not_waited_for() {
    for waits in [false, true] {
        let live = Live::new(&[("pages/a.md", FIRST)]);
        live.submits_wait();
        let (key, page) = live.open("pages/a.md");
        let version = match waits {
            true => live.external(&key, SAVED).version,
            false => page.version,
        };
        let typed = "- one\n- two typed\n";
        live.submit(&key, typed, version, None).unwrap();
        fs::remove_file(live.root.join(&key)).unwrap();
        live.wait(&key, "the removal", |mail| {
            (mail.page.as_ref()).is_some_and(|page| page.disk == Some(DiskToken::NoFile))
        });
        let (session, removed) = (live.host.session(), Instant::now());
        let (id, version) = (live.id(), live.version(&key));
        let kept = live.host.discard(session, id, &key, version, Some(true));
        kept.unwrap();
        assert!(live.answer(&key, id).answer.unwrap().took);
        while !live.root.join(&key).exists() {
            let took = removed.elapsed();
            assert!(
                took < Duration::from_millis(1700),
                "waits {waits}: {took:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(live.disk(&key), typed);
        live.host.stop();
    }
}

/// A program deletes the file, writes the first half a second later and the
/// rest after another second, while the user types a word every 100 ms.
#[test]
fn a_program_that_deletes_the_file_and_writes_it_anew_keeps_all_its_text() {
    let live = Live::new(&[("pages/a.md", FIRST)]);
    let (key, page) = live.open("pages/a.md");
    let path = live.root.join(&key);
    let program = std::thread::spawn(move || {
        let second = Duration::from_secs(1);
        std::thread::sleep(Duration::from_millis(250));
        fs::remove_file(&path).unwrap();
        std::thread::sleep(second);
        let mut file = fs::File::create(&path).unwrap();
        file.write_all(b"- the first half\n").unwrap();
        std::thread::sleep(second);
        file.write_all(b"- the rest\n").unwrap();
    });
    let (mut typed, mut version) = (FIRST.to_owned(), page.version);
    for n in 0..30 {
        typed += &format!("- typed{n}.\n");
        let id = live.submit(&key, &typed, version, None).unwrap();
        version = live.answer(&key, id).page.unwrap().version;
        std::thread::sleep(Duration::from_millis(100));
    }
    program.join().unwrap();
    std::thread::sleep(Duration::from_secs(4));
    let disk = live.disk(&key);
    for half in ["the first half", "the rest"] {
        assert!(disk.contains(half), "{half:?}: lost from {disk:?}");
    }
    for n in 0..30 {
        assert!(live.keeps(&key, &format!("typed{n}.")), "word {n}");
    }
    live.host.stop();
}

/// Run `action` while a program writes `rel` again and again, for longer than a
/// save waits: the same bytes in place, so that the file always holds that text.
fn while_written<R>(live: &Live, rel: &str, action: impl FnOnce() -> R) -> (R, Duration) {
    let path = live.root.join(rel);
    let text = fs::read(&path).unwrap();
    let mut program = fs::OpenOptions::new().write(true).open(path).unwrap();
    let mut again = move || {
        std::io::Seek::rewind(&mut program).unwrap();
        program.write_all(&text).unwrap();
    };
    let (stop, stopped) = mpsc::channel::<()>();
    again();
    let program = std::thread::spawn(move || {
        let pause = Duration::from_millis(300);
        while stopped.recv_timeout(pause) == Err(mpsc::RecvTimeoutError::Timeout) {
            again();
        }
    });
    let started = Instant::now();
    let done = action();
    let took = started.elapsed();
    drop(stop);
    program.join().unwrap();
    (done, took)
}

/// A deletion outlasts the longest wait: it is told neither Busy nor Uncertain.
#[test]
fn a_deletion_waits_for_a_writing_program_and_is_applied() {
    let live = Live::new(&[("pages/a.md", FIRST)]);
    let (key, _) = live.open("pages/a.md");
    let page = PageId::from("pages/a.md");
    let (deleted, took) = while_written(&live, "pages/a.md", || {
        live.host.delete(None, &page, Some(FIRST.as_bytes()))
    });
    assert_eq!(deleted, PageOperation::Applied, "after {took:?}");
    assert!(took > Duration::from_secs(9), "it waited only {took:?}");
    assert!(!live.root.join(&key).exists());
    live.host.stop();
}

/// So does a rename, whose last save removes the old file.
#[test]
fn a_rename_waits_for_a_writing_program_and_is_applied() {
    let live = Live::new(&[
        ("pages/Old.md", "- old\n"),
        ("pages/r.md", "- see [[Old]]\n"),
    ]);
    live.open("pages/Old.md");
    let (renamed, took) = while_written(&live, "pages/Old.md", || {
        super::rename::rename(
            &live.host,
            &PageId::from("pages/Old.md"),
            &PageId::from("pages/New.md"),
            &[PageId::from("pages/r.md")],
            &super::rename::map("Old", "New"),
        )
    });
    assert!(renamed.is_ok(), "after {took:?}: {renamed:?}");
    assert!(took > Duration::from_secs(9), "it waited only {took:?}");
    assert_eq!(live.disk("pages/New.md"), "- old\n");
    assert_eq!(live.disk("pages/r.md"), "- see [[New]]\n");
    assert!(!live.root.join("pages/Old.md").exists());
    live.host.stop();
}

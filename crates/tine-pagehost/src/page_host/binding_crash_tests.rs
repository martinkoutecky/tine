//! Which typed text survives a process that dies, and what the next start
//! offers and leaves behind. A child process runs the real `PageHost` over a
//! real Store, dies at one step (an abort at a write boundary, or a signal in
//! the middle of a write), and this process starts Tine again on what is left.
//! Every row is printed (`CRASH ...`), so a run is also the table.
use super::*;
use std::path::Path;
use std::process::Command;

const WORKER: &str = concat!(
    "page_host::binding::tests::order::crash_tests::",
    "crash_worker"
);
const PAGE: &str = "pages/Foo.md";
const NEW_PAGE: &str = "pages/Bar.md";
const BASE: &str = "- base\n";
const MINE: &str = "- typed in Tine\n";
const LATER: &str = "- typed in Tine\n- and typed on\n";

/// Too long to be written under [`WRITE_LIMIT`] in one piece.
fn long() -> String {
    format!("- {}\n", "typed ".repeat(20_000))
}
/// The size at which a torn write's process is killed by the kernel.
#[cfg(unix)]
const WRITE_LIMIT: u64 = 16 * 1024;

/// From here on a write past [`WRITE_LIMIT`] kills this process in the
/// middle of that write (SIGXFSZ).
#[cfg(unix)]
fn die_in_a_long_write() {
    let limit = libc::rlimit {
        rlim_cur: WRITE_LIMIT as libc::rlim_t,
        rlim_max: WRITE_LIMIT as libc::rlim_t,
    };
    // SAFETY: a valid rlimit for this process, a test's own child.
    assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_FSIZE, &limit) }, 0);
}

fn type_into(live: &Live, page: &str, body: &str) -> u64 {
    let (key, held) = live.open(page);
    let id = live.submit(&key, body, held.version, None).unwrap();
    live.answer(&key, id).page.map_or(0, |page| page.version)
}

fn phase(name: &str) -> Phase {
    use Phase::*;
    [
        PageTemp,
        PageRename,
        PageSync,
        TrashMove,
        TrashSync,
        CustodyWrite,
        CustodyRetire,
        DraftTemp,
        DraftRename,
        DraftUnlink,
        DraftSync,
    ]
    .into_iter()
    .find(|phase| format!("{phase:?}") == name)
    .unwrap_or_else(|| panic!("no phase {name}"))
}

/// `<action>:<cut>`, the cut being `<Phase>#<n>`, `torn` or a step of the
/// guarded replace (`exchange`, `inspect`).
#[test]
fn crash_worker() {
    let Ok(case) = std::env::var("TINE_CRASH_CASE") else {
        return;
    };
    let (action, cut) = case.split_once(':').unwrap();
    if let Some((name, n)) = cut.split_once('#') {
        crate::page_host::faults::abort_before(phase(name), n.parse().unwrap());
    }
    let live = Live::new(&[(PAGE, BASE), (OLD, "- old\n"), (REF, "- see [[Old]]\n")]);
    if ["exchange", "inspect"].contains(&cut) {
        let step = if cut == "exchange" {
            "exchange"
        } else {
            "inspect"
        };
        tine_files::atomic_file::on_step(&live.root.join(PAGE), step, || std::process::abort());
    }
    match action {
        "type" => {
            type_into(&live, PAGE, MINE);
        }
        "create" => {
            type_into(&live, NEW_PAGE, MINE);
        }
        #[cfg(unix)]
        "type-long" => {
            die_in_a_long_write();
            type_into(&live, PAGE, &long());
        }
        // The first save's temporary file takes longer than a user notices;
        // they type on meanwhile.
        "type-on" => {
            live.host.driver.shared.with_state_for_tests(|state| {
                let delays = &mut state.progress.host.fs.delays;
                delays.insert(Phase::PageTemp, Duration::from_millis(1500));
            });
            let version = type_into(&live, PAGE, MINE);
            live.submit(PAGE, LATER, version, None).unwrap();
        }
        // The page's own save keeps failing, so the host drafts it.
        "draft" => {
            live.faults(Phase::PageTemp, 10_000);
            type_into(&live, PAGE, MINE);
        }
        // ... and once it recovers, the draft is removed.
        "draft-retire" => {
            live.faults(Phase::PageTemp, 2);
            type_into(&live, PAGE, MINE);
        }
        // The first save fails and is drafted; the user types on, and the
        // retry publishes the later text before the draft is written again.
        "draft-older" => {
            live.faults(Phase::PageTemp, 1);
            let version = type_into(&live, PAGE, MINE);
            until("the first text is drafted", || {
                live.host.driver.shared.with_state_for_tests(|state| {
                    let host = &state.progress.host;
                    host.worker.is_none() && !host.drafts.is_empty()
                })
            });
            let id = live.submit(PAGE, LATER, version, None).unwrap();
            live.answer(PAGE, id);
        }
        #[cfg(unix)]
        "draft-long" => {
            live.faults(Phase::PageTemp, 10_000);
            die_in_a_long_write();
            type_into(&live, PAGE, &long());
        }
        "rename" => drop(rename(&live.host, &live.store)),
        _ => panic!("unknown action {action}"),
    }
    // Nothing runs, is owed or is drafted: the step is not on this action's
    // path (a panic exits 101).
    let idle = || {
        live.host.driver.shared.with_state_for_tests(|state| {
            let host = &state.progress.host;
            let owed = host.pages.values().any(|page| !page.clean());
            !owed && host.job.is_none() && host.worker.is_none() && host.drafts.is_empty()
        })
    };
    let mut quiet = 0;
    let deadline = Instant::now() + Duration::from_secs(20);
    while quiet < 10 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        quiet = if idle() { quiet + 1 } else { 0 };
    }
    std::process::exit(3);
}

/// Every file under `dir`, `/`-separated, with what it holds.
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, found: &mut Vec<(String, Vec<u8>)>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, found);
            } else {
                let name = path.strip_prefix(root).unwrap().to_str().unwrap();
                found.push((name.replace('\\', "/"), fs::read(&path).unwrap()));
            }
        }
    }
    let mut found = vec![];
    walk(dir, dir, &mut found);
    found.sort();
    found
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap()
}

/// What the listing calls a file's text.
fn label(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) if text.len() < 60 => format!("{text:?}"),
        _ => format!("{} bytes", bytes.len()),
    }
}

/// Tine started again on what a dead process left.
struct Reopened {
    live: Live,
    /// (path, recovered, conflict) of every page the start reports unsaved.
    offered: Vec<(String, bool, bool)>,
}

impl Reopened {
    fn files(&self) -> Vec<(String, Vec<u8>)> {
        files(self.live._dir.path())
    }

    /// The user finds `text`: in a file Tine lists, or on a page Tine holds.
    fn finds(&self, text: &str) -> bool {
        let listed = self.files().into_iter().any(|(path, bytes)| {
            path.starts_with("graph/pages/")
                && !name_of(&path).starts_with('.')
                && bytes == text.as_bytes()
        });
        listed
            || self.live.host.driver.shared.with_state_for_tests(|state| {
                (state.progress.host.pages.values())
                    .any(|page| page.buf.as_deref() == Some(text.as_bytes()))
            })
    }

    /// The temporary files no one removed from the graph. A recovery copy's
    /// own temporary file, in the app's folder, has no name yet: it stays as
    /// it is, since nothing tells an old one from today's.
    fn left_behind(&self) -> Vec<String> {
        (self.files().into_iter().map(|(path, _)| path))
            .filter(|path| path.starts_with("graph/") && name_of(path).ends_with(".tmp"))
            .collect()
    }

    fn end(self) {
        self.live.host.stop();
    }
}

/// Run `case` in a child until it dies; `None` when it never reaches the cut.
fn crash(case: &str) -> Option<Reopened> {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("worker.log");
    let mut child = Command::new(tine_store::test_binary::own_test_binary())
        .args(["--exact", WORKER, "--nocapture"])
        .env("TINE_CRASH_CASE", case)
        .env("TINE_HOST_FS_ROOT", scratch.path())
        .stdout(fs::File::create(&log).unwrap())
        .stderr(fs::File::options().append(true).open(&log).unwrap())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("{case}: the worker timed out");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let said = fs::read_to_string(&log).unwrap();
    assert!(
        !status.success() && status.code() != Some(101),
        "{case}: {status}: {said}"
    );
    if status.code() == Some(3) {
        eprintln!("CRASH {case}: not on the path");
        return None;
    }
    let left = (fs::read_dir(scratch.path()).unwrap())
        .map(|entry| entry.unwrap().path())
        .find(|path| path.join("graph").is_dir())
        .expect("the worker's graph");
    let dir = tempfile::tempdir().unwrap();
    for part in ["graph", "app"] {
        fs::rename(left.join(part), dir.path().join(part)).unwrap();
    }
    let show = |what: &str| {
        for (path, bytes) in files(dir.path()) {
            eprintln!("CRASH {case}: {what}: {path} = {}", label(&bytes));
        }
    };
    show("dead");
    let live = Live::resume(
        dir,
        false,
        tine_store::WatchMode::Notify,
        DraftOwnership::Owned,
    );
    let offered = (live.host.draft_status().unsaved.into_iter())
        .map(|page| (page.path, page.recovered, page.conflict))
        .collect();
    eprintln!("CRASH {case}: offered: {offered:?}");
    settle();
    let reopened = Reopened { live, offered };
    for (path, bytes) in reopened.files() {
        eprintln!("CRASH {case}: later: {path} = {}", label(&bytes));
    }
    Some(reopened)
}

fn killed(case: &str) -> Reopened {
    crash(case).unwrap_or_else(|| panic!("{case}: the step was not reached"))
}

/// The steps after which develop already keeps the text: the guarded
/// replace's two (the temporary file under its displaced name), the
/// published page, and a draft once it has its own name.
#[test]
fn text_published_displaced_or_drafted_at_the_kill_is_found_again() {
    for case in [
        "type:PageSync#0",
        "create:PageSync#0",
        "draft:DraftSync#1",
        "draft-retire:DraftUnlink#0",
    ] {
        let reopened = killed(case);
        assert!(reopened.finds(MINE), "{case}");
        assert_eq!(reopened.left_behind(), [""; 0], "{case}");
        // The page holds the recovery copy's text: there is nothing to say.
        let unsaved = case.starts_with("draft:");
        assert_eq!(!reopened.offered.is_empty(), unsaved, "{case}");
        reopened.end();
    }
    #[cfg(target_os = "linux")]
    for case in ["type:exchange", "type:inspect"] {
        let reopened = killed(case);
        assert!(reopened.finds(MINE), "{case}");
        assert_eq!(reopened.left_behind(), [""; 0], "{case}");
        reopened.end();
    }
}

/// The save's temporary file is whole and flushed; the page is not replaced.
#[test]
fn text_in_a_saves_unpublished_file_is_offered_again() {
    let reopened = killed("type:PageRename#0");
    assert!(reopened.finds(MINE), "{:?}", reopened.files());
    assert_eq!(reopened.left_behind(), [""; 0]);
    reopened.end();
}

#[test]
fn a_new_pages_text_in_its_unpublished_file_is_offered_again() {
    let reopened = killed("create:PageRename#0");
    assert!(reopened.finds(MINE), "{:?}", reopened.files());
    assert_eq!(reopened.left_behind(), [""; 0]);
    reopened.end();
}

/// Killed in the middle of writing the temporary file: what was written is
/// the only copy of it, and it is not left where nobody looks.
#[cfg(unix)]
#[test]
fn a_half_written_save_is_not_left_hidden() {
    let reopened = killed("type-long:torn");
    assert_eq!(reopened.live.disk(PAGE), BASE);
    assert_eq!(reopened.left_behind(), [""; 0]);
    reopened.end();
}

/// The first save is slow and the user types on: the later text has a
/// recovery copy before its own save starts.
#[test]
fn text_typed_during_a_slow_first_save_is_offered_again() {
    let reopened = killed("type-on:PageTemp#1");
    assert!(reopened.finds(LATER), "{:?}", reopened.files());
    reopened.end();
}

/// The host took the text and died before it wrote anything.
#[test]
#[ignore = "no copy exists yet; a draft before every save would cost each edit a second file"]
fn text_taken_but_not_yet_written_is_offered_again() {
    let reopened = killed("type:PageTemp#0");
    assert!(reopened.finds(MINE), "{:?}", reopened.files());
    reopened.end();
}

/// The later text has its own recovery copy before it is published, and dies
/// with the copy of the earlier one still there. The next start offers the
/// later text and saves it, and asks nothing about the earlier one.
#[test]
fn a_recovery_copy_older_than_the_page_is_not_offered() {
    let reopened = killed("draft-older:DraftUnlink#0");
    assert_eq!(reopened.live.disk(PAGE), LATER);
    let offered = reopened.offered.clone();
    let expected = [(PAGE.to_string(), true, false)];
    let held = reopened.live.host.draft_status().unsaved;
    eprintln!("CRASH draft-older: unsaved after the start settled: {held:?}");
    reopened.end();
    assert!(
        offered == expected && held.is_empty(),
        "{offered:?} {held:?}"
    );
}

/// The recovery copy's own temporary file is whole, without its name yet.
#[test]
#[ignore = "an old copy without its name looks the same: it would cost today's good one"]
fn text_in_an_unnamed_recovery_copy_is_offered_again() {
    let reopened = killed("draft:DraftRename#0");
    assert!(reopened.finds(MINE), "{:?}", reopened.files());
    assert_eq!(reopened.left_behind(), [""; 0]);
    reopened.end();
}

#[cfg(unix)]
#[test]
fn a_half_written_recovery_copy_leaves_nothing_in_the_graph() {
    let reopened = killed("draft-long:torn");
    assert_eq!(reopened.live.disk(PAGE), BASE);
    assert_eq!(reopened.left_behind(), [""; 0]);
    reopened.end();
}

/// A rename killed before each write it makes is not done or done, and
/// leaves no temporary file.
#[test]
fn a_rename_killed_at_each_write_leaves_nothing_behind() {
    let phases = [
        "DraftTemp",
        "DraftRename",
        "DraftSync",
        "PageTemp",
        "PageRename",
        "PageSync",
        "CustodyWrite",
        "TrashMove",
        "TrashSync",
        "CustodyRetire",
        "DraftUnlink",
    ];
    // The children mostly wait: four at a time.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = Mutex::new((0, vec![]));
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(name) = phases.get(at) else {
                    return;
                };
                // The start's own draft directory sync is `DraftSync#0`.
                for n in 0..4 {
                    let case = format!("rename:{name}#{n}");
                    let Some(reopened) = crash(&case) else {
                        break;
                    };
                    let wrong = rename_faults(&case, &reopened);
                    reopened.end();
                    let mut results = results.lock().unwrap();
                    results.0 += 1;
                    results.1.extend(wrong);
                }
            });
        }
    });
    let (reached, mut wrong) = results.into_inner().unwrap();
    wrong.sort();
    assert!(reached >= 10, "only {reached} steps reached");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What is wrong after a rename killed at `case`: neither done nor undone,
/// or a temporary file left.
fn rename_faults(case: &str, reopened: &Reopened) -> Vec<String> {
    let mut wrong = vec![];
    let disk = |page: &str| fs::read_to_string(reopened.live.root.join(page)).ok();
    let state = (disk(OLD), disk(NEW), disk(REF));
    let (old, before) = (Some("- old\n".to_string()), "- see [[Old]]\n".to_string());
    let untouched = (old.clone(), None, Some(before));
    let renamed = (None, old, Some("- see [[New]]\n".to_string()));
    if state != untouched && state != renamed {
        wrong.push(format!("{case}: {state:?}"));
    }
    let left = reopened.left_behind();
    if !left.is_empty() {
        wrong.push(format!("{case}: left {left:?}"));
    }
    wrong
}

/// A replace fails after its temporary file took the displaced name, and
/// the file cannot take its own name back. The retry saves the page; the
/// next start offers no second version of the same text.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_replace_that_cannot_undo_leaves_no_second_version() {
    let live = Live::new(&[(PAGE, BASE)]);
    let folder = live.root.join("pages");
    let taken = folder.clone();
    tine_files::atomic_file::on_step(&live.root.join(PAGE), "exchange", move || {
        let displaced = (fs::read_dir(&taken).unwrap())
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .find(|name| name.ends_with(".displaced.tmp"))
            .expect("the displaced name");
        let own = displaced.replace(".displaced.tmp", ".tmp");
        fs::create_dir(taken.join(own)).unwrap();
        Err(std::io::Error::other("injected exchange failure"))
    });
    type_into(&live, PAGE, MINE);
    live.until_disk(PAGE, MINE);
    settle();
    live.host.stop();
    let names = |when: &str| {
        let mut names: Vec<_> = (fs::read_dir(&folder).unwrap())
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.path().is_file())
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect();
        names.sort();
        eprintln!("CRASH unmove: {when}: {names:?}");
        names
    };
    names("saved");
    let Live { _dir, .. } = live;
    let again = Live::resume(
        _dir,
        false,
        tine_store::WatchMode::Notify,
        DraftOwnership::Owned,
    );
    assert_eq!(names("reopened"), ["Foo.md"]);
    again.host.stop();
}

/// A rename rewrites a linking page while a window edits it on the version
/// before: a conflict. Whichever text the user keeps, its links follow the
/// rename.
/// `old_again`: a page with the old name exists again by then, so a link to
/// it stays as the user kept it.
fn a_linking_page_resolved_after_a_rename(keep_mine: bool, old_again: bool) {
    let live = graph();
    live.faults(Phase::PageTemp, 10_000);
    std::thread::scope(|scope| {
        let renamed = scope.spawn(|| rename(&live.host, &live.store));
        until("the rewrite is applied", || {
            live.host.driver.shared.with_state_for_tests(|state| {
                (state.progress.host.pages.get(REF))
                    .is_some_and(|page| page.buf.as_deref() == Some(b"- see [[New]]\n"))
            })
        });
        let (key, page) = live.open(REF);
        let typed = "- see [[Old]] typed\n";
        let id = live.submit(&key, typed, page.version - 1, None).unwrap();
        live.answer(&key, id);
        clear_faults(&live);
        live.until_disk(NEW, "- old\n");
        let mail = {
            let id = live.id();
            let generation = live.host.session();
            (live.host)
                .open(generation, id, &PageId::from(REF), "r")
                .unwrap();
            live.answer(&key, id).page.unwrap()
        };
        assert!(mail.conflict, "the stale edit is a conflict");
        let version = mail.version;
        let disk = mail.disk.expect("the observed file");
        if old_again {
            // Its own save waits for the rename, which waits for the answer.
            type_into(&live, OLD, "- another page\n");
        }
        if keep_mine {
            let id = live.submit(&key, typed, version, Some(&disk)).unwrap();
            live.answer(&key, id);
        } else {
            let (session, id) = (live.host.session(), live.id());
            live.host.discard(session, id, &key).unwrap();
            live.answer(&key, id);
        }
        let _ = renamed.join().unwrap();
    });
    until("the rename ends", || census(&live.host) == (0, 0));
    settle();
    eprintln!("CRASH link, keep_mine {keep_mine}: {:?}", live.disk(REF));
    assert_eq!(live.root.join(OLD).exists(), old_again);
    let name = if old_again { "Old" } else { "New" };
    let typed = if keep_mine { " typed" } else { "" };
    assert_eq!(live.disk(REF), format!("- see [[{name}]]{typed}\n"));
    live.host.stop();
}

#[test]
fn a_conflict_on_a_linking_page_kept_mine_still_follows_the_rename() {
    a_linking_page_resolved_after_a_rename(true, false);
}

#[test]
fn a_conflict_on_a_linking_page_taken_from_disk_still_follows_the_rename() {
    a_linking_page_resolved_after_a_rename(false, false);
}

#[test]
fn a_link_to_a_page_that_exists_again_is_not_renamed() {
    a_linking_page_resolved_after_a_rename(true, true);
    a_linking_page_resolved_after_a_rename(false, true);
}

/// A slow save of one page holds up another's: the text that waited has a
/// recovery copy before its own save starts, and a page typed in later, when
/// saves are quick again, does not.
#[test]
fn only_text_that_waited_behind_a_slow_save_is_recorded_first() {
    let live = Live::new(&[(PAGE, BASE), (OLD, BASE), (REF, BASE)]);
    let slow = |delay: Option<u64>| {
        live.host.driver.shared.with_state_for_tests(|state| {
            let delays = &mut state.progress.host.fs.delays;
            delays.clear();
            delays.extend(delay.map(|ms| (Phase::PageTemp, Duration::from_millis(ms))));
        });
    };
    let records = || {
        live.host
            .driver
            .shared
            .with_state_for_tests(|state| state.progress.host.wseq)
    };
    type_into(&live, OLD, MINE);
    live.until_disk(OLD, MINE);
    assert_eq!(records(), 0, "an ordinary save writes no record");
    slow(Some(1500));
    type_into(&live, PAGE, MINE);
    type_into(&live, OLD, LATER);
    live.until_disk(PAGE, MINE);
    slow(None);
    live.until_disk(OLD, LATER);
    settle();
    assert_eq!(records(), 1, "one record, for the text that waited");
    type_into(&live, REF, MINE);
    live.until_disk(REF, MINE);
    settle();
    assert_eq!(records(), 1, "no lasting slow mode");
    live.host.stop();
}

/// A start that does not own the recovery copies leaves a save's unpublished
/// file alone: it could be a running Tine's.
#[test]
fn a_start_that_owns_nothing_leaves_an_unpublished_file() {
    let name = "pages/.Foo.md.4294964242.0.tmp";
    let dir = attack::left(&[(PAGE, BASE.as_bytes()), (name, MINE.as_bytes())]);
    let unowned = DraftOwnership::Unowned;
    let live = Live::resume(dir, false, tine_store::WatchMode::Notify, unowned);
    settle();
    assert_eq!(live.disk(name), MINE);
    live.host.stop();
}

/// `kept` is what stays of a page in conflict with its rename, typed or (for
/// a text with merge markers) taken from the disk: what its file holds once
/// the rename has ended. `also`: another page made before the answer,
/// and whether it is saved by then.
fn kept_after_a_rename(new: &str, kept: &str, also: Option<(&str, bool)>) -> String {
    let live = graph();
    let use_disk = kept.starts_with("<<<<<<<");
    let target = format!("pages/{}.md", new.replace('/', "%2F"));
    let pause = |page: Option<&str>| {
        let paused = page.map(PageKey::from).into_iter().collect();
        (live.host.driver.shared)
            .notify(move |state| state.progress.host.paused_for_tests = paused);
    };
    live.faults(Phase::PageTemp, 10_000);
    std::thread::scope(|scope| {
        let renamed = scope.spawn(|| {
            let (host, store) = (&live.host, &live.store);
            replanned(host, store, OLD, &target, &[REF], ("Old", new))
        });
        let rewritten = format!("- see [[{new}]]\n");
        until("the rewrite is applied", || {
            live.host.driver.shared.with_state_for_tests(|state| {
                (state.progress.host.pages.get(REF))
                    .is_some_and(|page| page.buf.as_deref() == Some(rewritten.as_bytes()))
            })
        });
        let (key, page) = live.open(REF);
        let id = (live.submit(&key, "- see [[Old]] typed\n", page.version - 1, None)).unwrap();
        live.answer(&key, id);
        clear_faults(&live);
        live.until_disk(&target, "- old\n");
        let mail = {
            let (generation, id) = (live.host.session(), live.id());
            let page = PageId::from(REF);
            live.host.open(generation, id, &page, "r").unwrap();
            live.answer(&key, id).page.unwrap()
        };
        assert!(mail.conflict, "the stale edit is a conflict");
        if let Some((page, saved)) = also {
            type_into(&live, page, "- another page\n");
            if saved {
                live.until_disk(page, "- another page\n");
                settle();
            } else {
                pause(Some(page));
            }
        }
        let id = if use_disk {
            live.rewrite_externally(REF, kept);
            settle();
            let (session, id) = (live.host.session(), live.id());
            live.host.discard(session, id, &key).map(|()| id)
        } else {
            live.submit(&key, kept, mail.version, mail.disk.as_ref())
        };
        live.answer(&key, id.unwrap());
        let _ = renamed.join().unwrap();
    });
    until("the rename ends", || census(&live.host) == (0, 0));
    settle();
    let disk = live.disk(REF);
    pause(None);
    live.host.stop();
    disk
}

/// A text with an unresolved merge in it is the user's to settle: the late
/// rewrite leaves it as the rename itself would.
#[test]
fn a_kept_text_with_merge_markers_is_not_rewritten() {
    let kept = "<<<<<<< ours\n- see [[Old]]\n=======\n- also [[Old]]\n>>>>>>> theirs\n";
    assert_eq!(kept_after_a_rename("New", kept, None), kept);
}

/// Old becomes Old/B: a link the kept text already has to the new name, or
/// below it, is the rename's own result and is not renamed again.
#[test]
fn a_link_the_rename_already_changed_is_not_changed_again() {
    let kept = "- [[Old/B]] [[Old/B/X]] [[Old]] [[Old/Y]]\n";
    let want = "- [[Old/B]] [[Old/B/X]] [[Old/B]] [[Old/B/Y]]\n";
    assert_eq!(kept_after_a_rename("Old/B", kept, None), want);
}

/// A page made below the old name since the rename is another page: links to
/// it, and below it, stay; the others follow.
#[test]
fn a_link_to_a_new_page_below_the_old_name_is_not_renamed() {
    let kept = "- [[Old/Child]] [[Old/Child/X]] [[Old]] [[Old/Y]]\n";
    let want = "- [[Old/Child]] [[Old/Child/X]] [[New]] [[New/Y]]\n";
    for saved in [true, false] {
        let also = Some(("pages/Old%2FChild.md", saved));
        assert_eq!(kept_after_a_rename("New", kept, also), want, "{saved}");
    }
}

/// Recovery copies stop working once the first one is written: a page that
/// can be saved is saved all the same, and Tine goes on taking input.
/// `older`: the page has a record of an older text (its save failed once);
/// otherwise its text waited behind a slow save.
fn a_page_saves_while_records_fail(phase: Phase, older: bool) {
    let live = Live::new(&[(PAGE, BASE), (OLD, BASE), (REF, BASE)]);
    let delay = |ms: Option<u64>| {
        live.host.driver.shared.with_state_for_tests(|state| {
            let delays = &mut state.progress.host.fs.delays;
            delays.clear();
            delays.extend(ms.map(|ms| (Phase::PageTemp, Duration::from_millis(ms))));
        });
    };
    if older {
        live.faults(Phase::PageTemp, 1);
        let version = type_into(&live, PAGE, MINE);
        until("the first text is drafted", || {
            live.host.driver.shared.with_state_for_tests(|state| {
                let host = &state.progress.host;
                host.worker.is_none() && !host.drafts.is_empty()
            })
        });
        live.faults(phase, 10_000);
        live.submit(PAGE, LATER, version, None).unwrap();
    } else {
        delay(Some(1500));
        type_into(&live, OLD, MINE);
        live.faults(phase, 10_000);
        type_into(&live, PAGE, LATER);
        live.until_disk(OLD, MINE);
        delay(None);
    }
    live.until_disk(PAGE, LATER);
    // The next text of the same page, and another page.
    let (key, page) = live.open(PAGE);
    live.submit(&key, MINE, page.version, None).unwrap();
    live.until_disk(PAGE, MINE);
    type_into(&live, REF, MINE);
    live.until_disk(REF, MINE);
    // Once records work again, none is left of a page that is saved.
    clear_faults(&live);
    until("the records are removed", || {
        live.host.driver.shared.with_state_for_tests(|state| {
            let host = &state.progress.host;
            host.worker.is_none() && host.drafts.is_empty()
        })
    });
    live.host.stop();
}

#[test]
fn a_page_saves_while_the_recovery_folder_cannot_be_synced() {
    a_page_saves_while_records_fail(Phase::DraftSync, false);
    a_page_saves_while_records_fail(Phase::DraftSync, true);
}

#[test]
fn a_page_saves_while_an_older_recovery_copy_cannot_be_removed() {
    a_page_saves_while_records_fail(Phase::DraftUnlink, false);
    a_page_saves_while_records_fail(Phase::DraftUnlink, true);
}

#[path = "binding_attack_tests.rs"]
mod attack;

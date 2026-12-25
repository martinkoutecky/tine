//! What a start must not do with text a killed Tine left: bring back a page
//! that is gone, lose a text, or offer one the page already holds.
use super::*;
use crate::page_host::drafts::{self, Record};
use crate::page_host::Base;

/// What a process killed at `case` left, not started again.
pub(super) fn dead(case: &str) -> tempfile::TempDir {
    let scratch = tempfile::tempdir().unwrap();
    let status = Command::new(tine_store::test_binary::own_test_binary())
        .args(["--exact", WORKER])
        .env("TINE_CRASH_CASE", case)
        .env("TINE_HOST_FS_ROOT", scratch.path())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(!status.success() && ![Some(3), Some(101)].contains(&status.code()));
    let left = (fs::read_dir(scratch.path()).unwrap())
        .map(|entry| entry.unwrap().path())
        .find(|path| path.join("graph").is_dir())
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    for part in ["graph", "app"] {
        fs::rename(left.join(part), dir.path().join(part)).unwrap();
    }
    dir
}

/// A graph no Tine runs on, with these files. A leftover's pid is one no
/// system gives out, so its writer never seems to run.
pub(super) fn left(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for area in ["pages", "journals", "logseq"] {
        fs::create_dir_all(dir.path().join("graph").join(area)).unwrap();
    }
    for (path, bytes) in files {
        fs::write(dir.path().join("graph").join(path), bytes).unwrap();
    }
    dir
}

/// [`start`], and no page can be saved.
pub(super) fn start_failing(dir: tempfile::TempDir) -> Live {
    crate::page_host::production::ATTACH_FAULTS.with(|faults| {
        let fault = std::io::ErrorKind::Other;
        let queue = std::iter::repeat_n(fault, 10_000).collect();
        faults.borrow_mut().insert(Phase::PageTemp, queue);
    });
    start(dir)
}

pub(super) fn start(dir: tempfile::TempDir) -> Live {
    let live = Live::resume(
        dir,
        false,
        tine_store::WatchMode::Notify,
        DraftOwnership::Owned,
    );
    settle();
    live
}

fn graph_files(what: &str, live: &Live) -> Vec<String> {
    let found = files(&live._dir.path().join("graph"));
    for (path, bytes) in &found {
        eprintln!("ATTACK {what}: {path} = {}", label(bytes));
    }
    found.into_iter().map(|(path, _)| path).collect()
}

/// 1. Killed while saving Foo; then another program or a sync service
/// deletes Foo before Tine starts again.
#[test]
fn a_page_deleted_after_the_crash_stays_deleted() {
    let dir = dead("type:PageRename#0");
    fs::remove_file(dir.path().join("graph").join(PAGE)).unwrap();
    let live = start(dir);
    let found = graph_files("deleted", &live);
    live.host.stop();
    assert!(!found.contains(&PAGE.to_string()), "{found:?}");
}

/// 1b. The same with a rename made elsewhere: one page, not two.
#[test]
fn a_page_renamed_elsewhere_after_the_crash_is_not_doubled() {
    let dir = dead("type:PageRename#0");
    let pages = dir.path().join("graph/pages");
    fs::rename(pages.join("Foo.md"), pages.join("Better name.md")).unwrap();
    let live = start(dir);
    let found = graph_files("renamed", &live);
    live.host.stop();
    assert!(!found.contains(&PAGE.to_string()), "{found:?}");
}

/// 2. Killed while creating Bar.md; sync delivers Bar.org meanwhile.
#[test]
fn a_leftover_never_makes_a_second_file_for_one_page() {
    let dir = dead("create:PageRename#0");
    fs::write(dir.path().join("graph/pages/Bar.org"), "* from sync\n").unwrap();
    let live = start(dir);
    let found = graph_files("twin", &live);
    live.host.stop();
    assert!(!found.contains(&NEW_PAGE.to_string()), "{found:?}");
}

/// 3. A long page name: the leftover's name is cut and names another page.
#[test]
fn a_long_names_leftover_makes_no_other_page() {
    let name = format!("{}.md", "\u{9875}".repeat(40));
    let path = format!("pages/{name}");
    let dir = left(&[(&path, BASE.as_bytes())]);
    let target = dir.path().join("graph").join(&path);
    let temp =
        tine_files::atomic_file::temp_path(&target, 0, tine_files::atomic_file::TempTag::Replace);
    fs::write(&temp, MINE).unwrap();
    let live = start(dir);
    let found = graph_files("long name", &live);
    live.host.stop();
    let shown = (found.iter()).filter(|p| p.starts_with("pages/") && !name_of(p).starts_with('.'));
    let others: Vec<_> = shown.filter(|p| **p != path).collect();
    assert!(
        others.iter().all(|p| p.contains("conflicted copy")),
        "{others:?}"
    );
}

/// 4. An unnamed record an earlier version left weeks ago has the same
/// write number as today's good record: numbers start again at 1.
#[test]
fn an_old_unnamed_record_does_not_cost_the_new_one() {
    let dir = dead("draft:DraftSync#1");
    let drafts_dir = dir.path().join("app/drafts-v2/test-graph");
    let old = drafts::encode(&[Record {
        over: drafts::Over::Unmarked,
        page: OLD.into(),
        wseq: 1,
        version: 2,
        base: Base::Known(Some(b"- weeks ago\n".as_slice().into())),
        bytes: Some(b"- weeks ago, typed\n".as_slice().into()),
    }]);
    let name = format!(".{}.4294964242.0.tmp", drafts::page_name(OLD));
    fs::write(drafts_dir.join(name), old).unwrap();
    let live = start(dir);
    for (path, bytes) in files(live._dir.path()) {
        eprintln!("ATTACK write number: {path} = {}", label(&bytes));
    }
    let reopened = Reopened {
        live,
        offered: vec![],
    };
    let found = reopened.finds(MINE);
    reopened.end();
    assert!(found, "today's text is not offered");
}

/// 4b. The old unnamed record alone: its page has been edited since.
#[test]
fn an_old_unnamed_record_raises_no_conflict() {
    let dir = left(&[(OLD, b"- old\n")]);
    let drafts_dir = dir.path().join("app/drafts-v2/test-graph");
    fs::create_dir_all(&drafts_dir).unwrap();
    let old = drafts::encode(&[Record {
        over: drafts::Over::Unmarked,
        page: OLD.into(),
        wseq: 1,
        version: 2,
        base: Base::Known(Some(b"- weeks ago\n".as_slice().into())),
        bytes: Some(b"- weeks ago, typed\n".as_slice().into()),
    }]);
    let name = format!(".{}.4294964242.0.tmp", drafts::page_name(OLD));
    fs::write(drafts_dir.join(name), old).unwrap();
    let live = start(dir);
    let unsaved = live.host.draft_status().unsaved;
    eprintln!("ATTACK old record: {unsaved:?}");
    live.host.stop();
    assert!(unsaved.is_empty(), "{unsaved:?}");
}

/// 5. A page has a record and records can no longer be written (the app's
/// own disk is full); the graph's disk is fine.
#[test]
fn a_page_with_a_record_still_saves_when_records_cannot_be_written() {
    let live = Live::new(&[(PAGE, BASE)]);
    live.faults(Phase::PageTemp, 1);
    let version = type_into(&live, PAGE, MINE);
    until("the first text is drafted", || {
        live.host.driver.shared.with_state_for_tests(|state| {
            let host = &state.progress.host;
            host.worker.is_none() && !host.drafts.is_empty()
        })
    });
    live.faults(Phase::DraftTemp, 10_000);
    live.submit(PAGE, LATER, version, None).unwrap();
    std::thread::sleep(Duration::from_secs(8));
    let disk = live.disk(PAGE);
    eprintln!("ATTACK no records: the page after 8 s = {disk:?}");
    assert_eq!(disk, LATER);
}

/// 6. Another Tine that this one's lock does not cover (a second account)
/// starts while this one is between writing its file and publishing it.
fn a_second_tine_starts_during_a_save(page: &str) {
    let live = Live::new(&[(PAGE, BASE)]);
    live.host.driver.shared.with_state_for_tests(|state| {
        let delays = &mut state.progress.host.fs.delays;
        delays.insert(Phase::PageRename, Duration::from_millis(2500));
    });
    let (key, held) = live.open(page);
    live.submit(&key, MINE, held.version, None).unwrap();
    until("the save's file is written", || {
        (files(&live.root).iter()).any(|(path, _)| path.ends_with(".tmp"))
    });
    let other = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(&live.root, other.path().join("graph")).unwrap();
    let second = start(other);
    live.host
        .driver
        .shared
        .with_state_for_tests(|state| state.progress.host.fs.delays.clear());
    live.until_disk(page, MINE);
    settle();
    let found = graph_files("two owners", &live);
    second.host.stop();
    live.host.stop();
    let copies: Vec<_> = (found.iter())
        .filter(|p| p.contains("conflicted copy"))
        .collect();
    assert!(copies.is_empty(), "{copies:?}");
}

#[cfg(unix)]
#[test]
fn a_running_tines_save_of_a_page_is_left_alone() {
    a_second_tine_starts_during_a_save(PAGE);
}

#[cfg(unix)]
#[test]
fn a_running_tines_save_of_a_new_page_is_left_alone() {
    a_second_tine_starts_during_a_save(NEW_PAGE);
}

/// 7. Killed between creating and filling the file of a new page.
#[test]
fn an_empty_leftover_makes_no_page() {
    let live = start(left(&[("pages/.Bar.md.4294964242.0.tmp", b"")]));
    let found = graph_files("empty", &live);
    live.host.stop();
    assert!(!found.contains(&NEW_PAGE.to_string()), "{found:?}");
}

/// 8. The same names are written for files that are no pages.
#[test]
fn a_settings_files_leftover_gets_no_conflict_copy() {
    let live = start(left(&[
        ("logseq/config.edn", b"{:meta/version 1}\n"),
        (
            "logseq/.config.edn.4294964242.0.tmp",
            b"{:meta/version 1 :a 1}\n",
        ),
        ("logseq/.custom.css.4294964242.1.tmp", b"a {}\n"),
    ]));
    let found = graph_files("settings", &live);
    live.host.stop();
    assert!(
        !found.iter().any(|p| p.contains("conflicted copy")),
        "{found:?}"
    );
    assert!(
        !found.contains(&"logseq/custom.css".to_string()),
        "{found:?}"
    );
}

/// 9. Two crashes on one page, the shorter text first. Neither is taken for
/// the page: the whole text is offered as a copy (and so is the shorter one,
/// since nothing tells which was typed last).
#[test]
fn two_leftovers_of_a_new_page_do_not_split_it() {
    let live = start(left(&[
        ("pages/.Bar.md.4294960100.0.tmp", b"- typed in"),
        ("pages/.Bar.md.4294960200.0.tmp", MINE.as_bytes()),
    ]));
    let found = graph_files("two leftovers", &live);
    let whole = (files(&live.root).into_iter())
        .any(|(path, text)| path.contains("conflicted copy") && text == MINE.as_bytes());
    live.host.stop();
    assert!(whole, "{found:?}");
    assert!(!found.contains(&NEW_PAGE.to_string()), "{found:?}");
}

/// 10. A stop for a restore while a page has a record and newer text.
#[test]
fn a_restore_still_stops_over_a_page_with_a_record() {
    let live = Live::new(&[(PAGE, BASE)]);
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
    assert!(live.host.stop_begin(id, StopMode::Restore));
    std::thread::sleep(Duration::from_secs(5));
    let disk = live.disk(PAGE);
    eprintln!("ATTACK restore: the page 5 s after the stop began = {disk:?}");
    assert_eq!(disk, LATER);
}

/// 11. A rename killed after its new page was published, before the old one
/// went: the starts after it finish it.
#[test]
fn a_half_done_rename_is_finished_by_the_next_starts() {
    let live = start(dead("rename:TrashMove#0"));
    let Live { _dir, host, .. } = live;
    host.stop();
    let live = start(_dir);
    let found = graph_files("half rename", &live);
    live.host.stop();
    assert!(!found.contains(&OLD.to_string()), "{found:?}");
}

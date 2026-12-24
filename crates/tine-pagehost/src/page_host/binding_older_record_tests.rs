//! A recovery record that could not be replaced or removed, and a page saved
//! after it: the record's text may be offered beside the page, and never
//! replaces it by itself. A record of a text that was never saved still comes
//! back without a question.
use super::*;
use std::time::SystemTime;

/// One page's records and how the next start finds it.
fn records(live: &Live) -> Vec<std::path::PathBuf> {
    let folder = live._dir.path().join("app/drafts-v2/test-graph");
    (fs::read_dir(folder).unwrap())
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|end| end == "draft"))
        .collect()
}

fn date(path: &Path, to: SystemTime) {
    let file = fs::File::options().append(true).open(path).unwrap();
    file.set_modified(to).unwrap();
}

fn hours(n: u64) -> Duration {
    Duration::from_secs(3600 * n)
}

/// Every write to the recovery folder that `fault` names fails from here on.
fn break_records(live: &Live, fault: &str) {
    match fault {
        "unlink" => live.faults(Phase::DraftUnlink, 10_000),
        "sync" => live.faults(Phase::DraftSync, 10_000),
        "unlink-sync" => {
            live.faults(Phase::DraftUnlink, 10_000);
            live.faults(Phase::DraftSync, 10_000);
        }
        "all" => {
            live.faults(Phase::DraftTemp, 10_000);
            live.faults(Phase::DraftUnlink, 10_000);
            live.faults(Phase::DraftSync, 10_000);
        }
        // A program holds the record open and lets no one write beside it.
        "locked" => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let folder = live._dir.path().join("app/drafts-v2/test-graph");
                fs::set_permissions(folder, fs::Permissions::from_mode(0o555)).unwrap();
            }
        }
        _ => panic!("no fault {fault}"),
    }
}

pub(super) fn type_new_behind_a_slow_save(live: &Live) {
    live.host.driver.shared.with_state_for_tests(|state| {
        let delays = &mut state.progress.host.fs.delays;
        delays.insert(Phase::PageTemp, Duration::from_millis(1500));
    });
    type_into(live, PAGE, MINE);
    type_into(live, NEW_PAGE, MINE);
}

/// The worker's part (`crash_worker`): type, one failed save and its record,
/// then `after`, and the process ends without any cleanup.
pub(super) fn worker(live: &Live, action: &str, fault: &str) {
    let version = match action {
        // The page is dated an hour ahead, as a device with a wrong clock
        // leaves it.
        "older-ahead" => {
            date(&live.root.join(PAGE), SystemTime::now() + hours(1));
            live.faults(Phase::PageTemp, 10_000);
            type_into(live, PAGE, MINE)
        }
        "older-delete" => {
            break_records(live, fault);
            let page = PageId::from(PAGE);
            let deleted = live.host.delete(None, &page, Some(BASE.as_bytes()));
            assert_eq!(deleted, PageOperation::Applied);
            assert!(!live.root.join(PAGE).exists());
            type_into(live, PAGE, BASE)
        }
        // Renamed, and a page with the old name and the old text made again.
        "older-rename" => {
            break_records(live, fault);
            drop(rename(&live.host, &live.store));
            until("the page is renamed", || !live.root.join(OLD).exists());
            type_into(live, OLD, "- old\n");
            live.until_disk(OLD, "- old\n");
            std::process::abort();
        }
        // A new page typed while another page's save is slow, saved, and its
        // record cannot be removed.
        "older-new" => {
            break_records(live, fault);
            type_new_behind_a_slow_save(live);
            live.until_disk(NEW_PAGE, MINE);
            until("the new page is saved", || {
                live.host.driver.shared.with_state_for_tests(|state| {
                    let host = &state.progress.host;
                    host.pages.get(NEW_PAGE).is_none_or(Page::clean)
                })
            });
            assert!(!records(live).is_empty());
            std::process::abort();
        }
        _ => {
            live.faults(Phase::PageTemp, 1);
            type_into(live, PAGE, MINE)
        }
    };
    if action != "older-delete" {
        until("the text is recorded", || {
            live.host.driver.shared.with_state_for_tests(|state| {
                let host = &state.progress.host;
                host.worker.is_none() && !host.drafts.is_empty()
            })
        });
    }
    match action {
        "older-undo" | "older-clock" => {
            if action == "older-clock" {
                // The clock is set back an hour after the record was made.
                for record in records(live) {
                    date(&record, SystemTime::now() + hours(1));
                }
            }
            break_records(live, fault);
            live.until_disk(PAGE, MINE);
            live.submit(PAGE, BASE, version, None).unwrap();
        }
        // Undone before the text was ever saved.
        "older-unsaved" => {
            break_records(live, fault);
            live.submit(PAGE, BASE, version, None).unwrap();
        }
        _ => {}
    }
    let saved = action != "older-ahead";
    until("the page is saved", || {
        live.host.driver.shared.with_state_for_tests(|state| {
            let page = &state.progress.host.pages[PAGE];
            !saved || page.clean() && page.buf.as_deref() == Some(BASE.as_bytes())
        })
    });
    assert_eq!(live.disk(PAGE), BASE);
    std::process::abort();
}

/// The folder a start needs is usable again.
fn unlock(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let folder = dir.join("app/drafts-v2/test-graph");
        fs::set_permissions(folder, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// The next start leaves the page as it was saved, whatever it offers.
fn the_later_save_stays(case: &str, kept: bool) {
    let dir = attack::dead(case);
    unlock(dir.path());
    let live = attack::start(dir);
    assert_eq!(live.disk(PAGE), BASE, "{case}");
    let unsaved = live.host.draft_status().unsaved;
    // The older text can still be looked at beside the page.
    assert_eq!(unsaved.len(), usize::from(kept), "{case}: {unsaved:?}");
    assert!(
        unsaved.iter().all(|page| page.conflict),
        "{case}: {unsaved:?}"
    );
    live.host.stop();
}

#[test]
fn an_undo_that_was_saved_is_not_undone_by_an_older_record() {
    the_later_save_stays("older-undo:unlink", true);
    the_later_save_stays("older-undo:unlink-sync", true);
    // The record's file is gone; only its folder is not flushed.
    the_later_save_stays("older-undo:sync", false);
}

#[test]
fn an_undo_before_the_first_save_is_not_undone_by_an_older_record() {
    the_later_save_stays("older-unsaved:all", true);
    // The undo still got its own record, so nothing is left to offer.
    the_later_save_stays("older-unsaved:unlink-sync", false);
}

#[cfg(unix)]
#[test]
fn an_undo_is_not_undone_by_a_record_in_a_locked_folder() {
    // SAFETY: asks for this process's own user only. Root ignores the lock.
    if unsafe { libc::geteuid() } != 0 {
        the_later_save_stays("older-undo:locked", true);
    }
}

/// The deletion's record is still there when the page is made again with the
/// same text: the page stays, and Tine takes input meanwhile.
#[test]
fn a_page_made_again_is_not_deleted_by_an_older_record() {
    the_later_save_stays("older-delete:unlink", true);
}

/// The same for a rename whose record is still there: the page made again
/// under the old name is not taken for the one the rename still has to remove.
#[test]
fn a_page_made_again_under_its_old_name_is_not_removed_by_an_older_rename() {
    let live = attack::start(attack::dead("older-rename:unlink"));
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(live.disk(OLD), "- old\n");
    assert_eq!(live.disk(NEW), "- old\n");
    live.host.stop();
}

/// The dates that decide are kept in the order of the writes, not taken from
/// the clock alone.
#[test]
fn a_clock_set_back_does_not_let_an_older_record_win() {
    the_later_save_stays("older-clock:unlink", true);
}

#[test]
fn a_page_dated_in_the_future_gets_its_unsaved_text_back() {
    let reopened = killed("older-ahead:none");
    assert_eq!(reopened.offered, [(PAGE.to_string(), true, false)]);
    reopened.live.until_disk(PAGE, MINE);
    reopened.end();
}

/// What another program can do to the page's date between the kill and the
/// start, its text unchanged. Returns whether Tine asks.
fn asks_after(change: impl FnOnce(&Path)) -> bool {
    let dir = attack::dead("older-ahead:none");
    let page = dir.path().join("graph").join(PAGE);
    change(&page);
    let live = attack::start(dir);
    let asks = (live.host.draft_status().unsaved.iter()).any(|page| page.conflict);
    assert_eq!(live.disk(PAGE), if asks { BASE } else { MINE });
    live.host.stop();
    asks
}

#[test]
fn a_changed_date_asks_and_an_unchanged_page_does_not() {
    assert!(!asks_after(|_| {}));
    assert!(asks_after(|page| date(page, SystemTime::now() + hours(3))));
    // Written in place with an old date: nothing tells it from no change.
    assert!(!asks_after(|page| date(page, SystemTime::now() - hours(3))));
}

/// What `dir`'s start says of the new page: offered or not, and never
/// written while nobody answers. Its live host.
fn asks_for_the_new_page(dir: tempfile::TempDir, asks: bool) -> Live {
    let live = attack::start(dir);
    let unsaved: Vec<_> = (live.host.draft_status().unsaved.into_iter())
        .map(|page| (page.path, page.conflict))
        .filter(|(path, _)| path == NEW_PAGE)
        .collect();
    let expected = asks.then(|| (NEW_PAGE.to_string(), true));
    assert_eq!(unsaved, Vec::from_iter(expected));
    live
}

/// A new page was saved, its record stayed behind, and another device deleted
/// or renamed the page: it does not come back by itself.
#[test]
fn a_new_page_deleted_or_renamed_elsewhere_does_not_come_back() {
    for renamed in [false, true] {
        let dir = attack::dead("older-new:unlink");
        let pages = dir.path().join("graph/pages");
        if renamed {
            fs::rename(pages.join("Bar.md"), pages.join("Better name.md")).unwrap();
        } else {
            fs::remove_file(pages.join("Bar.md")).unwrap();
        }
        let live = asks_for_the_new_page(dir, true);
        assert!(!live.root.join(NEW_PAGE).exists(), "renamed: {renamed}");
        live.host.stop();
    }
    // Still there, it has the text: nothing to ask.
    let live = asks_for_the_new_page(attack::dead("older-new:unlink"), false);
    assert_eq!(live.disk(NEW_PAGE), MINE);
    live.host.stop();
}

/// Killed before the new page was ever saved: the text is offered, also at
/// the start after a second kill, and kept once the user says so.
#[test]
fn a_new_page_that_was_never_saved_keeps_its_text() {
    let dir = attack::dead("create-waiting:PageTemp#1");
    assert!(!dir.path().join("graph").join(NEW_PAGE).exists());
    // The folders as this start leaves them, as a kill now would.
    let again = tempfile::tempdir().unwrap();
    let live = asks_for_the_new_page(dir, true);
    assert!(!live.root.join(NEW_PAGE).exists());
    for (path, bytes) in files(live._dir.path()) {
        let to = again.path().join(path);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(to, bytes).unwrap();
    }
    live.host.stop();
    let live = asks_for_the_new_page(again, true);
    let (key, held) = live.open(NEW_PAGE);
    live.host.driver.shared.with_state_for_tests(|state| {
        let page = &state.progress.host.pages[NEW_PAGE];
        assert_eq!(page.buf.as_deref(), Some(MINE.as_bytes()));
    });
    live.submit(&key, MINE, held.version, Some(&held.disk.unwrap()))
        .unwrap();
    live.until_disk(NEW_PAGE, MINE);
    live.host.stop();
}

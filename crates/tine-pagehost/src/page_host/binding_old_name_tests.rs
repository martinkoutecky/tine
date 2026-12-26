//! Text typed on a page that a running operation still has to remove, while
//! the recovery folder takes no writes: the page is saved and input goes on.
//! However often Tine is killed and started afterwards, with the folder
//! broken or working again, that text is never removed, and never replaced
//! without a question.
use super::*;

const FIRST: &str = "- typed under the old name\n";
const TYPED: &str = "- typed under the old name\n- and typed on\n";

/// The worker's part (`crash_worker`): the operation, stopped halfway, the
/// folder broken, and two texts typed and saved.
pub(super) fn worker(live: &Live, action: &str, fault: &str) {
    let page = if action == "name-rename" { OLD } else { PAGE };
    let held = |test: &dyn Fn(&Host<ProductionIo>) -> bool| {
        (live.host.driver.shared).with_state_for_tests(|state| test(&state.progress.host))
    };
    if action == "name-rename" {
        // The linking page conflicts, so the old page's removal waits.
        live.faults(Phase::PageTemp, 10_000);
        assert!(rename(&live.host, &live.store).is_err());
        let (key, _) = live.open(REF);
        let id = live.submit(&key, "- typed\n", 0, None).unwrap();
        live.answer(&key, id);
        clear_faults(live);
        live.until_disk(NEW, "- old\n");
        until("the new page is saved", || {
            held(&|host| host.pages.get(NEW).is_none_or(Page::clean) && host.worker.is_none())
        });
    } else {
        live.faults(Phase::TrashMove, 10_000);
        let deleted = live
            .host
            .delete(None, &PageId::from(PAGE), Some(BASE.as_bytes()));
        assert_ne!(deleted, PageOperation::Applied);
        until("the deletion is recorded", || {
            held(&|host| host.worker.is_none() && !host.drafts.is_empty())
        });
    }
    older::break_records(live, fault);
    assert!(live.root.join(page).exists(), "the removal still waits");
    for text in [FIRST, TYPED] {
        type_into(live, page, text);
        live.until_disk(page, text);
    }
    // Another page too.
    type_into(live, "pages/Another.md", MINE);
    live.until_disk("pages/Another.md", MINE);
    assert_eq!(live.disk(page), TYPED);
    std::process::abort();
}

/// Start after start on what a kill left: the first two with the folder still
/// broken, killed again (nothing of a stopping Tine runs), then two with it
/// working.
fn starts(case: &str, page: &str, check: impl Fn(&Live, &str)) {
    let mut dir = attack::dead(case);
    for start in 1..=4 {
        let broken = start <= 2;
        if broken && case.ends_with(":locked") {
            older::lock(dir.path());
        } else if broken {
            for phase in [Phase::DraftTemp, Phase::DraftUnlink] {
                crate::page_host::faults::fail(phase, std::io::ErrorKind::Other, 10_000);
            }
        } else if !broken {
            older::unlock(dir.path());
        }
        let live = attack::start(dir);
        let case = format!("{case}, start {start}");
        assert_eq!(live.disk(page), TYPED, "{case}");
        // A question may be asked about it. The page takes input meanwhile.
        let unsaved = live.host.draft_status().unsaved;
        for held in unsaved.iter().filter(|held| held.path == page) {
            assert!(held.conflict, "{case}: {unsaved:?}");
        }
        check(&live, &case);
        dir = copied(live);
    }
}

/// The files as they are now, for the next start: this one ends as a kill
/// would, with nothing of its own cleaned up.
fn copied(live: Live) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, bytes) in files(live._dir.path()) {
        let to = dir.path().join(&path);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(&to, bytes).unwrap();
        let from = fs::File::open(live._dir.path().join(&path)).unwrap();
        let made = from.metadata().unwrap().modified().unwrap();
        (fs::File::options().append(true).open(&to).unwrap())
            .set_modified(made)
            .unwrap();
    }
    for folder in ["graph/logseq", "app/drafts-v2/test-graph"] {
        fs::create_dir_all(dir.path().join(folder)).unwrap();
    }
    live.host.stop();
    dir
}

/// The renamed page keeps its whole text, and neither page has the other's.
fn a_renames_old_name(fault: &str) {
    starts(&format!("name-rename:{fault}"), OLD, |live, case| {
        assert_eq!(live.disk(NEW), "- old\n", "{case}");
    });
}

fn a_deleted_page(fault: &str) {
    starts(&format!("name-delete:{fault}"), PAGE, |_, _| {});
}

#[test]
fn text_under_a_renamed_pages_old_name_is_saved_while_no_record_can_be_written() {
    a_renames_old_name("all");
}

#[test]
fn text_on_a_page_being_deleted_is_saved_while_no_record_can_be_written() {
    a_deleted_page("all");
}

#[test]
fn text_on_a_page_being_deleted_is_saved_while_no_record_can_be_removed() {
    a_deleted_page("unlink");
}

#[test]
fn text_under_a_renamed_pages_old_name_is_saved_while_no_record_can_be_removed() {
    a_renames_old_name("unlink");
}

#[cfg(unix)]
#[test]
fn text_on_a_page_an_operation_removes_is_saved_in_a_locked_folder() {
    // SAFETY: asks for this process's own user only. Root ignores the lock.
    if unsafe { libc::geteuid() } != 0 {
        a_renames_old_name("locked");
        a_deleted_page("locked");
    }
}

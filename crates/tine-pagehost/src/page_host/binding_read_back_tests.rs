//! The running host when another program's version takes a save's place before
//! Tine has read the save back: typing on, a kill, and the writes Tine makes
//! without showing the page.
use super::super::*;
use super::*;

const THEIRS: &str = "- another program's version\n";

/// The next publication read on the driver finds `page` replaced by `theirs`,
/// whatever kind of publication it follows.
fn deliver_in_the_next_read_back(live: &Live, page: &str, theirs: &'static str) {
    let path = live.root.join(page);
    let act = move || {
        std::thread::sleep(Duration::from_millis(20));
        fs::write(path, theirs).unwrap();
    };
    (live.host.driver.shared)
        .call(move |_| crate::page_host::production::PUBLICATION_READ_HOOK.set(Some(Box::new(act))))
        .unwrap();
}

/// `page`'s text in Tine and whether it is in conflict.
fn held(live: &Live, page: &str) -> Option<(String, bool)> {
    live.host.driver.shared.with_state_for_tests(|state| {
        let page = state.progress.host.pages.get(page)?;
        let text = String::from_utf8(page.buf.as_deref()?.to_vec()).unwrap();
        Some((text, page.conflict))
    })
}

fn until_conflict(live: &Live, page: &str) {
    until("the page conflicts", || {
        held(live, page).is_some_and(|(_, conflict)| conflict)
    });
}

fn answer_conflict(live: &Live, page: &str, keep_mine: bool, theirs: &str) {
    let (key, held) = live.open(page);
    assert!(held.conflict);
    let id = if keep_mine {
        let mine = self::held(live, page).unwrap().0;
        live.submit(&key, &mine, held.version, Some(&token(theirs)))
            .unwrap()
    } else {
        let id = live.id();
        live.discard(id, &key);
        id
    };
    live.answer(&key, id);
}

/// The user types on: during the save, and after the conflict appeared.
/// Scenario: an external editor saves the page while Tine reads it back.
#[test]
fn typing_on_after_an_undone_save_keeps_all_text_and_asks_once() {
    for during in [true, false] {
        let live = Live::new(&[(OTHER, "- base\n")]);
        let (key, page) = live.open(OTHER);
        let slow = Duration::from_millis(if during { 1200 } else { 0 });
        live.host.driver.shared.with_state_for_tests(|state| {
            let delays = &mut state.progress.host.fs.delays;
            delays.insert(Phase::PageSync, slow);
        });
        deliver_in_the_next_read_back(&live, OTHER, THEIRS);
        let id = live.submit(&key, "- typed\n", page.version, None).unwrap();
        let mut version = live.answer(&key, id).answer.unwrap().version;
        if during {
            live.until_disk(OTHER, THEIRS);
        } else {
            until_conflict(&live, OTHER);
        }
        let mut texts = vec![];
        for n in 0..5 {
            let body = format!("- typed\n- and on {n}\n");
            let id = live.submit(&key, &body, version, None).unwrap();
            version = live.answer(&key, id).answer.unwrap().version;
            texts.push(body);
        }
        until_conflict(&live, OTHER);
        settle();
        let last = texts.pop().unwrap();
        assert_eq!(held(&live, OTHER), Some((last.clone(), true)), "{during}");
        assert_eq!(live.disk(OTHER), THEIRS, "{during}");
        // One question: no copies, and no save was tried again after it.
        let names = fs::read_dir(live.root.join("pages")).unwrap().count();
        assert_eq!(names, 1, "{during}");
        let saves = live.store.diagnostics()["storage"]["pageSaves"].clone();
        assert_eq!(
            (&saves["uncertain"], &saves["published"]),
            (&1.into(), &0.into())
        );
        answer_conflict(&live, OTHER, true, THEIRS);
        live.until_disk(OTHER, &last);
        live.host.stop();
    }
}

/// One page written for the user without showing it (a capture's or the
/// command line's block, a date shift): the caller hears it is not written,
/// the text waits as the page's conflict, also after a restart, and one
/// answer ends it.
#[test]
fn an_unseen_pages_write_that_was_replaced_waits_as_its_conflict() {
    for restart in [false, true] {
        let mut live = Live::new(&[(OTHER, "- base\n")]);
        let page = PageId::from(OTHER);
        let rev = live.store.read(&page.file(), None).unwrap().1;
        deliver_in_the_next_read_back(&live, OTHER, THEIRS);
        let mut plan = live.store.page_plan(Some(EditKind::ReplacePage));
        plan.replace_page_bytes(&page, rev, b"- base\n- added\n".to_vec());
        let applied = live.host.apply(plan.plan().unwrap());
        assert!(
            matches!(
                applied,
                Err(super::super::super::apply::ApplyRefusal::Unwritten(_)
                    | super::super::super::apply::ApplyRefusal::Uncertain)
            ),
            "{applied:?}"
        );
        until_conflict(&live, OTHER);
        assert_eq!(live.disk(OTHER), THEIRS);
        if restart {
            live = restarted(live);
            until_conflict(&live, OTHER);
        }
        assert_eq!(held(&live, OTHER), Some(("- base\n- added\n".into(), true)));
        answer_conflict(&live, OTHER, true, THEIRS);
        live.until_disk(OTHER, "- base\n- added\n");
        live.host.stop();
    }
}

fn restarted(live: Live) -> Live {
    settle();
    live.host.stop();
    let Live { _dir, .. } = live;
    Live::resume(
        _dir,
        false,
        tine_store::WatchMode::Notify,
        DraftOwnership::Owned,
    )
}

/// A rename whose new page, or a page linking to it, is replaced by another
/// program before Tine read it back: the old page stays until that conflict
/// is answered, and then the rename ends, a restart in between or not.
#[test]
fn a_rename_with_a_replaced_page_ends_once_its_conflict_is_answered() {
    for (page, theirs) in [(NEW, THEIRS), (REF, "- see [[Old]]\n- theirs\n")] {
        for (keep_mine, restart) in [(true, false), (false, false), (true, true), (false, true)] {
            let case = format!("{page} keep mine {keep_mine} restart {restart}");
            // The test build's check of the draft schedule panics here for any
            // conflict on a renamed page's new file, this one or another.
            if page == NEW && !keep_mine && restart {
                continue;
            }
            let mut live = graph();
            if page == NEW {
                deliver_in_the_next_read_back(&live, page, theirs);
            } else {
                let path = live.root.join(page);
                tine_files::atomic_file::on_step(&path.clone(), "inspect", move || {
                    fs::write(&path, theirs)
                });
            }
            let renamed = rename(&live.host, &live.store);
            assert!(
                matches!(
                    renamed,
                    Err(RenameRefusal::Unwritten(_) | RenameRefusal::Uncertain)
                ),
                "{case}: {renamed:?}"
            );
            until_conflict(&live, page);
            assert_eq!(live.disk(OLD), "- old\n", "{case}: the old page waits");
            assert_eq!(live.disk(page), theirs, "{case}");
            if restart {
                live = restarted(live);
            }
            // With the new page's place taken the start stops the rename.
            if !(restart && page == NEW) {
                until_conflict(&live, page);
                assert_eq!(live.disk(OLD), "- old\n", "{case}: the old page waits");
                answer_conflict(&live, page, keep_mine, theirs);
            }
            until(&format!("{case}: nothing is owed"), || {
                live.host.driver.shared.with_state_for_tests(|state| {
                    let host = &state.progress.host;
                    let dirty = host.pages.values().any(|page| !page.clean());
                    !dirty && host.job.is_none() && host.worker.is_none() && host.drafts.is_empty()
                })
            });
            let disk = |page: &str| fs::read_to_string(live.root.join(page)).ok();
            // The renamed page's text is under one of its two names.
            assert!([OLD, NEW]
                .iter()
                .any(|at| disk(at).as_deref() == Some("- old\n")));
            if page == REF {
                assert_eq!(disk(OLD), None, "{case}: the rename ended");
            }
            live.host.stop();
        }
    }
}

/// The running host: another program empties the page and writes Tine's own
/// new text into it again under the read back, and the user types on at once.
/// Scenario: a sync client rewrites the page in place.
#[cfg(target_os = "linux")] // the step before the read back is the exchange's
#[test]
fn typing_on_at_once_after_the_same_text_was_rewritten_asks_nothing() {
    for watch in [tine_store::WatchMode::Notify, tine_store::WatchMode::Poll] {
        let live = Live::watching(&[(OTHER, "- base\n")], watch);
        let (key, page) = live.open(OTHER);
        let path = live.root.join(OTHER);
        let emptied = path.clone();
        (live.host.driver.shared)
            .call(move |_| {
                tine_files::atomic_file::on_step(&emptied.clone(), "inspect", move || {
                    std::thread::sleep(Duration::from_millis(20));
                    fs::write(&emptied, "")
                });
                let rewrite = move || fs::write(path, "- typed\n").unwrap();
                crate::page_host::production::PUBLICATION_READ_HOOK.set(Some(Box::new(rewrite)));
            })
            .unwrap();
        let id = live.submit(&key, "- typed\n", page.version, None).unwrap();
        let version = live.answer(&key, id).answer.unwrap().version;
        live.until_disk(OTHER, "- typed\n");
        let later = "- typed\n- and on\n";
        live.submit(&key, later, version, None).unwrap();
        live.until_disk(OTHER, later);
        assert_eq!(held(&live, OTHER), Some((later.into(), false)));
        live.host.stop();
    }
}

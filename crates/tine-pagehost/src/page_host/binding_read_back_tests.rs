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
        .call(move |_| tine_store::test_host_probes::PUBLICATION_READ_HOOK.set(Some(Box::new(act))))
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

/// Nothing is asked, `page` is `text` in Tine and in its file, and it names
/// `taken`, the words of Tine's save that went with it.
fn until_it_stands(live: &Live, page: &str, text: &str, taken: &[&str]) {
    until("the page is as its file", || {
        held(live, page).is_none_or(|now| now == (text.into(), false)) && live.disk(page) == text
    });
    settle();
    assert!(held(live, page).is_none_or(|now| now == (text.into(), false)));
    assert_eq!(live.disk(page), text);
    let named = live.host.driver.shared.with_state_for_tests(|state| {
        let taken = state.progress.written.taken(page);
        taken.map_or_else(Vec::new, |taken| taken.blocks)
    });
    assert_eq!(named, taken);
}

/// The user types on: during the save, and once the page shows the other
/// version. What was typed on is in the file beside that version.
/// Scenario: an external editor saves the page while Tine reads it back.
#[test]
fn typing_on_after_an_undone_save_keeps_both_texts_and_asks_nothing() {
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
        let typed_on = if during {
            live.until_disk(OTHER, THEIRS);
            "- typed\n"
        } else {
            until_it_stands(&live, OTHER, THEIRS, &["typed"]);
            version = live.version(&key);
            THEIRS
        };
        for n in 0..5 {
            let body = format!("{typed_on}- and on {n}\n");
            let id = live.submit(&key, &body, version, None).unwrap();
            version = live.answer(&key, id).answer.unwrap().version;
        }
        // After a block that is gone it stands first.
        let both = match during {
            true => format!("- and on 4\n{THEIRS}"),
            false => format!("{THEIRS}- and on 4\n"),
        };
        until_it_stands(&live, OTHER, &both, &["typed"]);
        let names = fs::read_dir(live.root.join("pages")).unwrap().count();
        assert_eq!(names, 1, "{during}: no copies");
        live.host.stop();
    }
}

/// One page written for the user without showing it (a capture's or the
/// command line's block, a date shift): the caller hears it is not written,
/// and the other version stands, also after a restart.
#[test]
fn an_unseen_pages_write_that_was_replaced_is_no_success_and_asks_nothing() {
    let live = Live::new(&[(OTHER, "- base\n")]);
    let page = PageId::from(OTHER);
    let rev = live.store.read(&page.file(), None).unwrap().1;
    deliver_in_the_next_read_back(&live, OTHER, THEIRS);
    let mut plan = live.store.page_plan(Some(EditKind::ReplacePage));
    plan.replace_page_bytes(&page, rev, b"- base\n- added\n".to_vec());
    let applied = live.host.apply(plan.plan().unwrap());
    assert!(
        matches!(
            applied,
            Err(super::super::super::apply::ApplyRefusal::Superseded(_))
        ),
        "{applied:?}"
    );
    until_it_stands(&live, OTHER, THEIRS, &["added"]);
    let live = restarted(live);
    until_it_stands(&live, OTHER, THEIRS, &[]);
    live.host.stop();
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
/// program before Tine read it back: that version stands, and the rename ends,
/// a restart in between or not. The old page's text stays in one of its two
/// files.
#[test]
fn a_rename_with_a_replaced_page_ends_and_keeps_that_version() {
    for (page, theirs) in [(NEW, THEIRS), (REF, "- see [[Old]]\n- theirs\n")] {
        for restart in [false, true] {
            let case = format!("{page} restart {restart}");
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
                    Err(RenameRefusal::Superseded(_)
                        | RenameRefusal::Unwritten(_)
                        | RenameRefusal::Uncertain)
                ),
                "{case}: {renamed:?}"
            );
            if restart {
                live = restarted(live);
            }
            until(&format!("{case}: nothing is owed"), || {
                live.host.driver.shared.with_state_for_tests(|state| {
                    let host = &state.progress.host;
                    let dirty = host.pages.values().any(|page| !page.clean());
                    !dirty && host.job.is_none() && host.worker.is_none() && host.drafts.is_empty()
                })
            });
            assert_eq!(live.disk(page), theirs, "{case}");
            let disk = |page: &str| fs::read_to_string(live.root.join(page)).ok();
            let old = if page == NEW { OLD } else { NEW };
            assert_eq!(disk(old).as_deref(), Some("- old\n"), "{case}");
            assert_eq!(disk(OLD).is_some(), page == NEW, "{case}");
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
                tine_store::test_host_probes::PUBLICATION_READ_HOOK.set(Some(Box::new(rewrite)));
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

/// An older page written back just after a save: the window hears the words
/// that went, and its answer puts them back into the page as it is by then, or
/// leaves them out; the page's text comes to it either way.
#[test]
fn the_answer_puts_taken_words_back_or_leaves_them_out() {
    for put_back in [true, false] {
        let (old, typed) = ("- one\n- two\n", "- one\n- two typed\n");
        let live = Live::new(&[(OTHER, old)]);
        let (key, page) = live.open(OTHER);
        let id = live.submit(&key, typed, page.version, None).unwrap();
        live.answer(&key, id);
        live.until_disk(OTHER, typed);
        settle();
        fs::write(live.root.join(OTHER), old).unwrap();
        let named = live.wait(&key, "the words", |mail| !mail.notice.taken.is_empty());
        assert_eq!(named.notice.taken, ["two typed"]);
        assert!(!named.page.unwrap().conflict);
        // Another write in between; what it did stays.
        live.external(&key, "- one more\n- two\n");
        let (id, session) = (live.id(), live.host.session());
        (live.host)
            .answer_taken(session, id, &key, put_back)
            .unwrap();
        let text = if put_back {
            let answer = live.answer(&key, id);
            assert!(answer.answer.unwrap().took && answer.notice.taken.is_empty());
            "- one more\n- two typed\n"
        } else {
            live.wait(&key, "no words", |mail| mail.notice.taken.is_empty());
            "- one more\n- two\n"
        };
        until_it_stands(&live, OTHER, text, &[]);
        live.host.stop();
    }
}

/// The words came back before the answer did: it is refused, and what is typed
/// next is saved. An answer that is taken is always answered.
#[test]
fn words_that_are_back_already_are_not_put_back() {
    let live = Live::new(&[(OTHER, "- one\n")]);
    let (key, page) = live.open(OTHER);
    let (id, session) = (live.id(), live.host.session());
    assert_eq!(
        live.host.answer_taken(session, id, &key, true),
        Err(PageRefusal::NotAdmitted)
    );
    (live.host.answer_taken(session, live.id(), &key, false)).unwrap();
    live.submit(&key, "- one more\n", page.version, None)
        .unwrap();
    live.until_disk(OTHER, "- one more\n");
    live.host.stop();
}

/// A window that made a page out of the empty one it shows, for a page that has
/// no file, says so in its own way of writing an empty page.
#[test]
fn a_page_made_from_the_empty_one_shown_is_saved() {
    for (file, text) in [(OTHER, "- made\n"), ("pages/Made.org", "* made\n")] {
        let live = Live::new(&[(REF, "- see\n")]);
        let (key, _) = live.open(file);
        let made = live.dto(&key, text);
        let mut empty = made.clone();
        empty.blocks.clear();
        let id = live.submit_dto_from(&key, &made, &empty);
        assert!(!live.answer(&key, id).page.unwrap().conflict);
        live.until_disk(file, text);
        live.host.stop();
    }
}

/// Nothing changed since: the words come back to the page's window as well,
/// although what the host made of them is just what it was given.
#[test]
fn words_put_back_into_the_same_older_page_are_shown() {
    let live = Live::new(&[(OTHER, "- one\n")]);
    let (key, page) = live.open(OTHER);
    let id = live
        .submit(&key, "- one typed\n", page.version, None)
        .unwrap();
    live.answer(&key, id);
    live.until_disk(OTHER, "- one typed\n");
    settle();
    fs::write(live.root.join(OTHER), "- one\n").unwrap();
    live.wait(&key, "the words", |mail| !mail.notice.taken.is_empty());
    let (id, session) = (live.id(), live.host.session());
    (live.host).answer_taken(session, id, &key, true).unwrap();
    let MailText::Page { dto } = live.answer(&key, id).page.unwrap().text else {
        panic!("the page's text");
    };
    assert_eq!(dto.blocks[0].raw, "one typed");
    until_it_stands(&live, OTHER, "- one typed\n", &[]);
    live.host.stop();
}

/// "Always ask": an outside write beside typed text is the user's to join.
#[test]
fn always_ask_asks_where_both_texts_could_stand() {
    for asks in [true, false] {
        let live = Live::new(&[(OTHER, "- one\n- two\n")]);
        live.host.asks_when(move || asks);
        let (key, page) = live.open(OTHER);
        live.submits_wait();
        let id = live
            .submit(&key, "- one\n- two mine\n", page.version, None)
            .unwrap();
        live.answer(&key, id);
        fs::write(live.root.join(OTHER), "- one theirs\n- two\n").unwrap();
        if asks {
            live.until_it_asks(&key);
            assert_eq!(live.disk(OTHER), "- one theirs\n- two\n");
        } else {
            live.until_disk(OTHER, "- one theirs\n- two mine\n");
        }
        live.host.stop();
    }
}

//! Which of a record, a page file and nothing is the newest after a kill,
//! and text whose record or save could not be made. Each case is a really
//! killed process, started again.
use super::*;
use crate::page_host::kept::{Kept, KeptTexts};

#[path = "binding_newest_held_tests.rs"]
mod held;
#[path = "binding_newest_order_tests.rs"]
mod order;
pub(super) fn start_and_die(page: &str) {
    order::start_and_die(page)
}

fn hold(live: &Live, phase: Phase, ms: u64) {
    live.host.driver.shared.with_state_for_tests(|state| {
        let delays = &mut state.progress.host.fs.delays;
        delays.insert(phase, Duration::from_millis(ms));
    });
}

fn recorded(live: &Live, page: &str) {
    until("the text is recorded", || {
        live.host.driver.shared.with_state_for_tests(|state| {
            let host = &state.progress.host;
            host.worker.is_none() && host.drafts.values().flatten().any(|r| r.page == page)
        })
    });
}

fn broken(live: &Live) {
    for phase in [Phase::DraftTemp, Phase::DraftUnlink, Phase::DraftSync] {
        live.faults(phase, 10_000);
    }
}

/// The one block of `PAGE` goes to `OLD`.
fn move_a_block(live: &Live) -> Result<(), PageRefusal> {
    let (a, from) = live.open(PAGE);
    let (b, to) = live.open(OLD);
    live.host.move_blocks(
        live.host.session(),
        live.id(),
        (&a, &live.dto(&a, "- left\n"), from.version),
        (&b, &live.dto(&b, "- old\n- base\n"), to.version),
        &[EditKind::MoveBlocks],
    )
}

pub(super) fn worker(live: &Live, action: &str) {
    match action {
        // The page's save keeps failing; its text is recorded.
        "newest-draft" => {
            live.faults(Phase::PageTemp, 10_000);
            type_into(live, PAGE, MINE);
            recorded(live, PAGE);
        }
        // A new page's first save fails and is recorded; the retry saves it,
        // and its record cannot be removed.
        "newest-new-saved" => {
            live.faults(Phase::PageTemp, 1);
            type_into(live, NEW_PAGE, MINE);
            recorded(live, NEW_PAGE);
            live.faults(Phase::DraftUnlink, 10_000);
            live.until_disk(NEW_PAGE, MINE);
            std::thread::sleep(Duration::from_millis(300));
        }
        // A rename cannot remove its old page yet; the recovery folder breaks;
        // the user writes a page under the old name.
        "newest-old-name" => {
            live.faults(Phase::TrashMove, 10_000);
            drop(rename(&live.host, &live.store));
            live.until_disk(NEW, "- old\n");
            broken(live);
            type_into(live, OLD, MINE);
            std::thread::sleep(Duration::from_millis(5000));
            eprintln!(
                "NEWEST old name on disk: {:?}",
                fs::read_to_string(live.root.join(OLD))
            );
        }
        // A rename cannot remove its old page yet; the user writes a page
        // under the old name, and that cannot be saved either.
        "newest-old-text" => {
            live.faults(Phase::TrashMove, 10_000);
            drop(rename(&live.host, &live.store));
            live.until_disk(NEW, "- old\n");
            live.faults(Phase::PageTemp, 10_000);
            type_into(live, OLD, MINE);
            order::recorded_alone(live, OLD);
        }
        // The disk is stuck in one step for four seconds; the user types on.
        "newest-stuck" => {
            let kept = (live.host.driver.shared)
                .with_state_for_tests(|state| state.progress.host.fs.kept.clone());
            hold(live, Phase::PageTemp, 4000);
            let version = type_into(live, PAGE, MINE);
            std::thread::spawn(move || {
                // What the window does with text the host has not made safe
                // for a second (branch 2): the host's own call waits.
                std::thread::sleep(Duration::from_millis(1900));
                kept.put("typed", PAGE, LATER.as_bytes()).unwrap();
                std::thread::sleep(Duration::from_millis(1600));
                std::process::abort();
            });
            std::thread::sleep(Duration::from_millis(900));
            let _ = live.submit(PAGE, LATER, version, None);
            std::thread::sleep(Duration::from_secs(10));
        }
        // A refused move leaves its record behind.
        "newest-move" => {
            live.faults(Phase::DraftSync, 10_000);
            live.faults(Phase::DraftUnlink, 10_000);
            let moved = move_a_block(live);
            eprintln!("NEWEST move admitted: {}", moved.is_ok());
            std::thread::sleep(Duration::from_millis(3000));
        }
        // A move that is killed at one of its two saves.
        "newest-move-cut" => {
            move_a_block(live).unwrap();
            std::thread::sleep(Duration::from_millis(3000));
        }
        // The page is deleted elsewhere while its text could not be saved.
        "newest-aside" => {
            live.faults(Phase::PageTemp, 10_000);
            type_into(live, PAGE, MINE);
            recorded(live, PAGE);
            fs::remove_file(live.root.join(PAGE)).unwrap();
            let kept = |state: &mut State<ProductionIo, SystemClock>| {
                !state.progress.host.fs.kept.list().texts.is_empty()
            };
            until("the text is kept", || {
                live.host.driver.shared.with_state_for_tests(kept)
            });
        }
        "newest-held" => held::hold_and_die(live),
        _ => panic!("unknown action {action}"),
    }
    std::process::abort();
}

/// Saved, then deleted on another device: it does not come back by itself.
#[test]
fn a_new_page_saved_at_the_second_try_and_deleted_elsewhere_stays_deleted() {
    let dir = attack::dead("newest-new-saved:none");
    fs::remove_file(dir.path().join("graph").join(NEW_PAGE)).unwrap();
    let live = attack::start(dir);
    std::thread::sleep(Duration::from_millis(1500));
    let back = live.root.join(NEW_PAGE).exists();
    live.host.stop();
    assert!(!back, "the deleted page is back");
}

/// WORK.md 8f.
#[test]
fn text_under_a_renamed_pages_old_name_is_saved_while_records_cannot_be_written() {
    let reopened = killed("newest-old-name:none");
    let found = reopened.finds(MINE);
    let files = reopened.files();
    reopened.end();
    assert!(found, "{files:?}");
}

#[test]
fn text_typed_while_the_disk_is_stuck_is_found_again() {
    let reopened = killed("newest-stuck:none");
    let found = reopened.finds(LATER);
    reopened.end();
    assert!(found);
}

/// WORK.md 8f, point 6.
#[test]
fn a_refused_move_is_not_made_by_the_next_start() {
    let reopened = killed("newest-move:none");
    std::thread::sleep(Duration::from_millis(1500));
    let (from, to) = (reopened.live.disk(PAGE), reopened.live.disk(OLD));
    reopened.end();
    assert_eq!((from.as_str(), to.as_str()), (BASE, "- old\n"));
}

/// WORK.md 8h: never saved. The text is offered, the page does not come back
/// by itself, a capture sent to it replaces nothing, and a text thrown away
/// is not offered again.
#[test]
fn a_new_page_killed_before_its_first_save_is_offered_as_a_kept_text() {
    let reopened = killed("create-waiting:PageTemp#1");
    let kept = reopened.kept();
    assert_eq!(kept, [(NEW_PAGE.to_string(), kept[0].1.clone())]);
    assert_eq!(reopened.offered, []);
    assert!(!reopened.live.root.join(NEW_PAGE).exists());
    let (key, page) = reopened.live.open(NEW_PAGE);
    assert!(!page.conflict && !page.risk);
    (reopened.live)
        .submit(&key, "- captured\n", page.version, None)
        .unwrap();
    reopened.live.until_disk(NEW_PAGE, "- captured\n");
    assert_eq!(reopened.kept(), kept);
    let store = (reopened.live.host.driver.shared)
        .with_state_for_tests(|state| state.progress.host.fs.kept.clone());
    let shown = store.list().texts.remove(0);
    assert!(!store.remove(&shown.id, "- another text\n").unwrap());
    assert_eq!(reopened.kept(), kept);
    assert!(store
        .remove(&shown.id, str::from_utf8(&shown.text).unwrap())
        .unwrap());
    reopened.live.host.stop();
    let Live { _dir, .. } = reopened.live;
    let live = attack::start(_dir);
    let left =
        (live.host.driver.shared).with_state_for_tests(|state| state.progress.host.fs.kept.list());
    live.host.stop();
    assert_eq!(left.texts, []);
}

/// Start `live` again on what a killed Tine left, and what it asks about.
fn again(dir: tempfile::TempDir) -> Reopened {
    let live = Live::resume(
        dir,
        false,
        tine_store::WatchMode::Notify,
        DraftOwnership::Owned,
    );
    let offered = (live.host.draft_status().unsaved.into_iter())
        .map(|page| (page.path, page.recovered, page.conflict))
        .collect();
    settle();
    Reopened { live, offered }
}

fn asked(reopened: &Reopened, page: &str) -> bool {
    let unsaved = reopened.live.host.draft_status().unsaved;
    unsaved.iter().any(|p| p.path == page && p.conflict)
}

/// Decision 4: the page once had a file. It does not come back by itself,
/// its text is offered, and the starts after it offer it once.
#[test]
fn unsaved_text_of_a_page_deleted_while_tine_was_dead_is_a_kept_text() {
    let dir = attack::dead("newest-draft:none");
    fs::remove_file(dir.path().join("graph").join(PAGE)).unwrap();
    let mut reopened = again(dir);
    for _ in 0..2 {
        assert_eq!(reopened.kept(), [(PAGE.to_string(), MINE.to_string())]);
        assert!(!reopened.live.root.join(PAGE).exists());
        assert!(!asked(&reopened, PAGE));
        reopened.live.host.stop();
        reopened = again(reopened.live._dir);
    }
    reopened.end();
}

/// The same while Tine runs (#1041).
#[test]
fn unsaved_text_of_a_page_deleted_while_tine_runs_is_a_kept_text() {
    let live = Live::new(&[(PAGE, BASE)]);
    live.faults(Phase::PageTemp, 3);
    type_into(&live, PAGE, MINE);
    recorded(&live, PAGE);
    fs::remove_file(live.root.join(PAGE)).unwrap();
    let reopened = Reopened {
        live,
        offered: vec![],
    };
    until("the text is kept", || !reopened.kept().is_empty());
    assert_eq!(reopened.kept(), [(PAGE.to_string(), MINE.to_string())]);
    settle();
    assert!(!asked(&reopened, PAGE));
    assert!(!reopened.live.root.join(PAGE).exists());
    until("its record is gone", || {
        (reopened.live.host.driver.shared)
            .with_state_for_tests(|state| state.progress.host.drafts.is_empty())
    });
    // The page is put back: it shows its file, and the text stays kept.
    let back = reopened.live.external(PAGE, BASE);
    assert!(!back.conflict);
    assert_eq!(reopened.kept(), [(PAGE.to_string(), MINE.to_string())]);
    reopened.end();
}

/// A kept text that cannot be written is never passed over: the record
/// stays, the page is held and asked about, and nothing brings it back.
#[test]
fn a_text_that_cannot_be_kept_stays_in_its_record_and_is_asked_about() {
    let dir = attack::dead("newest-draft:none");
    fs::remove_file(dir.path().join("graph").join(PAGE)).unwrap();
    fs::write(dir.path().join("app/kept"), b"in the way").unwrap();
    let reopened = again(dir);
    assert!(asked(&reopened, PAGE));
    assert!(reopened.finds(MINE));
    assert!(!reopened.live.root.join(PAGE).exists());
    reopened.live.host.stop();
    let Live { _dir, .. } = reopened.live;
    fs::remove_file(_dir.path().join("app/kept")).unwrap();
    let reopened = again(_dir);
    assert_eq!(reopened.kept(), [(PAGE.to_string(), MINE.to_string())]);
    reopened.end();
}

/// A file with the same text, put there after the record, is another file.
#[test]
fn a_page_put_back_with_the_same_text_is_asked_about() {
    let dir = attack::dead("newest-draft:none");
    let page = dir.path().join("graph").join(PAGE);
    fs::remove_file(&page).unwrap();
    fs::write(&page, BASE).unwrap();
    let reopened = again(dir);
    assert!(asked(&reopened, PAGE));
    assert_eq!(reopened.live.disk(PAGE), BASE);
    assert!(reopened.finds(MINE));
    reopened.end();
}

/// A page nobody touched since the crash is saved without a question.
#[test]
fn an_untouched_page_is_saved_without_a_question() {
    let reopened = killed("newest-draft:none");
    reopened.live.until_disk(PAGE, MINE);
    assert!(!reopened.offered.iter().any(|(_, _, conflict)| *conflict));
    assert!(reopened.kept().is_empty());
    reopened.end();
}

/// A text typed on an older version of the page replaces neither the text
/// the start recovered nor its record: both are there, also after another
/// kill, and what is typed on from it replaces only itself.
#[test]
fn a_key_typed_before_the_recovered_text_arrived_replaces_nothing() {
    let dir = attack::dead("newest-draft:none");
    let live = attack::start_failing(dir);
    let (key, held) = live.open(PAGE);
    let id = live.submit(&key, "- old file\n- k", 0, None).unwrap();
    let answer = live.answer(PAGE, id).answer.unwrap();
    assert!(!answer.took);
    // Typed on: the version the host gave that text says so.
    let id = (live.submit(&key, "- old file\n- key", answer.version, None)).unwrap();
    live.answer(PAGE, id);
    let reopened = Reopened {
        live,
        offered: vec![],
    };
    let both = |reopened: &Reopened| {
        let early = (PAGE.to_string(), "- old file\n- key\n".to_string());
        assert_eq!(reopened.kept(), [early]);
        assert!(reopened.finds(MINE));
    };
    both(&reopened);
    assert!(asked(&reopened, PAGE), "{}", held.version);
    assert_eq!(reopened.live.disk(PAGE), BASE);
    reopened.live.host.stop();
    let reopened = again(reopened.live._dir);
    both(&reopened);
    reopened.end();
}

/// Two texts typed in one place are two: throwing one away leaves the other.
/// A damaged entry is named, and none of it is passed over.
#[test]
fn two_kept_texts_of_one_place_are_thrown_away_one_by_one() {
    let app = tempfile::tempdir().unwrap();
    let drafts = app.path().join("drafts-v2/g");
    // Two processes, or a start after a restart: nothing is shared but the
    // folder.
    let (one, other) = (Kept::beside(&drafts), Kept::beside(&drafts));
    let (a, b) = (Kept::stretch(), Kept::stretch());
    one.put(&a, PAGE, b"a").unwrap();
    other.put(&b, PAGE, b"b").unwrap();
    one.put(&a, PAGE, b"a, typed on").unwrap();
    let texts = |kept: &Kept| {
        let mut texts: Vec<_> = kept.list().texts.into_iter().map(|k| k.text).collect();
        texts.sort();
        texts
    };
    assert_eq!(texts(&other), [b"a, typed on".to_vec(), b"b".to_vec()]);
    assert!(!other.remove(&a, "a").unwrap(), "another text by now");
    assert!(other.remove(&a, "a, typed on").unwrap());
    assert_eq!(texts(&one), [b"b".to_vec()]);
    assert!(one.remove("../../x", "b").is_err());
    let path = app.path().join(format!("kept/g/{b}.kept"));
    let mut bytes = fs::read(&path).unwrap();
    bytes[12] ^= 1;
    fs::write(&path, bytes).unwrap();
    let list = one.list();
    assert_eq!(list.texts, []);
    assert_eq!(list.unreadable, [path.display().to_string()]);
}

/// A rename killed after the new page was saved; its new page is deleted
/// elsewhere, and the old one is no longer the file the rename saw.
#[test]
fn a_renamed_page_deleted_elsewhere_stays_deleted() {
    let dir = attack::dead("rename:TrashMove#0");
    let graph = dir.path().join("graph");
    fs::remove_file(graph.join(NEW)).unwrap();
    fs::write(graph.join(OLD), "- somebody else's\n").unwrap();
    let reopened = again(dir);
    assert!(!reopened.live.root.join(NEW).exists());
    assert_eq!(reopened.live.disk(OLD), "- somebody else's\n");
    assert_eq!(reopened.kept(), [(NEW.to_string(), "- old\n".to_string())]);
    let records = |state: &mut State<ProductionIo, SystemClock>| state.progress.host.drafts.len();
    until("the rename's record is gone", || {
        (reopened.live.host.driver.shared).with_state_for_tests(records) == 0
    });
    reopened.end();
}

/// The old page was gone too: the rename had ended.
#[test]
fn a_page_deleted_elsewhere_after_its_rename_stays_deleted() {
    let dir = attack::dead("rename:TrashSync#0");
    let graph = dir.path().join("graph");
    fs::remove_file(graph.join(NEW)).unwrap();
    let reopened = again(dir);
    assert!(!reopened.live.root.join(NEW).exists());
    assert!(!reopened.live.root.join(OLD).exists());
    assert_eq!(reopened.kept(), [(NEW.to_string(), "- old\n".to_string())]);
    reopened.end();
}

/// Text typed under the old name of a finished rename lapses the removal at
/// the next start by itself, and the old text put back is asked about.
#[test]
fn a_start_removes_only_the_old_page_the_rename_saw() {
    for (text, question) in [("- typed under the old name\n", false), ("- old\n", true)] {
        let dir = attack::dead("rename:TrashMove#0");
        let old = dir.path().join("graph").join(OLD);
        fs::remove_file(&old).unwrap();
        fs::write(&old, text).unwrap();
        let reopened = again(dir);
        assert_eq!(reopened.live.disk(OLD), text);
        assert_eq!(reopened.live.disk(NEW), "- old\n");
        assert_eq!(asked(&reopened, OLD), question, "{text}");
        reopened.end();
    }
}

/// A move cut off before either page was saved is asked about on the page
/// that receives the blocks, and they still stand where they were. Cut off
/// between the two saves it is finished without a question.
#[test]
fn a_move_cut_off_by_a_kill_is_asked_about_until_the_block_has_left() {
    let mut reopened = killed("newest-move-cut:PageTemp#0");
    for _ in 0..2 {
        assert!(asked(&reopened, OLD));
        assert_eq!(reopened.live.disk(PAGE), BASE);
        assert_eq!(reopened.live.disk(OLD), "- old\n");
        assert!(reopened.finds("- old\n- base\n"));
        reopened.live.host.stop();
        reopened = again(reopened.live._dir);
    }
    reopened.end();
    let reopened = killed("newest-move-cut:PageTemp#1");
    reopened.live.until_disk(PAGE, "- left\n");
    assert_eq!(reopened.live.disk(OLD), "- old\n- base\n");
    assert!(!asked(&reopened, OLD) && !asked(&reopened, PAGE));
    reopened.end();
}

/// Two Tine processes, one after the other, each lose the page under a text
/// typed on it: both texts are there, and throwing one away leaves the other.
#[test]
fn texts_kept_by_two_processes_stand_beside_each_other() {
    let dir = attack::dead("newest-aside:none");
    fs::write(dir.path().join("graph").join(PAGE), BASE).unwrap();
    let reopened = again(dir);
    reopened.live.faults(Phase::PageTemp, 10_000);
    type_into(&reopened.live, PAGE, LATER);
    recorded(&reopened.live, PAGE);
    fs::remove_file(reopened.live.root.join(PAGE)).unwrap();
    until("the second text is kept", || reopened.kept().len() == 2);
    reopened.live.host.stop();
    let reopened = again(reopened.live._dir);
    let mut texts = reopened.live.host.kept().texts;
    texts.sort_by_key(|entry| entry.text.len());
    let shown: Vec<_> = texts.iter().map(|entry| entry.text.as_str()).collect();
    assert_eq!(shown, [MINE, LATER]);
    let bound = Duration::from_secs(5);
    texts.truncate(1);
    let first = KeptTexts {
        texts,
        ..Default::default()
    };
    let mut other = first.clone();
    other.texts[0].text.push_str("- typed on\n");
    assert_eq!(reopened.live.host.throw_away(other, bound), Ok(false));
    assert_eq!(reopened.live.host.throw_away(first, bound), Ok(true));
    reopened.live.host.stop();
    let reopened = again(reopened.live._dir);
    assert_eq!(reopened.kept(), [(PAGE.to_string(), LATER.to_string())]);
    reopened.end();
}

/// A kept text whose recovery record cannot be removed is not thrown away:
/// the next start would offer it again.
#[test]
fn a_kept_text_is_not_thrown_away_while_its_record_stays() {
    let dir = attack::dead("newest-draft:none");
    fs::remove_file(dir.path().join("graph").join(PAGE)).unwrap();
    crate::page_host::production::ATTACH_FAULTS.with(|faults| {
        let queue = std::iter::repeat_n(std::io::ErrorKind::Other, 10_000).collect();
        faults.borrow_mut().insert(Phase::DraftUnlink, queue);
    });
    let reopened = again(dir);
    let kept = || reopened.live.host.kept();
    let shown = kept();
    let bound = Duration::from_secs(5);
    assert_eq!(reopened.live.host.throw_away(shown, bound), Ok(false));
    assert_eq!(kept().texts.len(), 1);
    reopened.end();
}

/// The new page was renamed elsewhere before Tine started: its text is kept,
/// and neither name is written.
#[test]
fn a_new_page_renamed_elsewhere_does_not_come_back() {
    let dir = attack::dead("newest-new-saved:none");
    let graph = dir.path().join("graph");
    fs::rename(graph.join(NEW_PAGE), graph.join("pages/Elsewhere.md")).unwrap();
    let reopened = again(dir);
    assert!(!reopened.live.root.join(NEW_PAGE).exists());
    assert_eq!(reopened.live.disk("pages/Elsewhere.md"), MINE);
    assert_eq!(reopened.kept(), [(NEW_PAGE.to_string(), MINE.to_string())]);
    reopened.end();
}

/// The recovery record of a page as an older Tine reads and writes it.
#[derive(serde::Serialize, serde::Deserialize)]
struct OlderRecord {
    page: String,
    wseq: u64,
    version: u64,
    base: Base,
    bytes: Text,
}

fn page_record(dir: &std::path::Path) -> std::path::PathBuf {
    let graphs = fs::read_dir(dir.join("app/drafts-v2")).unwrap();
    let graph = graphs.map(|e| e.unwrap().path()).next().unwrap();
    let mut records = fs::read_dir(graph).unwrap().map(|e| e.unwrap().path());
    records
        .find(|path| path.extension().is_some_and(|e| e == "draft"))
        .unwrap()
}

/// An older Tine reads the list and ignores the marks after it. What it then
/// writes itself has no mark: the text is offered, once as a question.
#[test]
fn an_older_tine_offers_a_record_and_the_next_one_still_does() {
    use sha2::{Digest, Sha256};
    let dir = attack::dead("newest-draft:none");
    let path = page_record(dir.path());
    let bytes = fs::read(&path).unwrap();
    let body = &bytes[9..bytes.len() - 32];
    let older: Vec<OlderRecord> = postcard::from_bytes(body).unwrap();
    assert_eq!(older[0].bytes.as_deref(), Some(MINE.as_bytes()));
    let mut again_by_it = bytes[..9].to_vec();
    again_by_it.extend(postcard::to_stdvec(&older).unwrap());
    let checksum = Sha256::digest(&again_by_it);
    again_by_it.extend_from_slice(&checksum);
    assert!(again_by_it.len() < bytes.len(), "the marks were there");
    fs::write(&path, again_by_it).unwrap();
    let reopened = again(dir);
    assert!(asked(&reopened, PAGE));
    assert!(reopened.finds(MINE));
    assert_eq!(reopened.live.disk(PAGE), BASE);
    reopened.end();
}

/// Another program changed a page that links to a renamed one before the
/// rename reached it. That page is asked about, and the host goes on
/// answering: its records wait for the user without being tried again.
#[test]
fn the_host_answers_while_a_page_a_rename_changes_is_in_conflict() {
    let live = Live::new(&[(OLD, "- old\n"), (REF, "- see [[Old]]\n")]);
    live.faults(Phase::PageTemp, 2);
    std::thread::scope(|scope| {
        scope.spawn(|| drop(rename(&live.host, &live.store)));
        until("the rename is admitted", || {
            (live.host.driver.shared)
                .with_state_for_tests(|state| state.progress.host.pages.contains_key(NEW))
        });
        fs::write(live.root.join(REF), "- theirs\n").unwrap();
        live.until_disk(NEW, "- old\n");
        std::thread::sleep(Duration::from_millis(1500));
        let answer = live
            .host
            .unsaved(live.host.session(), Duration::from_secs(5));
        let unsaved = answer.expect("the host still answers");
        assert!(unsaved.iter().any(|p| p.path == REF && p.conflict));
        assert_eq!(live.disk(REF), "- theirs\n");
    });
    live.host.stop();
}

/// A start that finds several lost pages, and finds them again after a kill
/// before their records went, keeps each text once.
#[test]
fn a_start_keeps_each_lost_text_once() {
    let app = tempfile::tempdir().unwrap();
    let kept = Kept::beside(&app.path().join("drafts-v2/graph"));
    let texts = |page: &str| (page.to_string(), MINE.as_bytes());
    kept.put_all(vec![texts(NEW_PAGE)]).unwrap();
    for _ in 0..2 {
        kept.put_all(vec![texts(NEW_PAGE), texts(NEW)]).unwrap();
        let pages: Vec<_> = kept.list().texts.into_iter().map(|t| t.page).collect();
        assert_eq!(pages, [NEW_PAGE, NEW]);
    }
}

/// A rename killed before its new page was saved is not made once the old
/// page is another file: the pages that link to it are not changed either.
#[test]
fn a_rename_that_is_not_made_changes_no_link() {
    let dir = attack::dead("rename:PageRename#0");
    let old = dir.path().join("graph").join(OLD);
    fs::remove_file(&old).unwrap();
    fs::write(&old, "- theirs\n").unwrap();
    let reopened = again(dir);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(reopened.live.disk(OLD), "- theirs\n");
    assert!(!reopened.live.root.join(NEW).exists());
    assert_eq!(reopened.live.disk(REF), "- see [[Old]]\n");
    assert!(asked(&reopened, REF));
    assert_eq!(reopened.kept(), [(NEW.to_string(), "- old\n".to_string())]);
    reopened.end();
}

/// The start asks; then the file holds the old text again, or is gone. What
/// it could not know it does not learn from that.
#[test]
fn a_question_of_the_start_is_not_answered_by_a_file_that_changes_again() {
    for gone in [false, true] {
        let dir = attack::dead("newest-draft:none");
        fs::write(dir.path().join("graph").join(PAGE), "- theirs\n").unwrap();
        let reopened = again(dir);
        assert!(asked(&reopened, PAGE));
        let page = reopened.live.root.join(PAGE);
        if gone {
            fs::remove_file(&page).unwrap();
            until("the text is kept", || !reopened.kept().is_empty());
            assert!(!page.exists());
        } else {
            fs::write(&page, BASE).unwrap();
            std::thread::sleep(Duration::from_millis(2500));
            assert_eq!(reopened.live.disk(PAGE), BASE);
            assert!(asked(&reopened, PAGE));
        }
        reopened.end();
    }
}

/// A second Tine without the folder's lock cannot know whether the first
/// holds a newer text than its record: it saves none by itself.
#[test]
fn a_tine_without_the_lock_does_not_save_a_record() {
    let dir = attack::dead("newest-draft:none");
    let unowned = DraftOwnership::Unowned;
    let live = Live::resume(dir, false, tine_store::WatchMode::Notify, unowned);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(live.disk(PAGE), BASE);
    live.host.stop();
}

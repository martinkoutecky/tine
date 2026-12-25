//! A typed text is always taken: while the kept texts' folder cannot be
//! written, by the running Tine. And an answer to the conflict box decides
//! only about the text it was given for.
use super::*;

const EARLY: &str = "- old file\n- k\n";
const OTHER: &str = "- another program\n";

/// (text, only in memory) of every kept text.
fn listed(live: &Live) -> Vec<(String, bool)> {
    let texts = live.host.kept().texts.into_iter();
    texts.map(|entry| (entry.text, entry.memory)).collect()
}

fn in_memory(texts: &[&str]) -> Vec<(String, bool)> {
    texts.iter().map(|text| (text.to_string(), true)).collect()
}

/// The host holds `MINE` unsaved, and its recovery record too.
fn holds_mine(live: &Live, key: &str) -> bool {
    let key = key.to_owned();
    live.host.driver.shared.with_state_for_tests(move |state| {
        let host = &state.progress.host;
        let recorded = (host.drafts.values().flatten())
            .any(|record| record.page == key && record.bytes.as_deref() == Some(MINE.as_bytes()));
        recorded && host.pages[&key].buf.as_deref() == Some(MINE.as_bytes())
    })
}

/// (text, only in memory) of every entry of `kept`.
fn held_or_kept(kept: &Kept) -> Vec<(Vec<u8>, bool)> {
    let texts = kept.list().texts.into_iter();
    texts.map(|kept| (kept.text, kept.memory)).collect()
}

fn submit(live: &Live, key: &str, text: &str, version: u64, over: Option<&DiskToken>) -> u64 {
    let id = live.submit(key, text, version, over).unwrap();
    let answer = live.answer(key, id).answer.unwrap();
    assert_eq!(answer.outcome, AnswerOutcome::Applied, "{text}");
    assert!(!answer.took, "{text}");
    answer.version
}

fn repair(live: &Live) {
    fs::remove_file(live.app().join("kept")).unwrap();
}

/// A dead Tine's text of `PAGE` is recovered, another program changed the
/// file, and nothing can be kept.
fn recovered_in_conflict() -> (Live, PageKey, MailPage) {
    let dir = attack::dead("newest-draft:none");
    fs::write(dir.path().join("graph").join(PAGE), OTHER).unwrap();
    fs::write(dir.path().join("app/kept"), b"in the way").unwrap();
    let live = attack::start(dir);
    let (key, page) = live.open(PAGE);
    assert!(page.conflict);
    (live, key, page)
}

/// A new page or a Favorites change (sent on no version), a key typed too
/// early, and a merge reviewed on a file that changed again: none replaces the
/// host's text nor its record, whatever is typed on from it.
#[test]
fn a_text_that_cannot_be_kept_replaces_nothing() {
    let (live, key, page) = recovered_in_conflict();
    submit(&live, &key, "- created\n", 0, None);
    let early = submit(&live, &key, EARLY, 0, None);
    submit(&live, &key, "- typed on\n", early, None);
    let gone = token("- the file at the review\n");
    let merged = submit(&live, &key, "- merged\n", page.version, Some(&gone));
    submit(&live, &key, "- merged, typed on\n", merged, None);
    live.host.save_now(live.host.session(), &[key.clone()]);
    std::thread::sleep(Duration::from_millis(1500));
    assert!(holds_mine(&live, &key));
    assert_eq!(live.disk(PAGE), OTHER);
    let mut texts = listed(&live);
    texts.sort();
    assert_eq!(
        texts,
        in_memory(&["- created\n", "- merged, typed on\n", "- typed on\n"])
    );
    live.host.stop();
}

/// The answer given for the text typed too early decides nothing about the
/// recovered one; after it both texts are there at the next start.
#[test]
fn an_answer_for_another_text_leaves_the_recovered_one() {
    for mine in [false, true] {
        let (live, key, page) = recovered_in_conflict();
        let early = submit(&live, &key, EARLY, 0, None);
        let mail = if mine {
            let id = (live.submit(&key, EARLY, early, Some(&token(OTHER)))).unwrap();
            live.answer(&key, id)
        } else {
            live.discard(&key, early)
        };
        assert!(!mail.answer.unwrap().took);
        let shown = mail.page.unwrap();
        assert_eq!((shown.version, shown.conflict), (page.version, true));
        assert!(holds_mine(&live, &key));
        assert_eq!(listed(&live), in_memory(&[EARLY]));
        repair(&live);
        until("the text is written", || {
            listed(&live) == [(EARLY.to_string(), false)]
        });
        live.host.stop();
        let reopened = again(live._dir);
        assert!(reopened.finds(MINE) && reopened.finds(EARLY), "{mine}");
        reopened.end();
    }
}

/// "Keep mine" for the text the host holds works while nothing can be kept.
#[test]
fn keep_mine_works_while_nothing_can_be_kept() {
    let (live, key, page) = recovered_in_conflict();
    let id = (live.submit(&key, MINE, page.version, Some(&token(OTHER)))).unwrap();
    assert!(live.answer(&key, id).answer.unwrap().took);
    live.until_disk(PAGE, MINE);
    live.host.stop();
}

/// A conflict in one window: one click, and nothing is left behind.
#[test]
fn a_plain_conflict_is_answered_at_once() {
    let live = Live::new(&[(PAGE, BASE)]);
    live.faults(Phase::PageTemp, 10_000);
    let (key, page) = live.open(PAGE);
    let id = live.submit(&key, MINE, page.version, None).unwrap();
    let version = live.answer(&key, id).answer.unwrap().version;
    assert!(live.external(&key, OTHER).conflict);
    let mail = live.discard(&key, version);
    assert_eq!(mail.answer.unwrap().outcome, AnswerOutcome::Applied);
    assert!(!mail.page.unwrap().conflict);
    assert_eq!(listed(&live), []);
    live.host.stop();
}

/// A text for a page the host let go is taken like any other.
#[test]
fn a_text_for_a_page_not_held_is_taken() {
    let live = Live::new(&[(PAGE, BASE)]);
    let (key, page) = live.open(PAGE);
    live.close(&key);
    until("the page is let go", || !live.held(&key));
    submit(&live, &key, MINE, page.version, None);
    assert_eq!(listed(&live), [(MINE.to_string(), false)]);
    assert_eq!(live.disk(PAGE), BASE);
    live.host.stop();
}

/// Without the graph's lock Tine leaves the texts it finds alone, but not
/// the ones typed in it.
#[test]
fn a_tine_without_the_lock_keeps_what_is_typed() {
    let live = Live::unowned(&[(PAGE, BASE)]);
    live.faults(Phase::PageTemp, 10_000);
    type_into(&live, PAGE, MINE);
    submit(&live, PAGE, EARLY, 0, None);
    assert_eq!(listed(&live), [(EARLY.to_string(), false)]);
    live.host.stop();
}

/// The host writes a text that waits by itself, under the name it has; a
/// reload of the window and a restart of the host, as a restore makes one,
/// lose nothing.
#[test]
fn a_text_in_memory_is_written_once_under_its_name() {
    let live = Live::new(&[(PAGE, BASE)]);
    live.cannot_keep();
    let (key, page) = live.open(PAGE);
    live.close(&key);
    until("the page is let go", || !live.held(&key));
    submit(&live, &key, MINE, page.version, None);
    let first = live.host.kept();
    live.host.window_reloaded();
    assert_eq!(live.host.kept(), first);
    // Sent again after the reload: the same text is held once.
    submit(&live, &key, MINE, page.version, None);
    assert_eq!(live.host.kept(), first);
    let Live { host, _dir, .. } = live;
    host.stop();
    let live = attack::start(_dir);
    assert_eq!(live.host.kept(), first);
    repair(&live);
    let entry = live.app().join("kept/test-graph");
    let entry = entry.join(format!("{}.kept", first.texts[0].id));
    until("the host writes it", || entry.is_file());
    until("it is on disk", || {
        listed(&live) == [(MINE.to_string(), false)]
    });
    live.host.stop();
}

/// Throw away works on a text in memory, and takes the older text it was
/// typed on from out of the folder with it.
#[cfg(unix)]
#[test]
fn a_text_in_memory_is_thrown_away_with_its_older_form() {
    use std::os::unix::fs::PermissionsExt;
    let app = tempfile::tempdir().unwrap();
    let kept = Kept::beside(&app.path().join("drafts-v2/graph"));
    let dir = app.path().join("kept/graph");
    let writable = |mode| fs::set_permissions(&dir, fs::Permissions::from_mode(mode)).unwrap();
    let texts = || held_or_kept(&kept);
    let id = kept.take(None, PAGE, b"older");
    assert_eq!(texts(), [(b"older".to_vec(), false)]);
    writable(0o500);
    assert_eq!(kept.take(Some(&id), PAGE, b"newer"), id);
    assert_eq!(texts(), [(b"newer".to_vec(), true)]);
    assert!(!kept.remove(&id, "older").unwrap(), "another text by now");
    assert!(kept.remove(&id, "newer").is_err());
    assert_eq!(texts(), [(b"newer".to_vec(), true)]);
    writable(0o700);
    assert!(kept.remove(&id, "newer").unwrap());
    assert_eq!(texts(), []);
    assert!(!dir.join(format!("{id}.kept")).exists());
}

/// Nor does throwing away need the folder when that never had the text.
#[test]
fn a_text_only_in_memory_is_thrown_away_without_the_folder() {
    let app = tempfile::tempdir().unwrap();
    let kept = Kept::beside(&app.path().join("drafts-v2/graph"));
    fs::write(app.path().join("kept"), b"in the way").unwrap();
    let id = kept.take(None, PAGE, b"typed");
    assert!(!kept.remove(&id, "another text").unwrap());
    assert!(kept.remove(&id, "typed").unwrap());
    assert_eq!(held_or_kept(&kept), []);
}

/// A start lets a record go only for a text on disk, also when this Tine
/// holds the same text already.
#[test]
fn a_text_in_memory_lets_no_record_go() {
    let app = tempfile::tempdir().unwrap();
    let kept = Kept::beside(&app.path().join("drafts-v2/graph"));
    fs::write(app.path().join("kept"), b"in the way").unwrap();
    let id = kept.take(None, PAGE, MINE.as_bytes());
    let texts = || vec![(PAGE.to_string(), MINE.as_bytes())];
    assert!(kept.put_all(texts()).is_err());
    fs::remove_file(app.path().join("kept")).unwrap();
    kept.put_all(texts()).unwrap();
    let list = kept.list().texts;
    assert_eq!(list.len(), 1, "one text, one entry");
    assert_eq!((&list[0].id, list[0].memory), (&id, false));
}

/// The kept texts follow their graph, also the ones not on disk yet.
#[test]
fn texts_in_memory_follow_their_graph() {
    let app = tempfile::tempdir().unwrap();
    let of = |graph: &str| Kept::beside(&app.path().join("drafts-v2").join(graph));
    fs::write(app.path().join("kept"), b"in the way").unwrap();
    let id = of("old").take(None, PAGE, MINE.as_bytes());
    let _ = crate::page_host::move_kept(app.path(), "old", "new");
    assert_eq!(of("old").list().texts, []);
    assert_eq!(of("new").list().texts[0].id, id);
}

pub(super) fn hold_and_die(live: &Live) {
    live.cannot_keep();
    live.faults(Phase::PageTemp, 10_000);
    type_into(live, PAGE, MINE);
    recorded(live, PAGE);
    submit(live, PAGE, EARLY, 0, None);
    assert_eq!(listed(live), in_memory(&[EARLY]));
}

/// Killed before the folder can be written, that text is gone, and nothing
/// else is.
#[test]
fn a_kill_loses_only_the_text_in_memory() {
    let dir = attack::dead("newest-held:none");
    fs::remove_file(dir.path().join("app/kept")).unwrap();
    let reopened = again(dir);
    assert!(reopened.finds(MINE));
    assert!(!reopened.finds(EARLY));
    assert!(reopened.kept().is_empty());
    reopened.end();
}

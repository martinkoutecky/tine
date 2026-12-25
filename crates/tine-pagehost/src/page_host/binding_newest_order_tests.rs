//! When a holder may let go of a text, and which pages wait for the new page
//! of a rename, after a kill and while Tine runs.
use super::*;
use tine_engine::{HostEffect, HostExpected};

/// Another Tine on the graph a dead one left (`dead_again`): its page saves
/// fail too, and it dies once the page at `page` has a record of its own.
pub(super) fn start_and_die(page: &str) {
    let from = std::path::PathBuf::from(std::env::var_os("TINE_CRASH_FROM").unwrap());
    let dir = tempfile::tempdir_in(std::env::var_os("TINE_HOST_FS_ROOT").unwrap()).unwrap();
    for part in ["graph", "app"] {
        fs::rename(from.join(part), dir.path().join(part)).unwrap();
    }
    let live = attack::start_failing(dir);
    recorded_alone(&live, page);
    std::process::abort();
}

/// `page`'s newest record is its own, not its rename's.
pub(super) fn recorded_alone(live: &Live, page: &str) {
    until("the page has a record of its own", || {
        live.host.driver.shared.with_state_for_tests(|state| {
            let host = &state.progress.host;
            let own = |(name, records): (&String, &Vec<drafts::Record>)| {
                name.starts_with("p-") && records.iter().any(|r| r.page == page)
            };
            host.worker.is_none() && host.drafts.iter().any(own)
        })
    });
}

fn dead_again(dir: tempfile::TempDir, case: &str) -> tempfile::TempDir {
    let scratch = tempfile::tempdir().unwrap();
    let status = Command::new(tine_store::test_binary::own_test_binary())
        .args(["--exact", WORKER])
        .env("TINE_CRASH_CASE", case)
        .env("TINE_CRASH_FROM", dir.path())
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

/// Nothing waits for an operation any more: no order, no record.
fn ended(live: &Live) {
    until("the operation is over", || {
        census(&live.host).0 == 0
            && live.host.driver.shared.with_state_for_tests(|state| {
                let host = &state.progress.host;
                let pages = [OLD, NEW, REF].map(PageKey::from);
                !host.order.touches(&BTreeSet::from(pages)) && host.live_ops.is_empty()
            })
    });
}

fn admitted(live: &Live) {
    until("the operation is admitted", || census(&live.host).0 == 1);
}

/// The new page of a cut-off rename has another program's file, and the old
/// page changed too: the links wait for the answer about the new page.
#[test]
fn no_link_is_rewritten_while_the_new_page_is_asked_about() {
    let dir = attack::dead("rename:PageRename#0");
    let graph = dir.path().join("graph");
    fs::write(graph.join(OLD), "- theirs\n").unwrap();
    fs::write(graph.join(NEW), "- unrelated\n").unwrap();
    let reopened = again(dir);
    let live = &reopened.live;
    std::thread::sleep(Duration::from_millis(1500));
    assert!(asked(&reopened, NEW));
    assert_eq!(live.disk(REF), "- see [[Old]]\n");
    // Leaving the graph names the page that holds the link's page up.
    let (linking, page) = live.open(REF);
    let needs = [(linking, page.version, None)];
    let bound = Duration::from_secs(5);
    let (left, _, by) = (live.host).wait_departure(live.host.session(), &needs, bound);
    assert_eq!((left, by), (PageOperation::Refused, vec![NEW.to_string()]));
    let (key, page) = live.open(NEW);
    let theirs = token("- unrelated\n");
    (live.submit(&key, "- old\n", page.version, Some(&theirs))).unwrap();
    live.until_disk(NEW, "- old\n");
    live.until_disk(REF, "- see [[New]]\n");
    assert_eq!(live.disk(OLD), "- theirs\n");
    ended(live);
    reopened.end();
}

/// The same after two kills: the link's page was recorded again in between,
/// by itself, while the new page still could not be saved.
#[test]
fn a_link_recorded_again_after_a_kill_still_waits_for_its_new_page() {
    for new in [None, Some("- unrelated\n")] {
        let dir = attack::dead("rename:PageRename#0");
        let dir = dead_again(dir, &format!("newest-again:{REF}"));
        let graph = dir.path().join("graph");
        fs::write(graph.join(OLD), "- theirs\n").unwrap();
        if let Some(new) = new {
            fs::write(graph.join(NEW), new).unwrap();
        }
        let mut reopened = again(dir);
        for _ in 0..2 {
            std::thread::sleep(Duration::from_millis(1500));
            assert_eq!(reopened.live.disk(REF), "- see [[Old]]\n", "{new:?}");
            assert_eq!(reopened.live.disk(OLD), "- theirs\n");
            assert!(reopened.finds("- old\n"), "{new:?}");
            assert_eq!(asked(&reopened, NEW), new.is_some());
            reopened.live.host.stop();
            reopened = again(reopened.live._dir);
        }
        reopened.end();
    }
}

/// A page whose link a running rename still has to save is deleted
/// elsewhere: its text is kept, and the rename is finished without it.
#[test]
fn a_rename_ends_without_a_linking_page_deleted_elsewhere() {
    let live = Live::new(&[(OLD, "- old\n"), (REF, "- see [[Old]]\n")]);
    live.faults(Phase::PageTemp, 10_000);
    std::thread::scope(|scope| {
        scope.spawn(|| drop(rename(&live.host, &live.store)));
        admitted(&live);
        fs::remove_file(live.root.join(REF)).unwrap();
        until("its text is kept", || !live.host.kept().texts.is_empty());
        clear_faults(&live);
        live.until_disk(NEW, "- old\n");
        until("the old page goes", || !live.root.join(OLD).exists());
        ended(&live);
    });
    let kept = live.host.kept().texts;
    assert_eq!(kept.len(), 1);
    assert_eq!((&*kept[0].page, &*kept[0].text), (REF, "- see [[New]]\n"));
    assert!(!live.root.join(REF).exists());
    live.host.stop();
}

/// The page others are merged into is deleted elsewhere before the merge is
/// saved: that also asks whether the merge goes on. Until then nothing of it
/// is written, and the answer frees its pages.
#[test]
fn a_merge_asks_when_its_page_is_deleted_elsewhere() {
    for mine in [false, true] {
        let merged = "- kept\n- old\n";
        let live = Live::new(&[
            (OLD, "- old\n"),
            (NEW, "- kept\n"),
            (REF, "- see [[Old]]\n"),
        ]);
        live.faults(Phase::PageTemp, 10_000);
        let bytes = |text: &str| Arc::<[u8]>::from(text.as_bytes());
        let effect = |page: &str, old: &str, new: Option<&str>| {
            let effect = new.map_or(HostEffect::Delete, |new| HostEffect::Write(bytes(new)));
            (PageId::from(page), effect, HostExpected::Bytes(bytes(old)))
        };
        let mut op = tine_engine::test_host_probes::host_op(
            vec![
                effect(OLD, "- old\n", None),
                effect(NEW, "- kept\n", Some(merged)),
                effect(REF, "- see [[Old]]\n", Some("- see [[New]]\n")),
            ],
            vec![EditKind::InsertBlocks],
            tine_engine::Input::Refuse,
        );
        op.moves = vec![(PageId::from(NEW), PageId::from(OLD))];
        std::thread::scope(|scope| {
            scope.spawn(|| drop(live.host.apply(op)));
            admitted(&live);
            fs::remove_file(live.root.join(NEW)).unwrap();
            until("the user is asked", || {
                let unsaved = live.host.draft_status().unsaved;
                unsaved.iter().any(|p| p.path == NEW && p.conflict)
            });
            clear_faults(&live);
            std::thread::sleep(Duration::from_millis(1500));
            assert_eq!(live.disk(OLD), "- old\n");
            assert_eq!(live.disk(REF), "- see [[Old]]\n");
            let (key, page) = live.open(NEW);
            if mine {
                let none = DiskToken::of(&None);
                (live.submit(&key, merged, page.version, Some(&none))).unwrap();
                live.until_disk(NEW, merged);
                until("the old page goes", || !live.root.join(OLD).exists());
            } else {
                live.use_disk(&key);
            }
            live.until_disk(REF, "- see [[New]]\n");
            ended(&live);
        });
        assert_eq!(live.root.join(NEW).exists(), mine);
        assert_eq!(live.root.join(OLD).exists(), !mine);
        live.host.stop();
    }
}

/// Text typed under the old name of a rename whose old page could not go
/// yet; that page is then deleted elsewhere. The text is kept, and the
/// rename has nothing left to wait for.
#[test]
fn a_start_ends_a_rename_whose_old_page_is_gone_with_newer_text() {
    let dir = attack::dead("newest-old-text:none");
    let old = dir.path().join("graph").join(OLD);
    fs::remove_file(&old).unwrap();
    let reopened = again(dir);
    assert_eq!(reopened.kept(), [(OLD.to_string(), MINE.to_string())]);
    ended(&reopened.live);
    assert!(!old.exists());
    assert_eq!(reopened.live.disk(NEW), "- old\n");
    reopened.end();
}

/// A merge reviewed on a file that changed again is no continuation of a
/// text typed before: both are kept.
#[test]
fn a_reviewed_text_replaces_no_kept_text() {
    let live = attack::start_failing(attack::dead("newest-draft:none"));
    let (key, held) = live.open(PAGE);
    let id = live.submit(&key, "- early\n", 0, None).unwrap();
    live.answer(PAGE, id);
    let changed = token("- the file at the review\n");
    let id = (live.submit(&key, "- merged\n", held.version, Some(&changed))).unwrap();
    live.answer(PAGE, id);
    // Nor is any other text sent without a version.
    let id = live.submit(&key, "- created\n", 0, None).unwrap();
    live.answer(PAGE, id);
    let mut texts: Vec<_> = (live.host.kept().texts.into_iter())
        .map(|kept| kept.text)
        .collect();
    texts.sort();
    assert_eq!(texts, ["- created\n", "- early\n", "- merged\n"]);
    live.host.stop();
}

/// A kept file found by a start may never have been synced: the folder and
/// the ones it stands in are, before the text's record goes.
#[test]
fn a_text_found_kept_is_made_durable_again() {
    use tine_files::directory_durability::take_synced_directories;
    let app = tempfile::tempdir().unwrap();
    let kept = Kept::beside(&app.path().join("drafts-v2/graph"));
    let texts = || vec![(PAGE.to_string(), MINE.as_bytes())];
    kept.put_all(texts()).unwrap();
    take_synced_directories();
    kept.put_all(texts()).unwrap();
    let synced = take_synced_directories();
    for dir in ["kept/graph", "kept", ""] {
        let dir = app.path().join(dir);
        assert!(
            synced.iter().any(|path| *path == dir),
            "{dir:?}: {synced:?}"
        );
    }
    assert_eq!(kept.list().texts.len(), 1);
}

/// The window opens a recovered page by itself to show its question. That
/// alone does not keep the user in the graph; an answer or a key does.
#[test]
fn a_recovered_page_nobody_touched_does_not_hold_a_departure() {
    let dir = attack::dead("newest-draft:none");
    fs::write(dir.path().join("graph").join(PAGE), THEIRS).unwrap();
    let live = attack::start(dir);
    let (key, page) = live.open(PAGE);
    assert!(page.conflict);
    until("its record is exact", || {
        let page = key.clone();
        let exact = move |state: &mut State<ProductionIo, SystemClock>| {
            let host = &state.progress.host;
            host.worker.is_none() && host.exact_copy(&page, &host.pages[&page])
        };
        live.host.driver.shared.with_state_for_tests(exact)
    });
    let leave = |version| {
        let needs = [(key.clone(), version, None)];
        let bound = Duration::from_secs(5);
        (live.host)
            .wait_departure(live.host.session(), &needs, bound)
            .0
    };
    assert_eq!(leave(page.version), PageOperation::Applied);
    let id = live.submit(&key, LATER, page.version, None).unwrap();
    let version = live.answer(&key, id).answer.unwrap().version;
    assert_eq!(leave(version), PageOperation::Refused);
    live.host.stop();
}

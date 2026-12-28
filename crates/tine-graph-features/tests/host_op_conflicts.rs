//! The Concord folds as host operations (host-only-writer P3 lane c, DESIGN
//! §3.1, §3.4): a sync copy's or a duplicate journal day's fold writes the
//! winner (and deletes a duplicate day's stray) as one `HostOp` planned
//! from the bytes it read, so a page that changed after the plan is never
//! overwritten, a sync copy (no page) is trashed only after the winner
//! applied, and a kill between the winner's write and the stray's deletion
//! completes at relaunch instead of leaving the stray to fold in twice.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use tine_names::PageId;
use tine_pagehost::conflicts;
use tine_pagehost::sync_diff::{DiffRow, RowKind};
use tine_pagehost::PageHost;
use tine_store::{FaultPoint, Store};

const CONFIG: &str = "{:journal/page-title-format \"EEEE, dd-MM-yyyy\"}\n";
const WINNER: &str = "pages/Foo.md";
const COPY: &str = "pages/Foo.sync-conflict-20260705-120000-ABCDEFG.md";
const KEEPER: &str = "journals/2026_06_26.md";
const STRAY: &str = "journals/Friday, 26-06-2026.md";
const COPY_TEXT: &str = "- shared\n- theirs\n";
const KEEPER_TEXT: &str = "- shared line\n- only in canonical\n";
const STRAY_TEXT: &str = "- shared line\n- only in stray\n";

fn graph(label: &str) -> PathBuf {
    let root = crate::test_support::fresh_dir(&format!("tine-host-op-conflicts-{label}-"));
    for dir in ["pages", "journals", "assets", "logseq"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    fs::write(root.join("logseq/config.edn"), CONFIG).unwrap();
    fs::write(root.join(WINNER), "- shared\n- mine\n").unwrap();
    fs::write(root.join(COPY), COPY_TEXT).unwrap();
    fs::write(root.join(KEEPER), KEEPER_TEXT).unwrap();
    fs::write(root.join(STRAY), STRAY_TEXT).unwrap();
    root
}

fn open(root: &Path) -> Arc<Store> {
    let store = Arc::new(Store::open(root, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    store
}

/// The graph's page and journal files (trash locations carry stamps).
fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    for area in ["pages", "journals"] {
        for entry in fs::read_dir(root.join(area)).unwrap() {
            let path = entry.unwrap().path();
            let rel = format!("{area}/{}", path.file_name().unwrap().to_string_lossy());
            out.insert(rel, fs::read(&path).unwrap());
        }
    }
    out
}

/// The texts of every file under `dir`, recursively.
fn trashed(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            out.extend(trashed(&path));
        } else if let Ok(text) = fs::read_to_string(&path) {
            out.push(text);
        }
    }
    out
}

fn keep_both(rows: &[DiffRow], out: &mut HashMap<String, String>) {
    for row in rows {
        if row.kind != RowKind::Unchanged {
            out.insert(row.id.clone(), "both".to_owned());
        }
        keep_both(&row.children, out);
    }
}

#[test]
fn a_copy_gone_before_apply_leaves_the_page_untouched() {
    let _integration_guard = crate::integration_lock();
    for rename in [false, true] {
        let root = graph("gone-before-apply");
        let app_data = tempfile::tempdir().unwrap();
        let store = open(&root);
        let host = PageHost::start_for_tests(&store, app_data.path()).unwrap();
        let review = Fold::SyncCopy.review(&store);
        fs::write(
            root.join(WINNER),
            "- many later edits to the current page\n",
        )
        .unwrap();
        let original = fs::read(root.join(WINNER)).unwrap();
        if rename {
            fs::rename(root.join(COPY), root.join("pages/Renamed.md")).unwrap();
        } else {
            fs::remove_file(root.join(COPY)).unwrap();
        }
        let error = Fold::SyncCopy.run(&store, &host, &review).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(error.to_string(), "the conflict copy is no longer on disk");
        assert_eq!(fs::read(root.join(WINNER)).unwrap(), original);
        if rename {
            assert_eq!(
                fs::read_to_string(root.join("pages/Renamed.md")).unwrap(),
                COPY_TEXT
            );
        }
        // A stale Discard is also a settled absence, never a failure toast.
        let gone = conflicts::trash_sync_conflict(&store, Some(&host), COPY).unwrap_err();
        assert!(gone.get_ref().unwrap().is::<conflicts::ConflictCopyGone>());
        drop(host);
        store.close();
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn sync_review_changes_and_scalar_properties_preserve_both_sources() {
    let _integration_guard = crate::integration_lock();
    for mutation in [
        "copy",
        "winner",
        "encoding",
        "missing-winner",
        "union",
        "theirs",
        "both",
    ] {
        let root = graph(mutation);
        let mine = "status:: local\n- shared\n- mine\n";
        let theirs = "status:: remote\n- shared\n- theirs\n";
        fs::write(root.join(WINNER), mine).unwrap();
        fs::write(root.join(COPY), theirs).unwrap();
        // Git tracking does not change the filesystem conflict's identity.
        assert!(Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status()
            .unwrap()
            .success());
        assert!(Command::new("git")
            .args(["add", "."])
            .current_dir(&root)
            .status()
            .unwrap()
            .success());
        let app_data = tempfile::tempdir().unwrap();
        let store = open(&root);
        let host = PageHost::start_for_tests(&store, app_data.path()).unwrap();
        let diff = conflicts::sync_conflict_diff(&store, WINNER, COPY, &[])
            .unwrap()
            .unwrap();
        let mut decisions = HashMap::new();
        keep_both(&diff.rows, &mut decisions);
        for decision in decisions.values_mut() {
            *decision = if mutation == "both" { "both" } else { "theirs" }.into();
        }
        match mutation {
            "copy" => {
                let replacement = root.join("pages/incoming.tmp");
                fs::write(&replacement, "- delivered replacement\n").unwrap();
                fs::rename(replacement, root.join(COPY)).unwrap();
            }
            "winner" => fs::write(root.join(WINNER), "- later page edits\n").unwrap(),
            "encoding" => fs::write(root.join(COPY), [0xff, 0xfe]).unwrap(),
            "missing-winner" => fs::remove_file(root.join(WINNER)).unwrap(),
            _ => {}
        }
        let before = tree(&root);
        let result = conflicts::resolve_sync_conflict(
            &store,
            &host,
            WINNER,
            COPY,
            &decisions,
            &diff.base_rev,
            &diff.conflict_rev,
            None,
            &[],
            if mutation == "union" {
                "union"
            } else {
                "theirs"
            },
        );
        if matches!(mutation, "theirs" | "both") {
            result.unwrap();
            let merged = fs::read_to_string(root.join(WINNER)).unwrap();
            assert!(merged.contains("status:: remote"), "{merged}");
            assert!(merged.contains("- theirs"), "{merged}");
            assert_eq!(merged.contains("- mine"), mutation == "both", "{merged}");
            assert!(!root.join(COPY).exists());
            let recovery = trashed(&root.join("logseq/.recycle"));
            assert!(
                recovery.contains(&theirs.to_owned()),
                "copy remains recoverable"
            );
        } else {
            let error = result.unwrap_err();
            match mutation {
                "union" => {
                    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
                    assert!(error.to_string().contains("status differs"), "{error}");
                }
                "encoding" => assert_eq!(error.kind(), std::io::ErrorKind::InvalidData),
                _ => assert_eq!(
                    error.kind(),
                    std::io::ErrorKind::AlreadyExists,
                    "{mutation}: {error}"
                ),
            }
            assert_eq!(
                tree(&root),
                before,
                "{mutation}: refusal must change neither source"
            );
        }
        drop(host);
        store.close();
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn a_unicode_sync_copy_resolves_and_bad_pairings_keep_the_files() {
    let _integration_guard = crate::integration_lock();
    let root = graph("unicode");
    let winner = "pages/日本語___Café %25.md";
    let copy = "pages/日本語___Café %25.sync-conflict-20261029-135112-MAGHY7C.md";
    fs::rename(root.join(WINNER), root.join(winner)).unwrap();
    fs::rename(root.join(COPY), root.join(copy)).unwrap();
    let app_data = tempfile::tempdir().unwrap();
    let store = open(&root);
    let host = PageHost::start_for_tests(&store, app_data.path()).unwrap();
    let diff = conflicts::sync_conflict_diff(&store, winner, copy, &[])
        .unwrap()
        .unwrap();
    let mut decisions = HashMap::new();
    keep_both(&diff.rows, &mut decisions);
    for bad in [
        winner,
        "pages/Other.sync-conflict-20261029-135112-MAGHY7C.md",
        "pages/../bad.md",
        "pages/bad\0.md",
    ] {
        let before = tree(&root);
        let error = conflicts::resolve_sync_conflict(
            &store,
            &host,
            winner,
            bad,
            &decisions,
            &diff.base_rev,
            &diff.conflict_rev,
            None,
            &[],
            "theirs",
        )
        .unwrap_err();
        assert_eq!(
            error.kind(),
            std::io::ErrorKind::InvalidInput,
            "{bad}: {error}"
        );
        assert_eq!(tree(&root), before);
    }
    conflicts::resolve_sync_conflict(
        &store,
        &host,
        winner,
        copy,
        &decisions,
        &diff.base_rev,
        &diff.conflict_rev,
        None,
        &[],
        "theirs",
    )
    .unwrap();
    assert!(!root.join(copy).exists());
    assert!(fs::read_to_string(root.join(winner))
        .unwrap()
        .contains("theirs"));
    drop(host);
    store.close();
    fs::remove_dir_all(root).unwrap();
}

#[derive(Clone, Copy, Debug)]
enum Fold {
    SyncCopy,
    DuplicateDay,
}

impl Fold {
    fn pair(self) -> (&'static str, &'static str) {
        match self {
            Fold::SyncCopy => (WINNER, COPY),
            Fold::DuplicateDay => (KEEPER, STRAY),
        }
    }

    /// The folded file's text, as `graph` writes it.
    fn other_text(self) -> &'static str {
        match self {
            Fold::SyncCopy => COPY_TEXT,
            Fold::DuplicateDay => STRAY_TEXT,
        }
    }

    /// The fold of the pair as reviewed now: keep both sides of every row.
    /// The winner's bytes after the fold keeps both sides of every row.
    fn folded(self) -> &'static str {
        match self {
            Fold::SyncCopy => "- shared\n- mine\n- theirs\n",
            Fold::DuplicateDay => "- shared line\n- only in canonical\n- only in stray\n",
        }
    }

    fn review(self, store: &Store) -> (HashMap<String, String>, String, String) {
        let (winner, other) = self.pair();
        let diff = match self {
            Fold::SyncCopy => conflicts::sync_conflict_diff(store, winner, other, &[]),
            Fold::DuplicateDay => conflicts::duplicate_journal_diff(store, winner, other),
        }
        .unwrap()
        .expect("the pair diffs");
        let mut decisions = HashMap::new();
        keep_both(&diff.rows, &mut decisions);
        (decisions, diff.base_rev, diff.conflict_rev)
    }

    fn run(
        self,
        store: &Store,
        host: &PageHost,
        (decisions, base, other): &(HashMap<String, String>, String, String),
    ) -> std::io::Result<()> {
        let (winner, copy) = self.pair();
        match self {
            Fold::SyncCopy => conflicts::resolve_sync_conflict(
                store,
                host,
                winner,
                copy,
                decisions,
                base,
                other,
                None,
                &[],
                "union",
            ),
            Fold::DuplicateDay => conflicts::resolve_duplicate_journal_day(
                store, host, winner, copy, decisions, base, other, "union",
            ),
        }
    }
}

/// A fold with a host writes the folded winner and removes the folded file
/// (pinned to the bytes the deleted no-host fold wrote, host-only-writer
/// S1), and the folded file's bytes stay
/// recoverable in graph trash.
#[test]
fn a_fold_with_a_host_writes_the_folded_graph() {
    let _integration_guard = crate::integration_lock();
    for fold in [Fold::SyncCopy, Fold::DuplicateDay] {
        let hosted = graph("hosted");
        let mut expected = tree(&hosted);
        let app_data = tempfile::tempdir().unwrap();
        let store = open(&hosted);
        let host = PageHost::start_for_tests(&store, app_data.path()).unwrap();
        let review = fold.review(&store);
        fold.run(&store, &host, &review).unwrap();
        drop(host);
        store.close();
        let (winner, other) = fold.pair();
        expected.remove(other);
        expected.insert(winner.to_owned(), fold.folded().as_bytes().to_vec());
        assert_eq!(tree(&hosted), expected, "{fold:?}: the folded graph");
        assert!(
            trashed(&hosted.join("logseq/.recycle")).contains(&fold.other_text().to_owned()),
            "{fold:?}: the folded file's bytes are not recoverable in trash"
        );
        let _ = fs::remove_dir_all(hosted);
    }
}

#[test]
fn a_duplicate_day_fold_attributes_unsaved_input_to_the_exact_case_twin() {
    let _integration_guard = crate::integration_lock();
    let root = tempfile::tempdir().unwrap();
    for dir in ["pages", "journals", "assets", "logseq"] {
        fs::create_dir(root.path().join(dir)).unwrap();
    }
    let first = "journals/2026_06_26.md";
    let second = "journals/2026_06_26.MD";
    fs::write(root.path().join(first), KEEPER_TEXT).unwrap();
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.path().join(second))
    {
        Ok(_) => fs::write(root.path().join(second), STRAY_TEXT).unwrap(),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            assert_eq!(
                fs::read(root.path().join(second)).unwrap(),
                KEEPER_TEXT.as_bytes()
            );
            return;
        }
        Err(error) => panic!("creating the second journal: {error}"),
    }
    for (index, label) in ["winner", "conflict copy"].into_iter().enumerate() {
        assert_unsaved_duplicate_day(root.path(), index, |path| PageId::from(path), label);
    }
}

#[cfg(unix)]
#[test]
fn a_duplicate_day_fold_attributes_unsaved_input_opened_through_an_alias() {
    let _integration_guard = crate::integration_lock();
    let root = graph("alias-refusal");
    std::os::unix::fs::symlink(".", root.join("journals/alias")).unwrap();
    assert_unsaved_duplicate_day(
        &root,
        1,
        |path| PageId::from(path.replacen("journals/", "journals/alias/", 1)),
        "conflict copy",
    );
    fs::remove_dir_all(root).unwrap();
}

/// A window opens `page` and types text the host holds unsaved: another
/// program changes the file under it, or, for a page with merge marks, it was
/// typed on no text the host knows. Returns the host's key for it.
fn hold_unsaved<M: serde::Serialize>(
    root: &Path,
    store: &Store,
    host: &PageHost,
    mail: &mpsc::Receiver<M>,
    page: &PageId,
) -> String {
    let window = serde_json::to_value(host.window_reloaded()).unwrap();
    let session = window["session"].as_u64().unwrap();
    let id = window["nextId"].as_u64().unwrap();
    let opened = host.open(session, id, page).unwrap();
    let opened = serde_json::to_value(opened).unwrap();
    let key = opened["key"].as_str().unwrap();
    let until = |right: &dyn Fn(&serde_json::Value) -> bool| loop {
        let mail = mail.recv_timeout(Duration::from_secs(10)).unwrap();
        let mail = serde_json::to_value(mail).unwrap();
        if right(&mail) {
            break mail;
        }
    };
    let answer = |id| until(&|mail| mail["answer"]["id"].as_u64() == Some(id));
    let version = |mail: &serde_json::Value| mail["page"]["version"].as_u64();
    let opened = version(&answer(id));
    host.shown(session, key, opened.unwrap(), true);
    let mut edited = store.page(page).unwrap().doc;
    edited.pre_block = Some("Unsaved input\n".into());
    // The save waits until the other program's text has stood still, so what
    // that program writes next meets text that is unsaved.
    let file = root.join(page.as_str());
    let text = fs::read_to_string(&file).unwrap();
    let typed_on = if text == MARKED_TEXT {
        0
    } else {
        fs::write(&file, text.clone() + "- outside\n").unwrap();
        version(&until(&|mail| version(mail) > opened)).unwrap()
    };
    let kinds = [tine_store::EditKind::SaveBlock];
    host.submit(session, id + 1, key, &edited, typed_on, None, &kinds)
        .unwrap();
    assert_eq!(answer(id + 1)["answer"]["took"], true);
    if typed_on > 0 {
        fs::write(&file, text).unwrap();
        until(&|mail| mail["page"]["conflict"] == true);
    }
    key.to_owned()
}

fn assert_unsaved_duplicate_day(
    root: &Path,
    blocked: usize,
    live_path: impl FnOnce(&str) -> PageId,
    label: &str,
) {
    let store = open(root);
    let app_data = tempfile::tempdir().unwrap();
    let (tx, rx) = mpsc::channel();
    let host = PageHost::start(
        &store,
        app_data.path(),
        "fold-unsaved",
        tine_pagehost::DraftOwnership::Owned,
        |_, _| {},
        move |mail| tx.send(mail).unwrap(),
    )
    .unwrap();
    let days = tine_pagehost::journals::journal_conflicts(&store).unwrap();
    let [keeper, stray] = days[0].files.as_slice() else {
        panic!("both files must claim one day: {days:?}");
    };
    assert!(keeper.canonical);
    let (keeper, stray) = (keeper.path.as_str(), stray.path.as_str());
    let originals = [keeper, stray].map(|path| fs::read(root.join(path)).unwrap());
    let diff = conflicts::duplicate_journal_diff(&store, keeper, stray)
        .unwrap()
        .unwrap();
    let mut decisions = HashMap::new();
    keep_both(&diff.rows, &mut decisions);

    let participant = PageId::from([keeper, stray][blocked]);
    let page = live_path(participant.as_str());
    let key = hold_unsaved(root, &store, &host, &rx, &participant);
    if page != participant {
        host.respell_for_tests(&key, &participant, &page);
        assert_eq!(host.read(&participant).unwrap().page, page);
    }
    let error = conflicts::resolve_duplicate_journal_day(
        &store,
        &host,
        keeper,
        stray,
        &decisions,
        &diff.base_rev,
        &diff.conflict_rev,
        "union",
    )
    .expect_err("the fold must refuse unsaved input");
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(error.to_string(), format!("{label} changed on disk"));
    assert!(host
        .read(&page)
        .unwrap()
        .bytes
        .unwrap()
        .starts_with(b"Unsaved input"));
    assert!(trashed(&root.join("logseq/.recycle")).is_empty());
    drop(host);
    store.close();
    let reloaded = open(root);
    for (path, bytes) in [keeper, stray].into_iter().zip(originals) {
        assert_eq!(
            reloaded.read(&PageId::from(path).file(), None).unwrap().0,
            bytes
        );
    }
    reloaded.close();
}

/// While a test pause holds the winner, the fold (with a host) starts and
/// waits; `change` then edits the graph on disk, as an external editor or a
/// sync service would after the review, and the pause is released.
/// The fold's result, and the graph after it.
fn fold_changed_meanwhile(
    fold: Fold,
    change: impl FnOnce(&Path),
) -> (std::io::Result<()>, PathBuf) {
    let root = graph("raced");
    let app_data = tempfile::tempdir().unwrap();
    let store = open(&root);
    let host = PageHost::start_for_tests(&store, app_data.path()).unwrap();
    let review = fold.review(&store);
    let held = host.pause_for_tests(&[PageId::from(fold.pair().0)]);
    let result = std::thread::scope(|scope| {
        let (done, finished) = mpsc::channel();
        let (store, host, review) = (&store, &host, &review);
        scope.spawn(move || {
            let _ = done.send(fold.run(store, host, review));
        });
        // The fold reads and plans now; it cannot apply while the winner
        // is held.
        std::thread::sleep(Duration::from_millis(300));
        change(&root);
        drop(held);
        finished
            .recv_timeout(Duration::from_secs(30))
            .expect("the fold finishes once the winner is released")
    });
    drop(host);
    store.close();
    (result, root)
}

/// The optimistic admission (DESIGN §3.1): a page that changed after the
/// fold read it is never overwritten; the fold replans, sees the change
/// against the review, and refuses as before, writing nothing.
#[test]
fn a_page_changed_after_the_plan_is_never_overwritten() {
    let _integration_guard = crate::integration_lock();
    for fold in [Fold::SyncCopy, Fold::DuplicateDay] {
        let (winner, other) = fold.pair();
        let (result, root) = fold_changed_meanwhile(fold, |root| {
            fs::write(root.join(winner), "- external edit\n").unwrap();
        });
        let error = result.expect_err("a fold over a changed winner refuses");
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists, "{error}");
        assert_eq!(error.to_string(), "winner changed on disk");
        assert_eq!(fs::read(root.join(winner)).unwrap(), b"- external edit\n");
        assert_eq!(
            fs::read_to_string(root.join(other)).unwrap(),
            fold.other_text()
        );
        let _ = fs::remove_dir_all(root);
    }
    // A duplicate day's stray is a page of the operation too.
    let (result, root) = fold_changed_meanwhile(Fold::DuplicateDay, |root| {
        fs::write(root.join(STRAY), "- stray edited\n").unwrap();
    });
    let error = result.expect_err("a fold over a changed stray refuses");
    assert_eq!(error.to_string(), "conflict copy changed on disk");
    assert_eq!(fs::read(root.join(KEEPER)).unwrap(), KEEPER_TEXT.as_bytes());
    assert_eq!(fs::read(root.join(STRAY)).unwrap(), b"- stray edited\n");
    let _ = fs::remove_dir_all(root);
}

/// A sync copy is no page, so it is trashed after the winner's operation
/// applied (DESIGN §3.4, post), guarded by the bytes the fold read: a copy
/// that changed after the review is never trashed, and the error says so.
#[test]
fn a_sync_copy_changed_after_the_plan_is_never_trashed() {
    let _integration_guard = crate::integration_lock();
    let (result, root) = fold_changed_meanwhile(Fold::SyncCopy, |root| {
        fs::write(root.join(COPY), "- theirs, delivered again\n").unwrap();
    });
    let error = result.expect_err("the changed copy is reported");
    // The winner's write completed: the error says so (P3 review #7).
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists, "{error}");
    assert_eq!(
        error.to_string(),
        "The merge was saved, but the conflict copy changed on disk and was kept"
    );
    assert_eq!(
        fs::read(root.join(COPY)).unwrap(),
        b"- theirs, delivered again\n"
    );
    // The winner took the copy the user reviewed (the operation applied
    // before the post step found the copy changed): the reported conflict
    // re-reviews the merged winner against the copy's new bytes.
    let winner = fs::read_to_string(root.join(WINNER)).unwrap();
    assert!(
        winner.contains("- mine") && winner.contains("- theirs\n"),
        "{winner:?}"
    );
    let _ = fs::remove_dir_all(root);
}

/// The child of `a_duplicate_day_fold_killed_before_the_strays_deletion_*`:
/// folds the day with a host and is killed after the keeper's write, just
/// before the stray's removal, whichever path does it (the host's trash
/// move, or the second step of a store transaction).
#[test]
fn crash_duplicate_day_fold_worker() {
    let _integration_guard = crate::integration_lock();
    let (Ok(root), Ok(app_data)) = (
        std::env::var("TINE_FOLD_CRASH_ROOT"),
        std::env::var("TINE_FOLD_CRASH_APP_DATA"),
    ) else {
        return;
    };
    use tine_pagehost::host_faults::{abort_before, Phase};
    let store = open(Path::new(&root));
    let review = Fold::DuplicateDay.review(&store);
    abort_before(Phase::TrashMove, 0);
    store.inject_fault(FaultPoint::AbortAfterStep(0));
    let host = PageHost::start_for_tests(&store, Path::new(&app_data)).unwrap();
    let result = Fold::DuplicateDay.run(&store, &host, &review);
    panic!("the fold was not killed before the stray's removal: {result:?}");
}

/// DESIGN §3.7 (CENSUS W6 crash): the keeper's write and the stray's
/// deletion are one operation draft, so a kill between them completes at
/// relaunch: the stray leaves the graph and is never left to fold in again.
#[test]
fn a_duplicate_day_fold_killed_before_the_strays_deletion_completes_at_relaunch() {
    let _integration_guard = crate::integration_lock();
    let root = graph("crash");
    let app_data = tempfile::tempdir().unwrap();
    let output = Command::new(tine_store::test_binary::own_test_binary())
        .args([
            "--exact",
            "host_op_conflicts::crash_duplicate_day_fold_worker",
            "--nocapture",
        ])
        .env("TINE_FOLD_CRASH_ROOT", &root)
        .env("TINE_FOLD_CRASH_APP_DATA", app_data.path())
        .output()
        .unwrap();
    assert!(
        !output.status.success(),
        "the child must be killed: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let folded = fs::read_to_string(root.join(KEEPER)).unwrap();
    assert!(folded.contains("only in stray"), "{folded:?}");
    assert!(
        root.join(STRAY).exists(),
        "killed before the stray's removal"
    );
    let store = open(&root);
    let host = PageHost::start_for_tests(&store, app_data.path()).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while root.join(STRAY).exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "the relaunch never removed the stray: a rerun would fold it in twice"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(fs::read_to_string(root.join(KEEPER)).unwrap(), folded);
    assert!(
        trashed(&root.join("logseq/.recycle")).contains(&STRAY_TEXT.to_owned()),
        "the stray's bytes are recoverable in trash"
    );
    drop(host);
    store.close();
    let _ = fs::remove_dir_all(root);
}

/// W7 needs no page fence: every name `trash_sync_conflict` accepts (a
/// Syncthing, Dropbox or Seafile conflict copy of a page or journal) is no
/// page by the store's definition, `Store::as_page`; and the copy is
/// trashed recoverably with a host.
#[test]
fn a_sync_copy_is_never_a_page() {
    let _integration_guard = crate::integration_lock();
    let root = graph("copies");
    let copies = [
        COPY,
        "pages/Foo (Martin's conflicted copy 2026-07-05).md",
        "pages/Foo (SFConflict martin@example.com 2026-07-05-12-00-00).md",
        "journals/2026_06_26.sync-conflict-20260705-120000-ABCDEFG.org",
    ];
    for copy in copies {
        fs::write(root.join(copy), "- a copy\n").unwrap();
    }
    let app_data = tempfile::tempdir().unwrap();
    let store = open(&root);
    let host = PageHost::start_for_tests(&store, app_data.path()).unwrap();
    for copy in copies {
        let (area, name) = copy.split_once('/').unwrap();
        let area = match area {
            "pages" => tine_store::Area::Pages,
            _ => tine_store::Area::Journals,
        };
        let file = store.file_id(area, name).unwrap();
        assert_eq!(store.as_page(&file), None, "{copy} is a page");
        conflicts::trash_sync_conflict(&store, Some(&host), copy).unwrap();
        assert!(!root.join(copy).exists(), "{copy} was not trashed");
    }
    // A page is not a sync copy: refused, untouched.
    assert!(conflicts::trash_sync_conflict(&store, Some(&host), WINNER).is_err());
    assert!(root.join(WINNER).exists());
    drop(host);
    store.close();
    let _ = fs::remove_dir_all(root);
}

const MARKED: &str = "pages/Marked.md";
const MARKED_TEXT: &str = "- before\n<<<<<<< ours\n- mine\n=======\n- theirs\n>>>>>>> theirs\n";

/// The review of `MARKED` now: keep both sides of every changed row.
fn marker_review(store: &Store) -> (HashMap<String, String>, String) {
    let diff = conflicts::vcs_marker_conflict_diff(store, MARKED)
        .unwrap()
        .expect("markers");
    let mut decisions = HashMap::new();
    keep_both(&diff.diff.rows, &mut decisions);
    (decisions, diff.diff.base_rev)
}

fn resolve_markers(
    store: &Store,
    host: &PageHost,
    (decisions, base): &(HashMap<String, String>, String),
) -> std::io::Result<()> {
    conflicts::resolve_vcs_marker_conflict(store, host, MARKED, decisions, base, "union")
}

/// W8 (P3 combine): a marker resolution with a host writes the resolved
/// page (pinned to the bytes the deleted no-host resolution wrote,
/// host-only-writer S1), and the marker bytes are in
/// conflict trash, staged before the operation (DESIGN §3.4 pre).
#[test]
fn a_marker_resolution_with_a_host_writes_the_resolved_page() {
    let _integration_guard = crate::integration_lock();
    let hosted = graph("markers-hosted");
    fs::write(hosted.join(MARKED), MARKED_TEXT).unwrap();
    let mut expected = tree(&hosted);
    let app_data = tempfile::tempdir().unwrap();
    let store = open(&hosted);
    let host = PageHost::start_for_tests(&store, app_data.path()).unwrap();
    let review = marker_review(&store);
    resolve_markers(&store, &host, &review).unwrap();
    drop(host);
    store.close();
    expected.insert(MARKED.to_owned(), b"- before\n- mine\n- theirs\n".to_vec());
    assert_eq!(tree(&hosted), expected, "the resolved graph");
    assert_eq!(
        trashed(&hosted.join("logseq/.recycle")),
        vec![MARKED_TEXT.to_owned()],
        "the marker bytes are not recoverable in conflict trash"
    );
    let _ = fs::remove_dir_all(hosted);
}

/// A marker resolution refuses while the page has unsaved typed text: the
/// marked file stays as it was and the host keeps the text.
#[test]
fn a_marker_resolution_refuses_unsaved_input() {
    let _integration_guard = crate::integration_lock();
    let root = graph("markers-unsaved");
    fs::write(root.join(MARKED), MARKED_TEXT).unwrap();
    let before = tree(&root);
    let app_data = tempfile::tempdir().unwrap();
    let store = open(&root);
    let (tx, rx) = mpsc::channel();
    let host = PageHost::start(
        &store,
        app_data.path(),
        "markers-unsaved",
        tine_pagehost::DraftOwnership::Owned,
        |_, _| {},
        move |mail| drop(tx.send(mail)),
    )
    .unwrap();
    let review = marker_review(&store);
    let page = PageId::from(MARKED);
    hold_unsaved(&root, &store, &host, &rx, &page);
    let error = resolve_markers(&store, &host, &review)
        .expect_err("the resolution must refuse unsaved input");
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(error.to_string(), "file changed on disk");
    let held = host.read(&page).unwrap().bytes.unwrap();
    assert!(held.starts_with(b"Unsaved input"));
    drop(host);
    store.close();
    assert_eq!(tree(&root), before, "no file changed");
    let _ = fs::remove_dir_all(root);
}

/// After a failed or killed resolution the resolved input reaches the page at
/// relaunch; the marker bytes stay in conflict trash either way.
fn resolution_survives_relaunch(root: &Path, app_data: &Path) {
    const RESOLVED: &[u8] = b"- before\n- mine\n- theirs\n";
    let store = open(root);
    let host = PageHost::start_for_tests(&store, app_data).unwrap();
    let page = PageId::from(MARKED);
    let session = serde_json::to_value(host.window_reloaded()).unwrap()["session"]
        .as_u64()
        .unwrap();
    host.open(session, 1, &page).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while host.read(&page).unwrap().bytes.as_deref() != Some(RESOLVED) {
        assert!(
            std::time::Instant::now() < deadline,
            "the resolved input was lost"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        trashed(&root.join("logseq/.recycle")),
        vec![MARKED_TEXT.to_owned()],
        "the marker bytes are not recoverable in conflict trash"
    );
    drop(host);
    store.close();
}

/// A host operation promises no rollback: where a resolution's publication
/// fails, the marker bytes stay live and in conflict trash, the resolved input
/// is retained, and it reaches the page at relaunch.
#[test]
fn a_resolution_whose_write_fails_keeps_both_the_markers_and_the_resolved_input() {
    let _integration_guard = crate::integration_lock();
    use tine_pagehost::host_faults::{fail, Phase};
    let root = graph("markers-failed");
    fs::write(root.join(MARKED), MARKED_TEXT).unwrap();
    let app_data = tempfile::tempdir().unwrap();
    let store = open(&root);
    fail(Phase::PageRename, std::io::ErrorKind::Other, 10_000);
    let host = PageHost::start_for_tests(&store, app_data.path()).unwrap();
    let review = marker_review(&store);
    assert!(resolve_markers(&store, &host, &review).is_err());
    assert_eq!(fs::read_to_string(root.join(MARKED)).unwrap(), MARKED_TEXT);
    assert_eq!(
        trashed(&root.join("logseq/.recycle")),
        vec![MARKED_TEXT.to_owned()],
    );
    drop(host);
    store.close();
    resolution_survives_relaunch(&root, app_data.path());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn crash_marker_resolution_worker() {
    let _integration_guard = crate::integration_lock();
    let (Ok(root), Ok(app_data), Ok(boundary)) = (
        std::env::var("TINE_MARKER_CRASH_ROOT"),
        std::env::var("TINE_MARKER_CRASH_APP_DATA"),
        std::env::var("TINE_MARKER_CRASH_BOUNDARY"),
    ) else {
        return;
    };
    use tine_pagehost::host_faults::{abort_before, Phase};
    let store = open(Path::new(&root));
    let review = marker_review(&store);
    match boundary.as_str() {
        "stage" => store.inject_fault(FaultPoint::AbortAfterMarkerStage),
        "before-rename" => abort_before(Phase::PageRename, 0),
        _ => abort_before(Phase::PageSync, 0),
    }
    let host = PageHost::start_for_tests(&store, Path::new(&app_data)).unwrap();
    let result = resolve_markers(&store, &host, &review);
    panic!("the marker resolution did not abort at {boundary}: {result:?}");
}

/// A kill once the marker copy is durable, before the page's replacement and
/// after it: the page is the old or the new state, the pre-resolution bytes
/// are in trash either way, and an admitted resolution completes at relaunch.
#[test]
fn a_crash_during_resolution_never_loses_a_side() {
    let _integration_guard = crate::integration_lock();
    for (boundary, live) in [
        ("stage", MARKED_TEXT),
        ("before-rename", MARKED_TEXT),
        ("after-rename", "- before\n- mine\n- theirs\n"),
    ] {
        let root = graph("markers-crash");
        fs::write(root.join(MARKED), MARKED_TEXT).unwrap();
        let app_data = tempfile::tempdir().unwrap();
        let output = Command::new(tine_store::test_binary::own_test_binary())
            .args([
                "--exact",
                "host_op_conflicts::crash_marker_resolution_worker",
                "--nocapture",
            ])
            .env("TINE_MARKER_CRASH_ROOT", &root)
            .env("TINE_MARKER_CRASH_APP_DATA", app_data.path())
            .env("TINE_MARKER_CRASH_BOUNDARY", boundary)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            !output.status.success() && !stdout.contains("did not abort"),
            "the child must be killed at {boundary}: {stdout}"
        );
        assert_eq!(
            fs::read_to_string(root.join(MARKED)).unwrap(),
            live,
            "{boundary}"
        );
        assert_eq!(
            trashed(&root.join("logseq/.recycle")),
            vec![MARKED_TEXT.to_owned()],
            "{boundary}: the pre-resolution bytes are recoverable"
        );
        if boundary != "stage" {
            resolution_survives_relaunch(&root, app_data.path());
        }
        let _ = fs::remove_dir_all(root);
    }
}

/// W8: a marker page edited after the resolution planned is never
/// overwritten. The operation is refused as changed on disk; the staged copy
/// of the reviewed bytes stays in trash (DESIGN §3.4: harmless).
#[test]
fn a_marker_page_changed_after_the_plan_is_never_overwritten() {
    let _integration_guard = crate::integration_lock();
    let root = graph("markers-raced");
    fs::write(root.join(MARKED), MARKED_TEXT).unwrap();
    let app_data = tempfile::tempdir().unwrap();
    let store = open(&root);
    let host = PageHost::start_for_tests(&store, app_data.path()).unwrap();
    let review = marker_review(&store);
    let held = host.pause_for_tests(&[PageId::from(MARKED)]);
    let result = std::thread::scope(|scope| {
        let (done, finished) = mpsc::channel();
        let (store, host, review) = (&store, &host, &review);
        scope.spawn(move || {
            let _ = done.send(resolve_markers(store, host, review));
        });
        // The resolution reads, stages and plans now; it cannot apply while
        // the page is held.
        std::thread::sleep(Duration::from_millis(300));
        fs::write(root.join(MARKED), "- resolved by hand\n").unwrap();
        drop(held);
        finished
            .recv_timeout(Duration::from_secs(30))
            .expect("the resolution finishes once the page is released")
    });
    drop(host);
    store.close();
    let error = result.expect_err("a resolution over a changed page refuses");
    assert_eq!(error.to_string(), "file changed on disk");
    assert_eq!(
        fs::read(root.join(MARKED)).unwrap(),
        b"- resolved by hand\n"
    );
    assert_eq!(
        trashed(&root.join("logseq/.recycle")),
        vec![MARKED_TEXT.to_owned()]
    );
    let _ = fs::remove_dir_all(root);
}

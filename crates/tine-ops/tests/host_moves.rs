//! host-only-writer P3a: the two moves with bytes unchanged, the stray
//! rescue (`rename_file_to_page`, census W2) and the journal filename
//! migration (`migrate_journal_filenames`, W9), are host operations
//! (DESIGN §3.1). The move is planned from the source's bytes with no
//! fence; a source edited between the plan and the host's admission is
//! never moved as the planned bytes: the operation refuses `Changed`, and
//! the writer replans and moves the edited bytes. A target that appeared
//! since the plan is never overwritten.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use tine_names::PageId;
use tine_ops::journals;
use tine_ops::pages;
use tine_pagehost::PageHost;
use tine_store::Store;

const CONFIG: &str = "{:file/name-format :triple-lowbar}\n";

struct Hosted {
    _dir: tempfile::TempDir,
    root: PathBuf,
    store: Arc<Store>,
    host: PageHost,
}

fn hosted(files: &[(&str, &str)]) -> Hosted {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("graph");
    for sub in ["pages", "journals", "logseq"] {
        fs::create_dir_all(root.join(sub)).unwrap();
    }
    fs::write(root.join("logseq/config.edn"), CONFIG).unwrap();
    for (rel, text) in files {
        fs::write(root.join(rel), text).unwrap();
    }
    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let host = PageHost::start_for_tests(&store, &dir.path().join("app")).unwrap();
    Hosted {
        _dir: dir,
        root,
        store,
        host,
    }
}

/// The text files under `area`, by name.
fn files(root: &Path, area: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = fs::read_dir(root.join(area))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, fs::read_to_string(&path).unwrap())
        })
        .collect();
    out.sort();
    out
}

/// Run `write` while another test pause holds `held`: the writer plans
/// from `held`'s current bytes and waits at the host's admission. Then an
/// external editor rewrites `held` to `edited`, and the pause ends.
/// The writer's result.
fn edited_between_plan_and_admission(
    f: &Hosted,
    held: &str,
    edited: &str,
    write: impl Fn(&Store, &PageHost) -> io::Result<()> + Sync,
) -> io::Result<()> {
    let reservation = f.host.pause_for_tests(&[PageId::from(held)]);
    std::thread::scope(|scope| {
        let (done, finished) = mpsc::channel();
        let (store, host, write) = (&*f.store, &f.host, &write);
        scope.spawn(move || {
            let _ = done.send(write(store, host));
        });
        assert!(
            finished.recv_timeout(Duration::from_millis(500)).is_err(),
            "the writer finished while another test pause holds {held}"
        );
        fs::write(f.root.join(held), edited).unwrap();
        drop(reservation);
        finished
            .recv_timeout(Duration::from_secs(30))
            .expect("the writer finishes once the page is released")
    })
}

#[test]
fn a_rescue_with_a_host_moves_the_file_unchanged() {
    let _integration_guard = crate::integration_lock();
    let f = hosted(&[
        ("journals/Loose.md", "- loose\n"),
        ("pages/Taken.md", "- taken\n"),
    ]);
    pages::rename_file_to_page(&f.store, &f.host, "journals/Loose.md", "Rescued").unwrap();
    assert_eq!(
        files(&f.root, "pages"),
        [
            ("Rescued.md".to_owned(), "- loose\n".to_owned()),
            ("Taken.md".to_owned(), "- taken\n".to_owned()),
        ]
    );
    assert!(files(&f.root, "journals").is_empty());
    // A name another page owns refuses and moves nothing.
    fs::write(f.root.join("journals/Other.md"), "- other\n").unwrap();
    f.store.refresh(tine_store::Depth::Stamps).unwrap();
    let refused =
        pages::rename_file_to_page(&f.store, &f.host, "journals/Other.md", "Taken").unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists, "{refused}");
    assert_eq!(
        fs::read_to_string(f.root.join("pages/Taken.md")).unwrap(),
        "- taken\n"
    );
    assert_eq!(
        fs::read_to_string(f.root.join("journals/Other.md")).unwrap(),
        "- other\n"
    );
}

/// A sync-conflict source is not a page. Its destination still belongs to
/// the host, including the host's publication and edit-kind delivery.
#[test]
fn a_non_page_rescue_is_published_by_the_host() {
    let _integration_guard = crate::integration_lock();
    let src = "pages/A.sync-conflict-20261012-000000-DEVICE.md";
    let f = hosted(&[(src, "- rescued copy\n")]);
    assert!(f
        .store
        .as_page(&tine_names::FileId::from(src.to_owned()))
        .is_none());
    drop(f.host);
    let (sent, received) = mpsc::channel();
    let host = PageHost::start(
        &f.store,
        &f._dir.path().join("app"),
        "test-graph",
        tine_pagehost::DraftOwnership::Owned,
        move |page, kinds| {
            sent.send((page.to_owned(), kinds.to_vec())).unwrap();
        },
        |_| {},
    )
    .unwrap();
    pages::rename_file_to_page(&f.store, &host, src, "Rescued").unwrap();
    let (page, kinds) = received
        .recv_timeout(Duration::from_secs(2))
        .expect("the destination must publish through the host");
    assert_eq!(page, "pages/Rescued.md");
    assert!(kinds.contains(&tine_store::EditKind::RenamePage));
    assert!(!f.root.join(src).exists());
    assert_eq!(
        fs::read_to_string(f.root.join("pages/Rescued.md")).unwrap(),
        "- rescued copy\n"
    );
}

/// A copy an interrupted save left for a page that is gone, or for a day
/// with no journal file, can be kept: as that page, or beside the day.
#[test]
fn a_kept_copy_of_a_missing_page_becomes_a_page() {
    let _integration_guard = crate::integration_lock();
    let page = "pages/Bar (Tine conflicted copy 2026-12-23 10-00-00).md";
    let day = "journals/2026_12_23 (Tine conflicted copy 2026-12-23 10-00-00).md";
    let f = hosted(&[(page, "- typed\n"), (day, "- a day\n")]);
    pages::rename_file_to_page(&f.store, &f.host, page, "Bar").unwrap();
    let name = "Dec 23rd, 2026 (kept copy)";
    pages::rename_file_to_page(&f.store, &f.host, day, name).unwrap();
    assert_eq!(
        files(&f.root, "pages"),
        [
            ("Bar.md".to_owned(), "- typed\n".to_owned()),
            (format!("{name}.md"), "- a day\n".to_owned()),
        ]
    );
    assert!(files(&f.root, "journals").is_empty());
}

/// A copy's title names its page, whatever its file is called: it is listed
/// under that name, and kept under another one its title follows, so it never
/// becomes a second file of a page that exists.
#[test]
fn a_kept_copy_with_a_title_is_the_page_it_is_kept_as() {
    let _integration_guard = crate::integration_lock();
    let taken = "pages/Notes (Tine conflicted copy 2026-12-23 10-00-00).md";
    let free = "pages/Other (Tine conflicted copy 2026-12-23 10-00-00).md";
    let f = hosted(&[
        ("pages/Project.md", "- the project\n"),
        (taken, "title:: Project\ntags:: a\n\n- typed [[Project]]\n"),
        (free, "title:: Custom\n\n- other\n"),
    ]);
    let listed = tine_pagehost::conflicts::list_sync_conflicts(&f.store).unwrap();
    let names: Vec<_> = listed.iter().map(|copy| copy.base_name.as_str()).collect();
    assert_eq!(names, ["Custom", "Project"]);
    let refused = pages::rename_file_to_page(&f.store, &f.host, taken, "Project").unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists, "{refused}");
    pages::rename_file_to_page(&f.store, &f.host, taken, "Project (kept copy)").unwrap();
    pages::rename_file_to_page(&f.store, &f.host, free, "Custom").unwrap();
    assert_eq!(
        files(&f.root, "pages"),
        [
            ("Custom.md", "title:: Custom\n\n- other\n"),
            (
                "Project (kept copy).md",
                "title:: Project (kept copy)\ntags:: a\n\n- typed [[Project]]\n"
            ),
            ("Project.md", "- the project\n"),
        ]
        .map(|(name, text)| (name.to_owned(), text.to_owned()))
    );
    assert!(f.host.quiesce_for_tests(Duration::from_secs(10)));
    for name in ["Project", "Project (kept copy)", "Custom"] {
        let graph = f.store.whole_graph().unwrap();
        let files = graph
            .names()
            .resolve(&tine_names::persisted(name, tine_names::PageKind::Page));
        assert_eq!(files.all_claimants().len(), 1, "{name}");
    }
}

#[test]
fn a_non_page_rescue_preserves_invalid_utf8() {
    let _integration_guard = crate::integration_lock();
    let src = "pages/A.sync-conflict-20261012-000000-DEVICE.md";
    let bytes = b"- imported \xff\n";
    let f = hosted(&[]);
    fs::write(f.root.join(src), bytes).unwrap();
    f.store.refresh(tine_store::Depth::Bytes).unwrap();
    assert!(f
        .store
        .as_page(&tine_names::FileId::from(src.to_owned()))
        .is_none());
    pages::rename_file_to_page(&f.store, &f.host, src, "Rescued").unwrap();
    assert_eq!(fs::read(f.root.join("pages/Rescued.md")).unwrap(), bytes);
    assert!(!f.root.join(src).exists());
}

/// R6: rescue preserves imported bytes even when their source exceeds the
/// page parser's depth limit. Ordinary page creation still refuses this input.
#[test]
fn a_non_page_rescue_preserves_excessive_depth_bytes() {
    let _guard = crate::integration_lock();
    let f = hosted(&[]);
    let source = "pages/Deep.sync-conflict-20261012-000000-DEVICE.md";
    let hostile = format!("- {}x{}\n", "[".repeat(513), "]".repeat(513));
    fs::write(f.root.join(source), hostile.as_bytes()).unwrap();
    f.store.refresh(tine_store::Depth::Bytes).unwrap();
    pages::rename_file_to_page(&f.store, &f.host, source, "Deep").unwrap();
    assert!(!f.root.join(source).exists());
    assert_eq!(
        fs::read(f.root.join("pages/Deep.md")).unwrap(),
        hostile.as_bytes()
    );
    assert!(f.host.quiesce_for_tests(Duration::from_secs(10)));
    let live = f.store.whole_graph().unwrap().unreadable_files().to_vec();
    assert!(live.iter().any(|(id, _)| id.as_str() == "pages/Deep.md"));
}

#[test]
fn a_rescue_planned_before_an_external_edit_moves_the_edited_bytes() {
    let _integration_guard = crate::integration_lock();
    let f = hosted(&[("journals/Loose.md", "- planned\n")]);
    edited_between_plan_and_admission(&f, "journals/Loose.md", "- edited\n", |store, host| {
        pages::rename_file_to_page(store, host, "journals/Loose.md", "Rescued")
    })
    .unwrap();
    assert_eq!(
        files(&f.root, "pages"),
        [("Rescued.md".to_owned(), "- edited\n".to_owned())],
        "the rescue moved bytes the source no longer held"
    );
    assert!(files(&f.root, "journals").is_empty());
}

#[test]
fn a_journal_migration_with_a_host_moves_each_file_unchanged() {
    let _integration_guard = crate::integration_lock();
    let f = hosted(&[
        ("journals/Jun 19th, 2026.md", "- a\n"),
        ("journals/Jun 21st, 2026.md", "- b\n"),
    ]);
    let listed = journals::journal_filename_migrations(&f.store).unwrap();
    assert_eq!(listed.len(), 2, "{listed:?}");
    let result = journals::migrate_journal_filenames(&f.store, &f.host, &listed).unwrap();
    assert_eq!(
        (result.migrated, result.skipped.len()),
        (2, 0),
        "{result:?}"
    );
    assert_eq!(
        files(&f.root, "journals"),
        [
            ("2026_06_19.md".to_owned(), "- a\n".to_owned()),
            ("2026_06_21.md".to_owned(), "- b\n".to_owned()),
        ]
    );
}

#[test]
fn a_journal_migration_planned_before_an_external_edit_moves_the_edited_bytes() {
    let _integration_guard = crate::integration_lock();
    let f = hosted(&[("journals/Jun 19th, 2026.md", "- planned\n")]);
    let listed = journals::journal_filename_migrations(&f.store).unwrap();
    edited_between_plan_and_admission(
        &f,
        "journals/Jun 19th, 2026.md",
        "- edited\n",
        |store, host| {
            let result = journals::migrate_journal_filenames(store, host, &listed)?;
            assert_eq!(result.migrated, 1, "{:?}", result.skipped);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(
        files(&f.root, "journals"),
        [("2026_06_19.md".to_owned(), "- edited\n".to_owned())],
        "the migration moved bytes the source no longer held"
    );
}

/// A sync service delivers the target after the listing: the proposal is
/// skipped, and neither file changes.
#[test]
fn a_journal_target_that_appears_after_the_listing_is_never_overwritten() {
    let _integration_guard = crate::integration_lock();
    let f = hosted(&[("journals/Jun 19th, 2026.md", "- mine\n")]);
    let listed = journals::journal_filename_migrations(&f.store).unwrap();
    assert_eq!(listed.len(), 1, "{listed:?}");
    fs::write(f.root.join("journals/2026_06_19.md"), "- delivered\n").unwrap();
    let result = journals::migrate_journal_filenames(&f.store, &f.host, &listed).unwrap();
    assert_eq!(result.migrated, 0);
    let skipped: Vec<&str> = result.skipped.iter().map(|s| s.file.as_str()).collect();
    assert_eq!(skipped, ["Jun 19th, 2026.md"], "{result:?}");
    assert_eq!(
        files(&f.root, "journals"),
        [
            ("2026_06_19.md".to_owned(), "- delivered\n".to_owned()),
            ("Jun 19th, 2026.md".to_owned(), "- mine\n".to_owned()),
        ]
    );
}

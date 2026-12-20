//! Tests of `transaction::move_file::spelling_tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
use std::fs;
use std::path::Path;
use tine_names::{FileId, PageId};

/// The case-move staging directory (`transaction::move_file::CASE_MOVE_DIR`,
/// private to the store).
const CASE_MOVE_DIR: &str = "logseq/.tine-respell";

fn launched(files: &[(&str, &str)]) -> (tempfile::TempDir, std::sync::Arc<tine_store::Store>) {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let store = std::sync::Arc::new(
        tine_store::Store::open(dir.path(), Default::default())
            .unwrap()
            .0,
    );
    // Establish the pre-recovery snapshot before launch moves the entry.
    // Recovery must publish into that view; racing initial loading made
    // snapshot_knows depend on whether the first snapshot existed yet.
    store.whole_graph().unwrap();
    let app_data = tempfile::tempdir().unwrap();
    let host = tine_pagehost::PageHost::start_for_tests(&store, app_data.path()).unwrap();
    drop(host);
    (dir, store)
}

fn listed(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// GS1: a process stopped between the two halves left the page at its
/// temporary entry; the next host launch finishes the move and indexes it.
#[test]
fn a_launch_finishes_a_case_move_left_at_its_temporary_entry() {
    let _integration = crate::integration_lock();
    let (dir, store) = launched(&[
        ("pages/Ref.md", "- [[Old]]\n"),
        ("logseq/.tine-respell/pages/Old.md", "- body\n"),
    ]);
    assert_eq!(listed(&dir.path().join("pages")), ["Old.md", "Ref.md"]);
    assert_eq!(
        fs::read(dir.path().join("pages/Old.md")).unwrap(),
        b"- body\n"
    );
    assert!(!dir.path().join("logseq/.tine-respell").exists());
    // The move published before the first complete view is deferred into
    // it (first_view.rs); wait for that view, as a reader would.
    store.whole_graph().unwrap();
    assert!(tine_store::test_host_probes::snapshot_knows(
        &store,
        &tine_store::test_host_probes::root(&store).join("pages/Old.md")
    ));
    assert_eq!(
        tine_store::test_host_probes::storage_diag_snapshot(&store)["caseMovesFinishedAtLaunch"]
            ["completed"],
        1
    );
    store.close();
}

#[cfg(unix)]
#[test]
fn recovering_a_literal_backslash_name_leaves_the_nested_journal_alone() {
    let _integration = crate::integration_lock();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("journals/a")).unwrap();
    fs::create_dir_all(root.join(CASE_MOVE_DIR).join("journals")).unwrap();
    let staged = root.join(CASE_MOVE_DIR).join(r"journals/a\b.md");
    let nested = "journals/a/b.md";
    fs::write(&staged, b"- recovered\n").unwrap();
    fs::write(root.join(nested), b"- nested\n").unwrap();
    let store = std::sync::Arc::new(tine_store::Store::open(root, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let subscription = store.subscribe();
    let app_data = tempfile::tempdir().unwrap();
    let host = tine_pagehost::PageHost::start_for_tests(&store, app_data.path()).unwrap();

    assert_eq!(
        fs::read(root.join(r"journals/a\b.md")).unwrap(),
        b"- recovered\n"
    );
    assert!(!staged.exists());
    assert_eq!(fs::read(root.join(nested)).unwrap(), b"- nested\n");
    fs::write(root.join(r"journals/a\b.md"), b"- external\n").unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    while let Some(change) = subscription.try_recv().unwrap() {
        assert!(
            change.files.iter().all(|(id, _, _)| id.as_str() != nested),
            "unexpected nested journal change: {:?}",
            change.files
        );
    }

    let page = PageId::from(nested);
    use tine_engine::transaction::WriteEngine as _;
    let mut save = store.page_plan(Some(tine_store::EditKind::ReplacePage));
    save.replace_page_bytes(
        &page,
        tine_store::FileRev::from_bytes(b"- nested\n"),
        b"- edited\n".to_vec(),
    );
    host.apply(save.plan().unwrap()).unwrap();
    assert_eq!(fs::read(root.join(nested)).unwrap(), b"- edited\n");

    let moved = "journals/moved.md";
    let mut movement = store.page_plan(Some(tine_store::EditKind::RenamePage));
    movement.move_file(
        &page.file(),
        tine_store::FileRev::from_bytes(b"- edited\n"),
        &FileId::from(moved.to_owned()),
        None,
    );
    host.apply(movement.plan().unwrap()).unwrap();
    assert_eq!(fs::read(root.join(moved)).unwrap(), b"- edited\n");
    assert!(!root.join(nested).exists());
    assert_eq!(
        fs::read(root.join(r"journals/a\b.md")).unwrap(),
        b"- external\n"
    );
    assert_eq!(listed(&root.join("journals")), ["a", r"a\b.md", "moved.md"]);
    store.close();
}

/// A launch never writes over a listed file: when the destination name
/// (or its case fold) is taken, the temporary entry goes to page trash.
#[test]
fn a_launch_keeps_a_temporary_entry_in_trash_when_its_name_is_taken() {
    let _integration = crate::integration_lock();
    for taken in ["Old.md", "old.md"] {
        let (dir, store) = launched(&[
            (&format!("pages/{taken}"), "- other\n"),
            ("logseq/.tine-respell/pages/Old.md", "- body\n"),
        ]);
        assert_eq!(listed(&dir.path().join("pages")), [taken]);
        assert_eq!(
            fs::read(dir.path().join("pages").join(taken)).unwrap(),
            b"- other\n"
        );
        let trash = dir.path().join("logseq/.recycle");
        let kept = listed(&trash);
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert!(kept[0].ends_with("__respell__pages_Old.md"), "{kept:?}");
        assert_eq!(fs::read(trash.join(&kept[0])).unwrap(), b"- body\n");
        assert!(!dir.path().join("logseq/.tine-respell").exists());
        store.close();
    }
}

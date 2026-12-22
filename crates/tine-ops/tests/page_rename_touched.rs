//! GH #535 (master 861cfb435d89): a rename reports exactly the page files it
//! moved, trashed or rewrote, and refuses to write a file whose in-memory
//! edits the caller could not save. Pages it does not touch need not be saved.
use std::fs;
use std::path::{Path, PathBuf};
use tine_ops::pages::{self, RenameOutcome, TouchedPage};
use tine_store::Store;

/// Renames are the page host's (STEP3 §7): each runs through a host started
/// for it under its own app data, as the app's graph binding runs one.
fn hosted<T>(
    store: &std::sync::Arc<tine_store::Store>,
    run: impl FnOnce(&tine_pagehost::PageHost) -> T,
) -> T {
    let app_data = tempfile::tempdir().unwrap();
    let host = tine_pagehost::PageHost::start_for_tests(store, app_data.path()).unwrap();
    run(&host)
}

fn fixture(label: &str) -> (PathBuf, std::sync::Arc<Store>) {
    let root = crate::test_support::fresh_dir(&format!("tine-rename-touched-{label}-"));
    for dir in ["pages", "journals", "assets", "logseq"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    for (rel, body) in [
        ("logseq/config.edn", "{:file/name-format :triple-lowbar}\n"),
        ("pages/Target.md", "- the target\n"),
        ("pages/Target___Child.md", "- child\n"),
        ("pages/Referrer.md", "- links [[Target]]\n"),
        ("journals/2026_09_21.md", "- met [[Target/Child]]\n"),
        ("pages/Unrelated.md", "- nothing to see\n"),
    ] {
        fs::write(root.join(rel), body).unwrap();
    }
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    (root, store)
}

fn snapshot(root: &Path) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for dir in ["pages", "journals"] {
        for entry in fs::read_dir(root.join(dir)).unwrap().flatten() {
            files.push((entry.path(), fs::read_to_string(entry.path()).unwrap()));
        }
    }
    files.sort();
    files
}

fn touched(path: &str, moved: bool) -> TouchedPage {
    TouchedPage {
        path: path.into(),
        moved,
    }
}

#[test]
fn a_rename_reports_every_page_it_moved_or_rewrote_and_nothing_else() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture("report");
    let mut report = hosted(&store, |host| {
        pages::rename_or_merge_page(&store, host, "Target", "Renamed", None, None, &[], None)
    })
    .unwrap();
    assert_eq!(report.outcome, RenameOutcome::Renamed);
    report.touched.sort_by(|a, b| a.path.cmp(&b.path));
    assert_eq!(
        report.touched,
        vec![
            touched("journals/2026_09_21.md", false),
            touched("pages/Referrer.md", false),
            touched("pages/Target.md", true),
            touched("pages/Target___Child.md", true),
        ]
    );
    assert_eq!(
        fs::read_to_string(root.join("pages/Unrelated.md")).unwrap(),
        "- nothing to see\n"
    );
}

#[test]
fn a_rename_refuses_to_write_a_file_with_unsaved_edits_and_changes_nothing() {
    let _integration_guard = crate::integration_lock();
    for blocked in ["pages/Referrer.md", "pages/Target___Child.md"] {
        let (root, store) = fixture("guarded");
        let before = snapshot(&root);
        let error = hosted(&store, |host| {
            pages::rename_or_merge_page(
                &store,
                host,
                "Target",
                "Renamed",
                None,
                None,
                &[blocked.to_owned()],
                None,
            )
        })
        .expect_err("writing a file under unsaved edits must refuse");
        let name = if blocked.contains("Child") {
            "“Target/Child”"
        } else {
            "“Referrer”"
        };
        assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock);
        assert_eq!(
            error.to_string(),
            format!("{name} has changes Tine could not save. Save or discard them, then try the rename again.")
        );
        assert_eq!(snapshot(&root), before, "{blocked}");
    }
}

#[test]
fn unsaved_edits_on_an_untouched_page_do_not_block_the_rename() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture("untouched");
    let report = hosted(&store, |host| {
        pages::rename_or_merge_page(
            &store,
            host,
            "Target",
            "Renamed",
            None,
            None,
            &["pages/Unrelated.md".to_owned()],
            None,
        )
    })
    .unwrap();
    assert_eq!(report.outcome, RenameOutcome::Renamed);
    assert_eq!(
        fs::read_to_string(root.join("pages/Referrer.md")).unwrap(),
        "- links [[Renamed]]\n"
    );
}

#[test]
fn a_merge_reports_its_survivor_and_source_and_honours_unsaved_paths() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture("merge");
    fs::write(root.join("pages/Survivor.md"), "- kept\n").unwrap();
    let store = {
        drop(store);
        std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0)
    };
    let before = snapshot(&root);
    let error = hosted(&store, |host| {
        pages::rename_or_merge_page(
            &store,
            host,
            "Referrer",
            "Survivor",
            None,
            Some("pages/Survivor.md"),
            &["pages/Survivor.md".to_owned()],
            None,
        )
    })
    .expect_err("the survivor holds unsaved edits");
    assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock);
    assert_eq!(error.to_string(), "“Survivor” has changes Tine could not save. Save or discard them, then try the rename again.");
    assert_eq!(snapshot(&root), before);

    let mut report = hosted(&store, |host| {
        pages::rename_or_merge_page(
            &store,
            host,
            "Referrer",
            "Survivor",
            None,
            Some("pages/Survivor.md"),
            &[],
            None,
        )
    })
    .unwrap();
    assert_eq!(report.outcome, RenameOutcome::Merged);
    report.touched.sort_by(|a, b| a.path.cmp(&b.path));
    assert_eq!(
        report.touched,
        vec![
            touched("pages/Referrer.md", true),
            touched("pages/Survivor.md", false),
        ]
    );
}

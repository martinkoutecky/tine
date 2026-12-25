//! An attachment that changes after an export has begun: the export is stopped
//! by name and the previous one stays, or the file is in it whole.
use super::*;
use std::fs;
use std::path::PathBuf;
use tine_store::PublishDest;

const LIMIT: u64 = 100;

/// A graph with two attachments, their selection, and a previous export.
fn selected() -> (tempfile::TempDir, Store, Attachments) {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["pages", "journals", "assets"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    fs::write(dir.path().join("assets/a.png"), b"first").unwrap();
    fs::write(dir.path().join("assets/b.png"), b"second").unwrap();
    fs::write(
        dir.path().join("pages/P.md"),
        "- ![a](../assets/a.png) ![b](../assets/b.png)\n",
    )
    .unwrap();
    let store = Store::open(dir.path(), Default::default()).unwrap().0;
    let corpus = store.whole_graph().unwrap().corpus(None, true);
    let attachments = Attachments::select(&store, &corpus, LIMIT, &mut Vec::new()).unwrap();
    let previous = [("index.html".to_string(), b"previous".to_vec())];
    let nothing = Attachments {
        files: Vec::new(),
        budget: LIMIT,
    };
    publish_site(&store, destination(), &previous, &nothing).unwrap();
    (dir, store, attachments)
}

fn destination() -> PublishDest<'static> {
    PublishDest::QueryLeaf {
        folder: "out",
        replace: true,
    }
}

fn export(store: &Store, attachments: &Attachments) -> io::Result<PathBuf> {
    let files = [("index.html".to_string(), b"new".to_vec())];
    publish_site(store, destination(), &files, attachments).map(|receipt| receipt.site)
}

/// The export stops, names `b.png`, and leaves the previous export alone with
/// no stage beside it.
fn assert_stopped(dir: &std::path::Path, store: &Store, attachments: &Attachments) -> io::Error {
    let error = export(store, attachments).expect_err("the export must stop");
    assert!(error.to_string().contains("assets/b.png"), "{error}");
    let parent = dir.join("published-queries");
    let names: Vec<_> = fs::read_dir(&parent)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["out"]);
    assert_eq!(
        fs::read(parent.join("out/index.html")).unwrap(),
        b"previous"
    );
    assert_eq!(fs::read_dir(parent.join("out")).unwrap().count(), 1);
    assert!(!dir.join("logseq/.recycle").exists());
    error
}

#[test]
fn a_vanished_attachment_stops_the_export_by_name() {
    let (dir, store, attachments) = selected();
    fs::rename(
        dir.path().join("assets/b.png"),
        dir.path().join("elsewhere"),
    )
    .unwrap();
    assert_stopped(dir.path(), &store, &attachments);
}

#[test]
fn an_attachment_grown_past_the_limit_stops_the_export_by_name() {
    let (dir, store, attachments) = selected();
    fs::write(dir.path().join("assets/b.png"), vec![0; 96]).unwrap();
    let error = assert_stopped(dir.path(), &store, &attachments);
    let budget = error.get_ref().unwrap();
    let budget = budget.downcast_ref::<AssetBudgetExceeded>().unwrap();
    assert_eq!((budget.len, budget.limit, budget.used), (96, LIMIT, 5));
}

#[cfg(unix)]
#[test]
fn an_attachment_that_cannot_be_read_stops_the_export_by_name() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, store, attachments) = selected();
    let path = dir.path().join("assets/b.png");
    fs::set_permissions(&path, fs::Permissions::from_mode(0)).unwrap();
    if fs::File::open(&path).is_ok() {
        return; // A privileged user reads it anyway.
    }
    assert_stopped(dir.path(), &store, &attachments);
}

#[test]
fn an_attachment_replaced_before_its_copy_is_the_new_one_whole() {
    let (dir, store, attachments) = selected();
    let next = dir.path().join("next");
    fs::write(&next, b"a longer replacement").unwrap();
    fs::rename(next, dir.path().join("assets/b.png")).unwrap();
    let site = export(&store, &attachments).unwrap();
    assert_eq!(fs::read(site.join("assets/a.png")).unwrap(), b"first");
    assert_eq!(
        fs::read(site.join("assets/b.png")).unwrap(),
        b"a longer replacement"
    );
}

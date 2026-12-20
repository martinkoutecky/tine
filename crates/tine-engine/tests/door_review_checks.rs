//! Checks added by the door review (C3033 F2 and F3):
//! - F2(a): a regular file at `logseq/.recycle` fails trash/move cleanly without
//!   writing or losing source bytes.
//! - F2(b): a vanished root / transient `NotFound` during write-target probing
//!   refuses/fails without writing.
//! - F3: `Door::own_target("")`, `Door::own_target(".")`, `Door::path(".")`, etc.
//!   never hand out the graph root; `complete_case_moves` finishes a root-level
//!   staged file via `Door::check_root()`.
use std::fs;
use std::io;

use tine_engine::{complete_case_moves, Content, TrashIf, TxOutcome, WriteEngine};
use tine_names::FileId;
use tine_store::{FileRev, Store, Why};

#[test]
fn f2_regular_file_at_recycle_and_vanished_root_write_nothing() {
    // F2(a): regular file at `logseq/.recycle` during a trash transaction.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("logseq")).unwrap();
    fs::write(root.join("logseq/custom.css"), b"/* keep me */\n").unwrap();
    fs::write(root.join("logseq/.recycle"), b"not a dir").unwrap();

    let store = Store::open(root, Default::default()).unwrap().0;
    let file = FileId::from("logseq/custom.css".to_owned());
    let rev = FileRev::from_bytes(b"/* keep me */\n");
    let outcome = store
        .transaction(None)
        .trash(&file, rev, TrashIf::Any)
        .commit();
    assert!(
        matches!(
            outcome,
            TxOutcome::NotCommitted {
                why: Why::Failed(_),
                ..
            }
        ),
        "regular file at logseq/.recycle must fail trash cleanly: {outcome:?}"
    );
    assert_eq!(
        fs::read(root.join("logseq/custom.css")).unwrap(),
        b"/* keep me */\n"
    );
    assert_eq!(
        fs::read(root.join("logseq/.recycle")).unwrap(),
        b"not a dir"
    );
    store.close();

    // F2(b): graph root vanishes before write-target probing (`NotFound`).
    let outer = tempfile::tempdir().unwrap();
    let vanished = outer.path().join("graph");
    let aside = outer.path().join("moved");
    fs::create_dir_all(vanished.join("pages")).unwrap();
    fs::create_dir_all(vanished.join("logseq")).unwrap();
    fs::write(vanished.join("pages/A.md"), b"- original\n").unwrap();

    let store = Store::open(&vanished, Default::default()).unwrap().0;
    store.stop_watcher_for_tests();
    fs::rename(&vanished, &aside).unwrap();

    let created = FileId::from("logseq/custom.css".to_owned());
    let outcome = store
        .transaction(None)
        .create(&created, Content::Bytes(b"/* new */\n".to_vec()))
        .commit();
    assert!(
        matches!(outcome, TxOutcome::NotCommitted { .. }),
        "vanished root must not commit: {outcome:?}"
    );
    assert!(!vanished.exists());
    assert!(!aside.join("logseq/custom.css").exists());
    assert_eq!(fs::read(aside.join("pages/A.md")).unwrap(), b"- original\n");
    store.close();
}

#[test]
fn f3_door_never_hands_out_root_and_root_level_case_move_completes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("logseq/.tine-respell")).unwrap();
    fs::write(root.join("logseq/.tine-respell/Root.md"), b"- root page\n").unwrap();

    let store = Store::open(root, Default::default()).unwrap().0;
    let door = store.write_door();
    for bad in ["", ".", "./", "./.", "pages/..", "../outside"] {
        let err = door.own_target(bad).unwrap_err();
        assert_eq!(
            err.kind(),
            io::ErrorKind::InvalidInput,
            "own_target({bad:?}) must refuse with InvalidInput: {err:?}"
        );
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = door.path(bad);
        }))
        .is_err();
        assert!(panicked, "Door::path({bad:?}) must panic");
    }

    // Root-level staged case move (`parent_rel == ""`) completes via `Door::check_root()`.
    let writing = store.host_seam().writing(false);
    complete_case_moves(&writing);
    drop(writing);
    assert_eq!(fs::read(root.join("Root.md")).unwrap(), b"- root page\n");
    assert!(!root.join("logseq/.tine-respell/Root.md").exists());
    store.close();
}

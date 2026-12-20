//! Tests of `io_error::tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
use std::io;
use tine_base::io_error::IoError;
use tine_engine::io_error::{commit_retry, tx_error};
use tine_engine::Rollback;
use tine_engine::TxOutcome;
use tine_names::FileId;
use tine_store::io_error::*;
use tine_store::Store;
use tine_store::Why;

#[test]
fn rollback_failure_keeps_recovery_family_and_locations() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-tx-error-");
    std::fs::create_dir_all(&root).unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    let graph_rev = store.whole_graph().unwrap().rev();
    let file = FileId::from("pages/a.md".to_owned());
    let recovery = FileId::from("logseq/.tine-trash/recovery/a.md".to_owned());
    let outcome = TxOutcome::NotCommitted {
        step: 1,
        why: Why::Failed(IoError {
            kind: io::ErrorKind::PermissionDenied,
            message: "write failed".into(),
        }),
        rollback: Rollback {
            kept_external: vec![(file.clone(), Some(recovery.clone()))],
            undo_failed: vec![(
                file,
                IoError {
                    kind: io::ErrorKind::PermissionDenied,
                    message: "undo failed".into(),
                },
            )],
        },
        publication_errors: Vec::new(),
        graph_rev,
    };
    let wire = tx_error(outcome).unwrap_err().to_string();
    assert!(
        wire.starts_with("rollback-incomplete:"),
        "I-9: rollback must retain a fixed family; exemplar tx_error: {wire}"
    );
    assert!(
        wire.contains(".tine-trash/recovery/a.md"),
        "I-9: rollback must name recovery location; exemplar tx_error: {wire}"
    );
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn rollback_and_publication_failures_keep_both_locations_and_original_reason() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-tx-combined-error-");
    std::fs::create_dir_all(&root).unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    let outcome = TxOutcome::NotCommitted {
        step: 1,
        why: Why::Failed(IoError {
            kind: io::ErrorKind::PermissionDenied,
            message: "original write failed".into(),
        }),
        rollback: Rollback {
            kept_external: vec![(
                FileId::from("pages/a.md".to_owned()),
                Some(FileId::from("logseq/.tine-trash/recovery/a.md".to_owned())),
            )],
            undo_failed: vec![(
                FileId::from("pages/a.md".to_owned()),
                IoError {
                    kind: io::ErrorKind::PermissionDenied,
                    message: "undo failed".into(),
                },
            )],
        },
        publication_errors: vec![(
            FileId::from("pages/b.md".to_owned()),
            IoError {
                kind: io::ErrorKind::Other,
                message: "publish failed".into(),
            },
        )],
        graph_rev: store.whole_graph().unwrap().rev(),
    };
    let wire = tx_error(outcome).unwrap_err().to_string();
    assert!(wire.contains("pages/a.md"), "{wire}");
    assert!(wire.contains(".tine-trash/recovery/a.md"), "{wire}");
    assert!(wire.contains("undo failed"), "{wire}");
    assert!(wire.contains("pages/b.md"), "{wire}");
    assert!(wire.contains("publish failed"), "{wire}");
    assert!(wire.contains("original write failed"), "{wire}");
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn fail_read_conflict_retry_keeps_failed_undo_and_publication() {
    let _integration = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-fail-retry-");
    std::fs::create_dir_all(&root).unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    for undo in [true, false] {
        let file = FileId::from("pages/a.md".to_owned());
        let error = || IoError {
            kind: io::ErrorKind::PermissionDenied,
            message: "injected failure".into(),
        };
        let outcome = TxOutcome::NotCommitted {
            step: 1,
            why: Why::Conflict {
                file: file.clone(),
                disk: None,
            },
            rollback: Rollback {
                kept_external: vec![(
                    file.clone(),
                    Some(FileId::from("logseq/.tine-trash/recovery/a.md".to_owned())),
                )],
                undo_failed: if undo {
                    vec![(file.clone(), error())]
                } else {
                    vec![]
                },
            },
            publication_errors: if undo { vec![] } else { vec![(file, error())] },
            graph_rev: store.whole_graph().unwrap().rev(),
        };
        let error = commit_retry(outcome).expect_err(
            "I-2/I-9: incomplete rollback/publication must never be retried as a clean conflict",
        );
        assert!(error.to_string().contains("incomplete"));
    }
    store.close();
    std::fs::remove_dir_all(root).unwrap();
}

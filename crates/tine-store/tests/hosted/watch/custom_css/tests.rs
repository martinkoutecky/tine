//! Tests of `watch::custom_css::tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use tine_base::clock::Instant;
use tine_engine::transaction::WriteEngine;
use tine_engine::{Content, TxOutcome};
use tine_store::test_host_probes::file_rev_from_file;
use tine_store::{Area, ChangeKind, FileRev, OpenOptions, Origin, Store, WatchMode};

/// The graph's stylesheet (`watch::custom_css::CUSTOM_CSS`, private to the store).
const CUSTOM_CSS: &str = "logseq/custom.css";

fn temp_root(tag: &str) -> PathBuf {
    let root = crate::test_support::fresh_dir(&format!("tine-{tag}-"));
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("journals")).unwrap();
    fs::create_dir_all(root.join("logseq")).unwrap();
    root
}

fn css_change(subscription: &tine_store::Subscription) -> Option<(ChangeKind, Option<FileRev>)> {
    let deadline = Instant::now() + Duration::from_secs(12);
    while Instant::now() < deadline {
        if let Some(change) = subscription.try_recv().unwrap() {
            let named = change
                .files
                .iter()
                .find(|(id, _, _)| id.as_str() == CUSTOM_CSS);
            if let (Origin::External, Some((_, kind, rev))) = (change.origin, named) {
                assert_eq!(change.files.len(), 1, "custom.css is its own publication");
                return Some((*kind, rev.clone()));
            }
        } else {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    None
}

/// The lane, end to end through the store: an outside create, edit and
/// delete of `logseq/custom.css` each publish one external file tuple; a
/// metadata-only touch publishes none; the store's own creation is not
/// echoed back as an external change.
#[test]
fn external_custom_css_edits_publish_and_own_writes_do_not_echo() {
    let _integration = crate::integration_lock();
    let root = fs::canonicalize(temp_root("css-publish")).unwrap();
    let (store, _, _) = Store::open(
        &root,
        OpenOptions {
            watch: WatchMode::Notify,
            ..OpenOptions::default()
        },
    )
    .unwrap();
    store.whole_graph().unwrap();
    let subscription = store.subscribe();
    let path = root.join("logseq/custom.css");

    fs::write(&path, "a { color: red }\n").unwrap();
    let (kind, rev) = css_change(&subscription).expect("create was never published");
    assert_eq!(kind, ChangeKind::Created);
    assert_eq!(rev, file_rev_from_file(&path).ok());

    fs::write(&path, "a { color: blue }\n").unwrap();
    let (kind, rev) = css_change(&subscription).expect("edit was never published");
    assert_eq!(kind, ChangeKind::Modified);
    assert_eq!(rev, file_rev_from_file(&path).ok());

    // Same bytes, new mtime: nothing to re-apply.
    fs::write(&path, "a { color: blue }\n").unwrap();
    assert!(
        css_change(&subscription).is_none(),
        "a rewrite with identical bytes published a change"
    );

    fs::remove_file(&path).unwrap();
    let (kind, rev) = css_change(&subscription).expect("delete was never published");
    assert_eq!((kind, rev), (ChangeKind::Removed, None));

    // The store's own create through a guarded transaction stamps the file
    // as its own: the watcher must not publish it again as external.
    let id = store.file_id(Area::Meta, "custom.css").unwrap();
    let tx = store
        .transaction(None)
        .create(&id, Content::Bytes(b"/* own */\n".to_vec()));
    assert!(matches!(tx.commit(), TxOutcome::Committed { .. }));
    assert!(
        css_change(&subscription).is_none(),
        "an own write echoed back as an external custom.css change"
    );
    store.close();
    fs::remove_dir_all(root).unwrap();
}

//! `graph_view` takes the publication its caller names.

use super::*;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;
use tine_store::{CheckpointWrite, OpenOptions, Store, WatchMode};

/// Removes the launch-diff hold however the test ends, so a waiting worker
/// is released instead of left hanging.
struct Hold(PathBuf);
impl Drop for Hold {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Whether `at`'s view lists the page created while Tine was closed, asked
/// on a worker.
fn ask(slot: &Arc<GraphSlot>, at: Purpose) -> mpsc::Receiver<Result<bool, String>> {
    let (answer, receiver) = mpsc::channel();
    let slot = slot.clone();
    std::thread::spawn(move || {
        let listed = graph_view(&slot, at).map(|view| {
            page_inventory_wire(&view)
                .into_answer()
                .entries
                .iter()
                .any(|entry| entry.name == "Zqx Fresh")
        });
        let _ = answer.send(listed);
    });
    receiver
}

#[test]
fn both_publications_give_the_load_error_text_of_a_closed_store() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("pages")).unwrap();
    let store = Store::open(root.path(), OpenOptions::default()).unwrap().0;
    let slot = GraphSlot::new(store, root.path().to_path_buf());
    slot.store.close();
    for at in [Purpose::Show, Purpose::Lookup] {
        assert_eq!(
            graph_view(&slot, at).err().as_deref(),
            Some("the graph could not be loaded: it was closed")
        );
    }
}

#[test]
fn served_answers_from_the_launch_checkpoint_and_ready_after_the_launch_diff() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("graph");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::write(root.join("pages/A.md"), "- a\n").unwrap();
    let options = || OpenOptions {
        watch: WatchMode::Poll,
        launch_checkpoint: Some(dir.path().join("launch.bin")),
        ..Default::default()
    };
    let store = Store::open(&root, options()).unwrap().0;
    store.view(tine_store::Purpose::Lookup).unwrap();
    assert!(matches!(
        store.write_checkpoint_now(),
        Some(CheckpointWrite::Written { .. })
    ));
    store.close();
    drop(store);
    std::fs::write(root.join("pages/Zqx Fresh.md"), "- made while closed\n").unwrap();
    let held = root.join(".tine-test-pause-launch-diff");
    std::fs::write(&held, "").unwrap();
    let store = Store::open(&root, options()).unwrap().0;
    let slot = Arc::new(GraphSlot::new(store, root.clone()));
    // After the slot, so a failing assertion releases the launch diff before
    // the store is dropped (closing it waits for the diff).
    let hold = Hold(held);
    let bound = Duration::from_secs(5);

    assert_eq!(
        ask(&slot, Purpose::Show).recv_timeout(bound),
        Ok(Ok(false)),
        "Served answers from the checkpoint while the launch diff is held"
    );
    assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
    let ready = ask(&slot, Purpose::Lookup);
    assert!(
        ready.recv_timeout(Duration::from_millis(300)).is_err(),
        "Ready waits for the launch diff"
    );
    drop(hold);
    assert_eq!(
        ready.recv_timeout(bound),
        Ok(Ok(true)),
        "Ready answers after the launch diff"
    );
}

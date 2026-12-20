use super::*;
use std::{fs, path::PathBuf, sync::mpsc, time::Duration};
use tine_store::{CheckpointWrite, OpenOptions, Store, WatchMode};

struct LaunchDiffHold(PathBuf);

impl Drop for LaunchDiffHold {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[test]
fn first_block_ref_counts_include_offline_reference_changes() {
    const ADDED: &str = "aaaaaaaa-0000-0000-0000-000000000001";
    const REMOVED: &str = "aaaaaaaa-0000-0000-0000-000000000002";
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("graph");
    let pages = root.join("pages");
    fs::create_dir_all(&pages).unwrap();
    fs::write(
        pages.join("Targets.md"),
        format!("- first\n  id:: {ADDED}\n- second\n  id:: {REMOVED}\n"),
    )
    .unwrap();
    fs::write(pages.join("Source.md"), format!("- (({REMOVED}))\n")).unwrap();
    let options = || OpenOptions {
        watch: WatchMode::Poll,
        launch_checkpoint: Some(dir.path().join("launch.bin")),
        ..Default::default()
    };
    let cold = Store::open(&root, options()).unwrap().0;
    assert_eq!(
        cold.view(tine_store::Purpose::Lookup)
            .unwrap()
            .block_ref_counts()
            .get(REMOVED),
        Some(&1)
    );
    assert!(matches!(
        cold.write_checkpoint_now(),
        Some(CheckpointWrite::Written { .. })
    ));
    cold.close();
    drop(cold);

    fs::write(
        pages.join("Source.md"),
        format!("- now refers to (({ADDED}))\n"),
    )
    .unwrap();
    fs::write(
        pages.join("Another.org"),
        format!("* also refers to (({ADDED}))\n"),
    )
    .unwrap();
    let marker = root.join(".tine-test-pause-launch-diff");
    fs::write(&marker, "").unwrap();
    let warm = Store::open(&root, options()).unwrap().0;
    let slot = Arc::new(GraphSlot::new(warm, root));
    // Drop before the slot, including on panic, so closing the store can finish.
    let hold = LaunchDiffHold(marker);
    let checkpoint = slot.store.whole_graph().unwrap().block_ref_counts();
    assert_eq!(
        (checkpoint.get(ADDED), checkpoint.get(REMOVED)),
        (None, Some(&1))
    );

    let (send, receive) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let result = tauri::async_runtime::block_on(counts_for_slot(slot));
        send.send(result).unwrap();
    });
    let early = receive.recv_timeout(Duration::from_millis(300));
    drop(hold);
    let answer = match early {
        Err(mpsc::RecvTimeoutError::Timeout) => {
            receive.recv_timeout(Duration::from_secs(5)).unwrap()
        }
        result => result.unwrap(),
    };
    worker.join().unwrap();
    let counts = answer.unwrap().into_answer();
    assert_eq!((counts.get(ADDED), counts.get(REMOVED)), (Some(&2), None));
}

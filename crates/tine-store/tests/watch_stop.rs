//! Windows: stopping a watch while files change must not leave a thread waiting
//! for ever (GH notify-rs/notify#1051, fixed in notify 8.2.2). The watch
//! library's server thread could ask again on a handle number it had closed,
//! which by then could be another thread's folder listing.
//!
//! Each case runs in a child process, so a thread that stands still ends with
//! the child and cannot reach other cases, and the parent can always end.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tine_engine::transaction::WriteEngine;
use tine_store::{Area, EditKind, OpenOptions, Store, WatchMode};

const CHILD: &str = "TINE_WATCH_STOP_CHILD";
/// How long graphs are opened, stopped and saved again.
const RUN: Duration = Duration::from_secs(120);
/// A thread that stays in one step this long stands still.
const STALL: Duration = Duration::from_secs(60);
const GRAPHS: usize = 12;
const LISTERS: usize = 4;

/// Run `name` again in a child process. True in the parent, when it passed.
fn in_child(name: &str, limit: Duration) -> bool {
    if std::env::var(CHILD).as_deref() == Ok(name) {
        return false;
    }
    let mut child = Command::new(tine_store::test_binary::own_test_binary())
        .args(["--exact", name, "--nocapture"])
        .env(CHILD, name)
        .spawn()
        .expect("start the child case");
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().expect("wait for the child case") {
            assert!(status.success(), "{name}: {status}; see the lines above");
            return true;
        }
        if start.elapsed() > limit {
            // Not waited for: a thread stuck in the system may not end.
            let _ = child.kill();
            panic!("{name} did not end within {limit:?}; see the lines above");
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// What every thread is doing and since when.
#[derive(Clone)]
struct Steps(Arc<Mutex<Vec<(String, Instant)>>>);

impl Steps {
    fn set(&self, thread: usize, step: impl Into<String>) {
        self.0.lock().unwrap()[thread] = (step.into(), Instant::now());
    }

    fn stalled(&self) -> Vec<String> {
        let steps = self.0.lock().unwrap();
        steps
            .iter()
            .enumerate()
            .filter(|(_, (step, since))| step != "done" && since.elapsed() > STALL)
            .map(|(thread, (step, since))| {
                format!("thread {thread}: {step} for {:?}", since.elapsed())
            })
            .collect()
    }
}

fn new_graph(root: &Path) {
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
}

fn open(root: &Path) -> Store {
    let store = Store::open(
        root,
        OpenOptions {
            approved_external_assets: None,
            watch: WatchMode::Notify,
            launch_checkpoint: None,
        },
    )
    .unwrap()
    .0;
    store.whole_graph().unwrap();
    store
}

fn save(store: &Store, root: &Path, name: &str) {
    let id = store.file_id(Area::Assets, name).unwrap();
    let outcome = store
        .transaction(Some(EditKind::ReplacePage))
        .create(&id, tine_engine::Content::Bytes(b"saved".to_vec()))
        .commit();
    assert!(
        matches!(outcome, tine_engine::TxOutcome::Committed { .. }),
        "save after a stopped watch was not committed"
    );
    assert_eq!(
        std::fs::read(root.join("assets").join(name)).unwrap(),
        b"saved"
    );
}

/// Files that keep changing in `pages` of each folder until dropped.
struct Changes {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Changes {
    fn start(folders: Arc<Mutex<Vec<PathBuf>>>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            let mut n = 0;
            while !seen.load(Ordering::Acquire) {
                for folder in folders.lock().unwrap().clone() {
                    // Refused while the folder is being renamed; the next pass writes.
                    let _ = std::fs::write(
                        folder.join("pages").join(format!("P{}.md", n % 20)),
                        format!("- {n}\n"),
                    );
                }
                n += 1;
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Open, list and delete folders: a stopped watch's closed handle number goes
/// to one of these opens.
fn list_and_delete(base: &Path, time: Duration) {
    let start = Instant::now();
    while start.elapsed() < time {
        let folder = base.join("churn");
        std::fs::create_dir_all(folder.join("inner")).unwrap();
        for _ in 0..8 {
            let _ = std::fs::read_dir(&folder).unwrap().count();
        }
        // Refused while a scanner holds it; the next pass removes it.
        let _ = std::fs::remove_dir_all(&folder);
    }
}

fn graph_rounds(thread: usize, steps: &Steps, until: Instant, replaced: &AtomicUsize) {
    let mut round = 0;
    while Instant::now() < until {
        let kind = (thread + round) % 3;
        let what = ["close", "change to polling", "replace the folder"][kind];
        let step = |now: &str| steps.set(thread, format!("round {round} ({what}): {now}"));
        step("open");
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("graph");
        new_graph(&root);
        let mut store = open(&root);
        let folders = Arc::new(Mutex::new(vec![root.clone()]));
        let changes = Changes::start(Arc::clone(&folders));
        std::thread::sleep(Duration::from_millis(20));
        step("stop the watch");
        match kind {
            0 => store.close(),
            1 => store.set_watch_mode(WatchMode::Poll),
            _ => {
                // The watch follows the renamed folder, which keeps changing
                // while Tine drops that watch for the new folder's.
                let old = base.path().join("old");
                let renamed = (0..200).any(|_| {
                    let done = std::fs::rename(&root, &old).is_ok();
                    if !done {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    done
                });
                if renamed {
                    new_graph(&root);
                    folders.lock().unwrap().push(old);
                    replaced.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        step("list and delete folders");
        // The watcher thread notices a mode or folder change after 200 ms.
        list_and_delete(base.path(), Duration::from_millis(600));
        step("stop writing");
        drop(changes);
        if kind != 1 {
            step("close");
            store.close();
            drop(store);
            step("open again");
            store = open(&root);
        }
        step("save");
        save(&store, &root, "after-stop.bin");
        step("close after saving");
        store.close();
        drop(store);
        step("open after saving");
        open(&root).close();
        round += 1;
    }
    steps.set(thread, "done");
}

#[test]
fn watches_stop_while_files_change() {
    let _integration = crate::exclusive_integration_lock();
    if in_child(
        "watch_stop::watches_stop_while_files_change",
        RUN + STALL + Duration::from_secs(120),
    ) {
        return;
    }
    let steps = Steps(Arc::new(Mutex::new(vec![
        (
            "start".to_owned(),
            Instant::now()
        );
        GRAPHS + LISTERS
    ])));
    let until = Instant::now() + RUN;
    let replaced = Arc::new(AtomicUsize::new(0));
    let graphs_done = Arc::new(AtomicUsize::new(0));
    let mut threads = Vec::new();
    for thread in 0..GRAPHS {
        let steps = steps.clone();
        let replaced = Arc::clone(&replaced);
        let graphs_done = Arc::clone(&graphs_done);
        threads.push(std::thread::spawn(move || {
            graph_rounds(thread, &steps, until, &replaced);
            graphs_done.fetch_add(1, Ordering::Release);
        }));
    }
    for thread in GRAPHS..GRAPHS + LISTERS {
        let steps = steps.clone();
        let graphs_done = Arc::clone(&graphs_done);
        threads.push(std::thread::spawn(move || {
            // Never changes: a request wrongly placed on it is never answered.
            let idle = tempfile::tempdir().unwrap();
            while graphs_done.load(Ordering::Acquire) < GRAPHS {
                steps.set(thread, "list an unchanging folder");
                let _ = std::fs::read_dir(idle.path()).unwrap().count();
            }
            steps.set(thread, "done");
        }));
    }
    while !threads.iter().all(|thread| thread.is_finished()) {
        let stalled = steps.stalled();
        if !stalled.is_empty() {
            eprintln!("STANDS STILL:\n{}", stalled.join("\n"));
            std::process::exit(1);
        }
        // A panicked graph thread never counts itself done; end the listers.
        if threads[..GRAPHS].iter().all(|thread| thread.is_finished()) {
            graphs_done.store(GRAPHS, Ordering::Release);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    for thread in threads {
        thread.join().unwrap();
    }
    let replaced = replaced.load(Ordering::Relaxed);
    eprintln!("watch stop rounds ended; folders replaced: {replaced}");
    assert!(replaced > 0, "no graph folder could be replaced");
}

fn powershell(script: &str) -> std::process::Output {
    Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .expect("run powershell")
}

/// Processor seconds this process has used.
fn processor_seconds() -> f64 {
    let output = powershell(&format!(
        "(Get-Process -Id {}).TotalProcessorTime.TotalMilliseconds",
        std::process::id()
    ));
    let text = String::from_utf8_lossy(&output.stdout);
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .unwrap_or_else(|_| panic!("processor time: {output:?}"))
        / 1000.0
}

#[test]
fn a_watched_graph_folder_moves_to_the_recycle_bin() {
    let _integration = crate::exclusive_integration_lock();
    if in_child(
        "watch_stop::a_watched_graph_folder_moves_to_the_recycle_bin",
        Duration::from_secs(180),
    ) {
        return;
    }
    let base = tempfile::tempdir().unwrap();
    let root = base.path().join("graph");
    new_graph(&root);
    std::fs::write(root.join("pages/One.md"), "- one\n").unwrap();
    let store = open(&root);
    // Let the watch be installed before the folder goes.
    std::thread::sleep(Duration::from_secs(5));
    let output = powershell(&format!(
        "$ErrorActionPreference = 'Stop'; Add-Type -AssemblyName Microsoft.VisualBasic; \
         [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory('{}', \
         'OnlyErrorDialogs', 'SendToRecycleBin')",
        root.display().to_string().replace('\'', "''")
    ));
    if !output.status.success() || root.exists() {
        eprintln!(
            "NOT RUN: this system did not move the graph folder to the Recycle Bin: {output:?}"
        );
        store.close();
        return;
    }
    std::thread::sleep(Duration::from_secs(5));
    let before = processor_seconds();
    std::thread::sleep(Duration::from_secs(20));
    let used = processor_seconds() - before;
    eprintln!("processor seconds in 20 s after the Recycle Bin: {used:.2}");
    // A loop that does not wait takes one processor, about 20 s here.
    assert!(used < 5.0, "a processor stays busy: {used:.2} s of 20 s");
    store.close();
    drop(store);
    let other = base.path().join("other");
    new_graph(&other);
    let store = open(&other);
    save(&store, &other, "after-recycle.bin");
    store.close();
}

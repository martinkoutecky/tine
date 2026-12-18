//! Phase-0 comparison harness for the tine-index unit (D-20261217-UNB).
//!
//! Calls ONLY the product's own entry points:
//! - IPC commands `list_templates` and `resolve_page` via Tauri's `mock_builder` + `get_ipc_response`;
//! - direct `Store::page_named` and `tine_ops::pages::rename_file_to_page`;
//! - product launch warm `crate::graph::warm_cache_async`.
//!
//! Run with:
//!   TINE_INDEX_HARNESS_OUT=/path/to/out.json cargo test -p tine --lib index_unit_phase0_record -- --ignored --nocapture
#[cfg(test)]
mod harness {
    use super::super::*;
    use serde_json::{json, Value};
    use sha2::{Digest, Sha256};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::Ordering;
    use std::sync::{mpsc, Arc};
    use std::time::{Duration, Instant};
    use tauri::test::{mock_builder, mock_context, noop_assets, MockRuntime};
    use tine_base::cost_counters;
    use tine_config::date::JournalDate;
    use tine_config::FileNameFormat;
    use tine_ops::templates::view_templates;
    use tine_store::{CheckpointWrite, LoadError, OpenOptions, PageHost, Store, WatchMode};

    const DEFAULT_WAIT_SECS: u64 = 30;
    const REPO_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    const INDEX_PANIC_SENTINEL: &str = "__TINE_TEST_INDEX_PANIC__";

    fn resolve_external_dir(env_var: &str, rel: &str) -> PathBuf {
        if let Ok(path) = std::env::var(env_var) {
            if !path.is_empty() {
                return PathBuf::from(path);
            }
        }
        let repo = Path::new(REPO_ROOT);
        for prefix in ["../..", ".."] {
            let candidate = repo.join(prefix).join(rel);
            if candidate.is_dir() {
                return candidate;
            }
        }
        repo.join("../..").join(rel)
    }

    fn asis_fixtures_dir() -> PathBuf {
        resolve_external_dir(
            "TINE_INDEX_ASIS_FIXTURES",
            "subagent-tasks/bulk/design-index-unit/asis/fixtures",
        )
    }

    fn realistic10k_dir() -> PathBuf {
        resolve_external_dir("TINE_INDEX_REALISTIC10K", "probe-graphs/realistic10k")
    }

    #[derive(Clone, Copy, Debug, Default)]
    struct CounterSnap {
        full_reads: u64,
        store_reads: u64,
        readdir: u64,
        preamble_reads: u64,
        listing_stamps: u64,
        files_written: u64,
        written_name_request: usize,
        name_index_read: usize,
    }

    impl CounterSnap {
        fn now() -> Self {
            let c = cost_counters::snapshot();
            let (wnr, nir) = cost_counters::name_work();
            Self {
                full_reads: c.full_reads,
                store_reads: c.store_reads,
                readdir: c.readdir,
                preamble_reads: c.preamble_reads,
                listing_stamps: c.listing_stamps,
                files_written: c.files_written,
                written_name_request: wnr,
                name_index_read: nir,
            }
        }

        fn delta(self, before: Self) -> Value {
            json!({
                "full_reads": self.full_reads.saturating_sub(before.full_reads),
                "store_reads": self.store_reads.saturating_sub(before.store_reads),
                "readdir": self.readdir.saturating_sub(before.readdir),
                "preamble_reads": self.preamble_reads.saturating_sub(before.preamble_reads),
                "listing_stamps": self.listing_stamps.saturating_sub(before.listing_stamps),
                "files_written": self.files_written.saturating_sub(before.files_written),
                "written_name_request": self.written_name_request.saturating_sub(before.written_name_request),
                "name_index_read": self.name_index_read.saturating_sub(before.name_index_read),
            })
        }
    }

    /// Wait until global store and watcher counters stay unchanged for `quiet_ms`
    /// (capped at 5 s), so a prior store's teardown or a Poll cycle never leaks
    /// into the next measurement bracket.
    fn settle_counters(quiet_ms: u64) {
        let cap = Instant::now() + Duration::from_secs(5);
        let target = Duration::from_millis(quiet_ms);
        let snap = || {
            let c = cost_counters::snapshot();
            (
                c.full_reads,
                c.store_reads,
                c.readdir,
                c.preamble_reads,
                c.listing_stamps,
                c.watcher_reads,
                c.watcher_stamps_by_path,
            )
        };
        let mut last = snap();
        let mut quiet_since = Instant::now();
        while Instant::now() < cap {
            std::thread::sleep(Duration::from_millis(10));
            let cur = snap();
            if cur != last {
                last = cur;
                quiet_since = Instant::now();
            } else if quiet_since.elapsed() >= target {
                break;
            }
        }
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        let mut h = Sha256::new();
        h.update(bytes);
        format!("{:x}", h.finalize())
    }

    fn canonical_json_sha256(v: &Value) -> String {
        let s = serde_json::to_string(v).unwrap();
        sha256_hex(s.as_bytes())
    }

    fn sanitize(val: Value, root: &Path) -> Value {
        let root_s = root.display().to_string();
        let canon = std::fs::canonicalize(root)
            .ok()
            .map(|p| p.display().to_string());
        fn walk(v: Value, root_s: &str, canon: Option<&str>) -> Value {
            match v {
                Value::String(mut s) => {
                    if let Some(c) = canon {
                        s = s.replace(c, "<ROOT>");
                    }
                    s = s.replace(root_s, "<ROOT>");
                    Value::String(s)
                }
                Value::Array(arr) => {
                    Value::Array(arr.into_iter().map(|x| walk(x, root_s, canon)).collect())
                }
                Value::Object(map) => Value::Object(
                    map.into_iter()
                        .map(|(k, x)| (k, walk(x, root_s, canon)))
                        .collect(),
                ),
                other => other,
            }
        }
        walk(val, &root_s, canon.as_deref())
    }

    fn copy_tree(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name();
            if name == ".git" {
                continue;
            }
            let target = to.join(&name);
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                copy_tree(&entry.path(), &target);
            } else if kind.is_file() {
                std::fs::copy(entry.path(), &target).unwrap();
            }
        }
    }

    fn make_dirs(root: &Path) {
        for area in ["pages", "journals", "logseq"] {
            std::fs::create_dir_all(root.join(area)).unwrap();
        }
    }

    fn open_bound(
        root: &Path,
        checkpoint: Option<PathBuf>,
    ) -> (
        tauri::App<MockRuntime>,
        tauri::WebviewWindow<MockRuntime>,
        Arc<GraphSlot>,
    ) {
        let opts = OpenOptions {
            watch: WatchMode::Poll,
            launch_checkpoint: checkpoint,
            ..Default::default()
        };
        let (store, _, _) = Store::open(root, opts).expect("Store::open");
        let slot = Arc::new(GraphSlot::new(store, root.to_path_buf()));
        let mut graphs = crate::state::GraphRegistry::default();
        graphs.bind("main".into(), Arc::clone(&slot)).unwrap();
        let state = AppState {
            graphs: std::sync::RwLock::new(graphs),
            graph_load: std::sync::Mutex::new(()),
            last_focused: std::sync::Mutex::new(None),
            capture_graph: std::sync::Mutex::new(Default::default()),
            #[cfg(desktop)]
            next_window: std::sync::atomic::AtomicU64::new(1),
        };
        let app = mock_builder()
            .manage(state)
            .invoke_handler(tauri::generate_handler![
                super::super::templates::list_templates,
                super::super::resolve_page,
            ])
            .build(mock_context(noop_assets()))
            .unwrap();
        let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        (app, window, slot)
    }

    fn ipc_url() -> tauri::Url {
        if cfg!(any(windows, target_os = "android")) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        }
        .parse()
        .unwrap()
    }

    fn ipc_invoke(
        window: &tauri::WebviewWindow<MockRuntime>,
        cmd: &str,
        body: Value,
    ) -> Result<Value, Value> {
        match tauri::test::get_ipc_response(
            window,
            tauri::webview::InvokeRequest {
                cmd: cmd.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: ipc_url(),
                body: tauri::ipc::InvokeBody::Json(body),
                headers: Default::default(),
                invoke_key: tauri::test::INVOKE_KEY.into(),
            },
        ) {
            Ok(tauri::ipc::InvokeResponseBody::Json(s)) => {
                Ok(serde_json::from_str(&s).expect("valid JSON IPC response"))
            }
            Ok(tauri::ipc::InvokeResponseBody::Raw(b)) => Ok(json!(b)),
            Err(e) => Err(e),
        }
    }

    fn ipc_list_templates(
        window: &tauri::WebviewWindow<MockRuntime>,
        binding_gen: u64,
        name: Option<&str>,
    ) -> Value {
        let body = json!({
            "bindingGeneration": binding_gen,
            "name": name,
        });
        match ipc_invoke(window, "list_templates", body) {
            Ok(v) => json!({"ok": v}),
            Err(e) => json!({"err": e}),
        }
    }

    fn ipc_resolve_page(
        window: &tauri::WebviewWindow<MockRuntime>,
        binding_gen: u64,
        name: &str,
        kind: &str,
    ) -> Value {
        let body = json!({
            "bindingGeneration": binding_gen,
            "name": name,
            "kind": kind,
        });
        match ipc_invoke(window, "resolve_page", body) {
            Ok(v) => json!({"ok": v}),
            Err(e) => json!({"err": e}),
        }
    }

    fn wait_until(timeout: Duration, cond: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if cond() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        cond()
    }

    fn warm_up_and_wait(
        app: &tauri::App<MockRuntime>,
        slot: &Arc<GraphSlot>,
        timeout: Duration,
    ) -> bool {
        let gen = slot.warm_generation.load(Ordering::Acquire);
        crate::graph::warm_cache_async(app.handle().clone(), "main".into(), Arc::clone(slot), gen);
        wait_until(timeout, || slot.warm_done.load(Ordering::Acquire))
    }

    /// Spawn a batch of asks on threads sharing ONE `wait_window` deadline.
    /// Every ask waits for thread start and then either completion or counter
    /// quiescence (`quiet_ms`) so per-ask counters always capture the ask's own
    /// reads (never snapshotted before the ask starts).
    /// Returns `(held_answers, pending_receivers, per_ask_counters)` where each
    /// answer is either `Some((value, extra_hold_stood, name_work))` if it arrived
    /// within the window, or `None` (`"wait"`).
    fn run_shared_held_window<F>(
        asks: Vec<F>,
        wait_window: Duration,
        other_hold_file: Option<&Path>,
        quiet_ms: u64,
    ) -> Vec<(
        Option<(Value, bool, (usize, usize))>,
        Option<mpsc::Receiver<(Value, bool, (usize, usize))>>,
        Value,
    )>
    where
        F: FnOnce() -> Value + Send + 'static,
    {
        settle_counters(80);
        let deadline = Instant::now() + wait_window;
        let mut rxs: Vec<(mpsc::Receiver<(Value, bool, (usize, usize))>, Value)> =
            Vec::with_capacity(asks.len());
        for ask in asks {
            let before = CounterSnap::now();
            let (tx, rx) = mpsc::channel();
            let started = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let started_child = Arc::clone(&started);
            let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let done_child = Arc::clone(&done);
            let hold_copy = other_hold_file.map(Path::to_path_buf);
            std::thread::spawn(move || {
                started_child.store(true, Ordering::Release);
                let (wnr0, nir0) = cost_counters::name_work();
                let v = ask();
                let (wnr1, nir1) = cost_counters::name_work();
                let stood = hold_copy.as_ref().is_some_and(|p| p.exists());
                done_child.store(true, Ordering::Release);
                let _ = tx.send((v, stood, (wnr1 - wnr0, nir1 - nir0)));
            });
            let start_cap = Instant::now() + Duration::from_secs(2);
            while !started.load(Ordering::Acquire) && Instant::now() < start_cap {
                std::thread::sleep(Duration::from_millis(1));
            }
            // Wait until either the ask completed OR global read counters stayed
            // quiescent for `quiet_ms` (capped at 15 s / window deadline), so even
            // large corpus scans finish before snapshotting and never spill into
            // the next ask's counter delta.
            let cap = (Instant::now() + Duration::from_secs(15)).min(deadline);
            let quiet_target = Duration::from_millis(quiet_ms);
            let mut last_snap = CounterSnap::now();
            let mut quiet_since = Instant::now();
            while Instant::now() < cap && !done.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(10));
                let cur = CounterSnap::now();
                if cur.full_reads != last_snap.full_reads
                    || cur.store_reads != last_snap.store_reads
                    || cur.readdir != last_snap.readdir
                    || cur.preamble_reads != last_snap.preamble_reads
                    || cur.listing_stamps != last_snap.listing_stamps
                {
                    last_snap = cur;
                    quiet_since = Instant::now();
                } else if quiet_since.elapsed() >= quiet_target {
                    break;
                }
            }
            let delta = CounterSnap::now().delta(before);
            rxs.push((rx, delta));
        }

        let mut results: Vec<Option<(Value, bool, (usize, usize))>> = vec![None; rxs.len()];
        loop {
            let mut all_done = true;
            for (i, (rx, _)) in rxs.iter().enumerate() {
                if results[i].is_none() {
                    match rx.try_recv() {
                        Ok(ans) => results[i] = Some(ans),
                        Err(mpsc::TryRecvError::Empty) => all_done = false,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            panic!("ask thread {i} panicked/disconnected")
                        }
                    }
                }
            }
            if all_done || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        results
            .into_iter()
            .zip(rxs)
            .map(|(res, (rx, mut delta))| {
                if let Some((_, _, (wnr, nir))) = &res {
                    delta["written_name_request"] = json!(wnr);
                    delta["name_index_read"] = json!(nir);
                }
                if res.is_some() {
                    (res, None, delta)
                } else {
                    (None, Some(rx), delta)
                }
            })
            .collect()
    }

    /// Build the A1 checkpoint fixture (checkpoint has Daily=OLD; disk edited to Tomorrow=NEW).
    fn build_a1_fixture() -> (tempfile::TempDir, PathBuf, PathBuf, Vec<u8>) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("graph");
        make_dirs(&root);
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        let tpl = root.join("pages/Templates.md");
        std::fs::write(&tpl, "- Daily\n  template:: Daily\n  - OLD body\n").unwrap();
        let ckpt = dir.path().join("launch.bin");
        let opts = OpenOptions {
            watch: WatchMode::Poll,
            launch_checkpoint: Some(ckpt.clone()),
            ..Default::default()
        };
        let store = Store::open(&root, opts).unwrap().0;
        store.whole_graph_reconciled().unwrap();
        assert!(
            matches!(
                store.write_checkpoint_now(),
                Some(CheckpointWrite::Written { .. })
            ),
            "A1 fixture checkpoint must be written"
        );
        store.close();
        drop(store);
        let saved_ckpt = std::fs::read(&ckpt).unwrap();
        // Ensure disk edit happens after checkpoint mtime.
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(&tpl, "- Tomorrow\n  template:: Tomorrow\n  - NEW body\n").unwrap();
        (dir, root, ckpt, saved_ckpt)
    }

    fn record_a1_variant(
        cases: &mut Vec<Value>,
        group: &str,
        race_hold_name: Option<&str>,
        do_warm: bool,
        wait_window: Duration,
    ) {
        let (_dir, root, ckpt, saved_ckpt) = build_a1_fixture();
        std::fs::write(&ckpt, &saved_ckpt).unwrap();
        let diff_hold = root.join(".tine-test-pause-launch-diff");
        std::fs::write(&diff_hold, "").unwrap();
        let race_hold = race_hold_name.map(|n| {
            let p = root.join(n);
            std::fs::write(&p, "").unwrap();
            p
        });

        let (app, window, slot) = open_bound(&root, Some(ckpt));
        // Wait until checkpoint is served while launch diff is still held.
        let served_view = slot.store.whole_graph().expect("checkpoint served view");
        let ready_before = slot.store.is_graph_ready();
        assert!(
            matches!(ready_before, Ok(false)),
            "{group}: precondition failed: graph already ready ({ready_before:?})"
        );
        let served_str = serde_json::to_string(&view_templates(&served_view, None)).unwrap();
        assert!(
            served_str.contains("OLD body") && !served_str.contains("NEW body"),
            "{group}: precondition failed: served checkpoint does not hold OLD body: {served_str}"
        );
        drop(served_view);

        if do_warm {
            assert!(
                warm_up_and_wait(&app, &slot, Duration::from_secs(30)),
                "{group}: precondition failed: warm_done did not flip true within 30s"
            );
        }
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        assert_eq!(
            warm_done, do_warm,
            "{group}: precondition failed: warm_done={warm_done}, expected {do_warm}"
        );
        assert!(
            matches!(slot.store.is_graph_ready(), Ok(false)),
            "{group}: precondition failed: ready flipped before asks"
        );
        if let Some(ref rh) = race_hold {
            assert!(rh.exists(), "{group}: race hold missing before ask");
        }

        let bgen = slot.binding_generation;
        let names = ["Daily", "Tomorrow"];
        let asks: Vec<Box<dyn FnOnce() -> Value + Send>> = names
            .iter()
            .map(|&name| {
                let w = window.clone();
                Box::new(move || ipc_list_templates(&w, bgen, Some(name)))
                    as Box<dyn FnOnce() -> Value + Send>
            })
            .collect();

        let held_out = run_shared_held_window(asks, wait_window, race_hold.as_deref(), 150);

        // N2 amendment: release the launch-diff hold BEFORE the race holds.
        std::fs::remove_file(&diff_hold).unwrap();
        slot.store
            .whole_graph_reconciled()
            .expect("reconciled after launch-diff release");

        let mut final_answers: Vec<(Value, Value, bool, Value)> = Vec::new();
        for (i, (res, pending_rx, counters)) in held_out.into_iter().enumerate() {
            let name = names[i];
            let (held_val, then_val, other_stood) = match (res, pending_rx) {
                (Some((v, stood, _)), None) => {
                    // Already answered while held; record `then` from Ready.
                    let after = ipc_list_templates(&window, bgen, Some(name));
                    (sanitize(v, &root), sanitize(after, &root), stood)
                }
                (None, Some(rx)) => {
                    let (v, stood, _) = rx
                        .recv_timeout(Duration::from_secs(30))
                        .expect("ask did not finish within 30s after launch-diff release");
                    (json!("wait"), sanitize(v, &root), stood)
                }
                _ => unreachable!(),
            };
            if race_hold.is_some() {
                assert!(
                other_stood,
                "{group}_{name}: precondition failed: other arm's hold did not stand when answer arrived"
            );
            }
            final_answers.push((held_val, then_val, other_stood, counters));
        }

        if let Some(ref rh) = race_hold {
            let _ = std::fs::remove_file(rh);
        }
        slot.store.close();

        // Expected unit values (exact): held="wait", then=Ready's answer (Daily=[], Tomorrow=NEW body).
        let expected_ready = [json!({"ok": []}), final_answers[1].1.clone()];
        assert!(
            expected_ready[1].to_string().contains("NEW body"),
            "{group}: Ready Tomorrow must contain NEW body: {}",
            expected_ready[1]
        );
        assert_eq!(
            final_answers[0].1,
            json!({"ok": []}),
            "{group}: Ready Daily must be []"
        );

        for (i, (held_val, then_val, other_stood, counters)) in
            final_answers.into_iter().enumerate()
        {
            let name = names[i];
            cases.push(json!({
            "id": format!("{group}_{name}"),
            "group": group,
            "precondition_ok": true,
            "precondition_detail": format!("served_ckpt=true ready=false warm_done={warm_done} other_hold_stood={other_stood}"),
            "warm_done": warm_done,
            "other_hold_stood": other_stood,
            "held": held_val,
            "then": then_val,
            "counters": counters,
            "expected_tag": "D1",
            "expected_unit": {
                "held": "wait",
                "then": expected_ready[i],
            }
        }));
        }
    }

    fn record_a2_fixture(
        cases: &mut Vec<Value>,
        label: &str,
        src_graph: &Path,
        template_names: &[&str],
        wait_window: Duration,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("graph");
        copy_tree(src_graph, &root);
        let hold = root.join(".tine-test-pause-load");
        std::fs::write(&hold, "").unwrap();

        let (_app, window, slot) = open_bound(&root, None);
        assert!(
            matches!(slot.store.is_graph_ready(), Ok(false)),
            "A2_{label}: precondition failed: load not held"
        );
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        let asks: Vec<Box<dyn FnOnce() -> Value + Send>> = template_names
            .iter()
            .map(|&name| {
                let w = window.clone();
                let n = name.to_owned();
                Box::new(move || ipc_list_templates(&w, bgen, Some(&n)))
                    as Box<dyn FnOnce() -> Value + Send>
            })
            .collect();
        let held_out = run_shared_held_window(asks, wait_window, None, 150);
        assert!(
            matches!(slot.store.is_graph_ready(), Ok(false)),
            "A2_{label}: precondition failed: load became ready during held window"
        );

        std::fs::remove_file(&hold).unwrap();
        slot.store.whole_graph_reconciled().unwrap();

        for (i, (res, pending_rx, counters)) in held_out.into_iter().enumerate() {
            let name = template_names[i];
            let (held_val, then_val) = match (res, pending_rx) {
                (Some((v, _, _)), None) => {
                    let after = ipc_list_templates(&window, bgen, Some(name));
                    (sanitize(v, &root), sanitize(after, &root))
                }
                (None, Some(rx)) => {
                    let (v, _, _) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                    (json!("wait"), sanitize(v, &root))
                }
                _ => unreachable!(),
            };
            cases.push(json!({
                "id": format!("A2_{label}_{name}"),
                "group": "A2",
                "precondition_ok": true,
                "precondition_detail": "first_view_pending=true load_held=true",
                "warm_done": warm_done,
                "held": held_val,
                "then": then_val.clone(),
                "counters": counters,
                "budget": { "kind": "tpl_before_view" },
                "expected_tag": "D-FT",
                "expected_unit": {
                    "held": "wait",
                    "then": then_val,
                }
            }));
        }
        slot.store.close();
    }

    fn record_a3_f3(cases: &mut Vec<Value>, wait_window: Duration) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("graph");
        make_dirs(&root);
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        // F3 layout: blank journals/2026_01_02.md and the only Daily in pages/2026_01_02.md.
        std::fs::write(root.join("journals/2026_01_02.md"), "").unwrap();
        std::fs::write(
            root.join("pages/2026_01_02.md"),
            "- stray\n  template:: Daily\n  - from stray\n",
        )
        .unwrap();
        let hold = root.join(".tine-test-pause-load");
        std::fs::write(&hold, "").unwrap();

        let (_app, window, slot) = open_bound(&root, None);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        let w = window.clone();
        let asks: Vec<Box<dyn FnOnce() -> Value + Send>> = vec![Box::new(move || {
            ipc_list_templates(&w, bgen, Some("Daily"))
        })];
        let mut held_out = run_shared_held_window(asks, wait_window, None, 150);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));

        std::fs::remove_file(&hold).unwrap();
        let ready_view = slot.store.whole_graph_reconciled().unwrap();
        assert!(
            view_templates(&ready_view, Some("Daily")).is_empty(),
            "A3: precondition failed: Ready view must leave stray Daily out"
        );
        drop(ready_view);

        let (res, pending_rx, counters) = held_out.pop().unwrap();
        let (held_val, then_val) = match (res, pending_rx) {
            (Some((v, _, _)), None) => {
                let after = ipc_list_templates(&window, bgen, Some("Daily"));
                (sanitize(v, &root), sanitize(after, &root))
            }
            (None, Some(rx)) => {
                let (v, _, _) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                (json!("wait"), sanitize(v, &root))
            }
            _ => unreachable!(),
        };
        slot.store.close();

        cases.push(json!({
            "id": "A3_f3_stray_daily",
            "group": "A3",
            "precondition_ok": true,
            "precondition_detail": "blank_journal=true stray_page=true ready_daily_empty=true",
            "warm_done": warm_done,
            "held": held_val,
            "then": then_val,
            "counters": counters,
            "budget": { "kind": "tpl_before_view" },
            "expected_tag": "D7",
            "expected_unit": {
                "held": "wait",
                "then": {"ok": []},
            }
        }));
    }

    fn record_a4_duplicate(
        cases: &mut Vec<Value>,
        label: &str,
        src_graph: &Path,
        wait_window: Duration,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("graph");
        copy_tree(src_graph, &root);
        let hold = root.join(".tine-test-pause-load");
        std::fs::write(&hold, "").unwrap();

        let (_app, window, slot) = open_bound(&root, None);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        let w = window.clone();
        let asks: Vec<Box<dyn FnOnce() -> Value + Send>> = vec![Box::new(move || {
            ipc_list_templates(&w, bgen, Some("weekly"))
        })];
        let mut held_out = run_shared_held_window(asks, wait_window, None, 150);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));

        std::fs::remove_file(&hold).unwrap();
        slot.store.whole_graph_reconciled().unwrap();

        let (res, pending_rx, counters) = held_out.pop().unwrap();
        let (held_val, then_val) = match (res, pending_rx) {
            (Some((v, _, _)), None) => {
                let after = ipc_list_templates(&window, bgen, Some("weekly"));
                (sanitize(v, &root), sanitize(after, &root))
            }
            (None, Some(rx)) => {
                let (v, _, _) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                (json!("wait"), sanitize(v, &root))
            }
            _ => unreachable!(),
        };
        slot.store.close();

        cases.push(json!({
            "id": format!("A4_{label}_weekly"),
            "group": "A4",
            "precondition_ok": true,
            "precondition_detail": "load_held=true duplicate_name=weekly",
            "warm_done": warm_done,
            "held": held_val,
            "then": then_val,
            "counters": counters,
        }));
    }

    fn record_a5_after_ready(
        cases: &mut Vec<Value>,
        label: &str,
        src_graph: &Path,
        names: &[&str],
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("graph");
        copy_tree(src_graph, &root);
        let (_app, window, slot) = open_bound(&root, None);
        slot.store.whole_graph_reconciled().unwrap();
        assert!(
            matches!(slot.store.is_graph_ready(), Ok(true)),
            "A5_{label}: precondition failed: graph not ready"
        );
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        for &name in names {
            let before = CounterSnap::now();
            let ans = sanitize(ipc_list_templates(&window, bgen, Some(name)), &root);
            let delta = CounterSnap::now().delta(before);
            cases.push(json!({
                "id": format!("A5_{label}_{name}"),
                "group": "A5",
                "precondition_ok": true,
                "precondition_detail": "is_graph_ready=true",
                "warm_done": warm_done,
                "result": ans,
                "counters": delta,
                "budget": { "kind": "tpl_after_ready" },
            }));
        }
        slot.store.close();
    }

    fn record_a5b_decode_then_serve(cases: &mut Vec<Value>, wait_window: Duration) {
        let (_dir, root, ckpt, saved_ckpt) = build_a1_fixture();
        std::fs::write(&ckpt, &saved_ckpt).unwrap();
        let load_hold = root.join(".tine-test-pause-load");
        let diff_hold = root.join(".tine-test-pause-launch-diff");
        std::fs::write(&load_hold, "").unwrap();
        std::fs::write(&diff_hold, "").unwrap();

        let (_app, window, slot) = open_bound(&root, Some(ckpt));
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        // Ask starts BEFORE serve (.tine-test-pause-load stands); once the ask thread
        // has started, sleep 50 ms then release load_hold so checkpoint decodes & serves
        // while diff_hold still stands.
        settle_counters(80);
        let before = CounterSnap::now();
        let (tx, rx) = mpsc::channel();
        let started = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let started_child = Arc::clone(&started);
        let w = window.clone();
        std::thread::spawn(move || {
            started_child.store(true, Ordering::Release);
            let _ = tx.send(ipc_list_templates(&w, bgen, Some("Tomorrow")));
        });
        assert!(
            wait_until(Duration::from_secs(2), || started.load(Ordering::Acquire)),
            "A5b: ask thread did not start before serve"
        );
        std::thread::sleep(Duration::from_millis(50));
        std::fs::remove_file(&load_hold).unwrap();
        // Wait until checkpoint is served (whole_graph returns) while diff_hold stands.
        let _ = slot.store.whole_graph().expect("checkpoint served");
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));

        let held_ans = match rx.recv_timeout(wait_window) {
            Ok(v) => Some(sanitize(v, &root)),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("A5b ask panicked"),
        };
        let delta = CounterSnap::now().delta(before);

        std::fs::remove_file(&diff_hold).unwrap();
        slot.store.whole_graph_reconciled().unwrap();
        let (held_val, then_val) = match held_ans {
            Some(v) => (
                v,
                sanitize(ipc_list_templates(&window, bgen, Some("Tomorrow")), &root),
            ),
            None => {
                let v = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                (json!("wait"), sanitize(v, &root))
            }
        };
        slot.store.close();

        cases.push(json!({
            "id": "A5b_warm_decode_then_serve",
            "group": "A5b",
            "precondition_ok": true,
            "precondition_detail": "started_before_serve=true served_while_diff_held=true",
            "warm_done": warm_done,
            "held": held_val,
            "then": then_val.clone(),
            "counters": delta,
            "budget": { "kind": "tpl_before_view" },
            "expected_tag": "D-FT",
            "expected_unit": {
                "held": "wait",
                "then": then_val,
            }
        }));
    }

    fn record_a6_claimed_day(cases: &mut Vec<Value>, wait_window: Duration) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("graph");
        make_dirs(&root);
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        std::fs::write(root.join("journals/2026_06_12.md"), "- claimed day\n").unwrap();
        let hold = root.join(".tine-test-pause-load");
        std::fs::write(&hold, "").unwrap();

        let (_app, window, slot) = open_bound(&root, None);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        let w = window.clone();
        let asks: Vec<Box<dyn FnOnce() -> Value + Send>> = vec![Box::new(move || {
            ipc_resolve_page(&w, bgen, "Jun 12th, 2026", "journal")
        })];
        let mut out = run_shared_held_window(asks, wait_window, None, 150);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));

        std::fs::remove_file(&hold).unwrap();
        slot.store.whole_graph_reconciled().unwrap();
        let (res, pending_rx, counters) = out.pop().unwrap();
        let (held_val, then_val) = match (res, pending_rx) {
            (Some((v, _, _)), None) => (
                sanitize(v, &root),
                sanitize(
                    ipc_resolve_page(&window, bgen, "Jun 12th, 2026", "journal"),
                    &root,
                ),
            ),
            (None, Some(rx)) => {
                let (v, _, _) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                (json!("wait"), sanitize(v, &root))
            }
            _ => unreachable!(),
        };
        slot.store.close();

        cases.push(json!({
            "id": "A6_claimed_day",
            "group": "A6",
            "precondition_ok": true,
            "precondition_detail": "load_held=true journal_exists=true",
            "warm_done": warm_done,
            "held": held_val,
            "then": then_val,
            "counters": counters,
        }));
    }

    fn record_a7_unreadable_alt_journal(cases: &mut Vec<Value>, wait_window: Duration) {
        #[cfg(unix)]
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("graph");
        make_dirs(&root);
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        let alt = root.join("journals/2026-06-15.md");
        std::fs::write(&alt, "- alt name\n").unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&alt, std::fs::Permissions::from_mode(0o000)).unwrap();
        let hold = root.join(".tine-test-pause-load");
        std::fs::write(&hold, "").unwrap();

        let (_app, window, slot) = open_bound(&root, None);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        let w = window.clone();
        let asks: Vec<Box<dyn FnOnce() -> Value + Send>> = vec![Box::new(move || {
            ipc_resolve_page(&w, bgen, "Jun 15th, 2026", "journal")
        })];
        let mut out = run_shared_held_window(asks, wait_window, None, 150);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));

        #[cfg(unix)]
        std::fs::set_permissions(&alt, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::remove_file(&hold).unwrap();
        slot.store.whole_graph_reconciled().unwrap();
        let (res, pending_rx, counters) = out.pop().unwrap();
        let (held_val, then_val) = match (res, pending_rx) {
            (Some((v, _, _)), None) => (
                sanitize(v, &root),
                sanitize(
                    ipc_resolve_page(&window, bgen, "Jun 15th, 2026", "journal"),
                    &root,
                ),
            ),
            (None, Some(rx)) => {
                let (v, _, _) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                (json!("wait"), sanitize(v, &root))
            }
            _ => unreachable!(),
        };
        slot.store.close();

        cases.push(json!({
            "id": "A7_unreadable_alt_journal",
            "group": "A7",
            "precondition_ok": true,
            "precondition_detail": "load_held=true alt_chmod_000=true",
            "warm_done": warm_done,
            "held": held_val,
            "then": then_val,
            "counters": counters,
        }));
    }

    fn record_a8_retitled_from_day(cases: &mut Vec<Value>, wait_window: Duration) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("graph");
        make_dirs(&root);
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        let page = root.join("pages/DayHolder.md");
        std::fs::write(&page, "title:: Jun 16th, 2026\n\n- was day\n").unwrap();
        let hold = root.join(".tine-test-pause-load");
        std::fs::write(&hold, "").unwrap();

        let (_app, window, slot) = open_bound(&root, None);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        let w = window.clone();
        let asks: Vec<Box<dyn FnOnce() -> Value + Send>> = vec![Box::new(move || {
            ipc_resolve_page(&w, bgen, "Jun 16th, 2026", "journal")
        })];
        let mut out = run_shared_held_window(asks, wait_window, None, 150);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));

        // Retitle away from the day title before releasing Ready.
        std::fs::write(&page, "title:: Ordinary Now\n\n- no longer day\n").unwrap();
        std::fs::remove_file(&hold).unwrap();
        slot.store.whole_graph_reconciled().unwrap();

        let (res, pending_rx, counters) = out.pop().unwrap();
        let (held_val, then_val) = match (res, pending_rx) {
            (Some((v, _, _)), None) => (
                sanitize(v, &root),
                sanitize(
                    ipc_resolve_page(&window, bgen, "Jun 16th, 2026", "journal"),
                    &root,
                ),
            ),
            (None, Some(rx)) => {
                let (v, _, _) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                (json!("wait"), sanitize(v, &root))
            }
            _ => unreachable!(),
        };
        slot.store.close();

        cases.push(json!({
            "id": "A8_retitled_from_day",
            "group": "A8",
            "precondition_ok": true,
            "precondition_detail": "load_held=true retitled_before_ready=true",
            "warm_done": warm_done,
            "held": held_val,
            "then": then_val,
            "counters": counters,
        }));
    }

    fn record_a9_realistic10k_cost(
        cases: &mut Vec<Value>,
        realistic_copy: &Path,
        wait_window: Duration,
    ) {
        // 1. Unclaimed day before the view (should answer immediately with 0 full_reads, 0 preamble_reads).
        settle_counters(150);
        let hold = realistic_copy.join(".tine-test-pause-load");
        std::fs::write(&hold, "").unwrap();
        let (_app, window, slot) = open_bound(realistic_copy, None);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        let w1 = window.clone();
        let asks1: Vec<Box<dyn FnOnce() -> Value + Send>> = vec![Box::new(move || {
            ipc_resolve_page(&w1, bgen, "Dec 31st, 2099", "journal")
        })];
        let mut out1 = run_shared_held_window(asks1, wait_window, None, 200);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        let (res1, _pending1, delta) = out1.pop().unwrap();
        let ans = match res1 {
            Some((v, _, _)) => sanitize(v, realistic_copy),
            None => json!("wait"),
        };
        // Close BEFORE removing `.tine-test-pause-load` so `tine-graph-load` sees
        // `cancelled == true` immediately and performs 0 readdirs on teardown (P2).
        slot.store.close();
        std::fs::remove_file(&hold).unwrap();
        settle_counters(150);

        cases.push(json!({
            "id": "A9_realistic10k_unclaimed_day",
            "group": "A9",
            "precondition_ok": true,
            "precondition_detail": "load_held=true realistic10k=true",
            "warm_done": warm_done,
            "result": ans,
            "counters": delta,
            "budget": { "kind": "day_before_view" },
        }));

        // 2. H9 amendment: page-kind non-date name before the view on realistic10k (0 preamble_reads, 0 readdir).
        // Bracket only the ask's own reads via `run_shared_held_window` (P2), never the whole 30 s window.
        std::fs::write(&hold, "").unwrap();
        let (_app2, window2, slot2) = open_bound(realistic_copy, None);
        assert!(matches!(slot2.store.is_graph_ready(), Ok(false)));
        let warm_done2 = slot2.warm_done.load(Ordering::Acquire);
        let bgen2 = slot2.binding_generation;

        let w2 = window2.clone();
        let asks: Vec<Box<dyn FnOnce() -> Value + Send>> = vec![Box::new(move || {
            ipc_resolve_page(&w2, bgen2, "NonExistentPageXyz", "page")
        })];
        let mut out2 = run_shared_held_window(asks, wait_window, None, 200);
        assert!(matches!(slot2.store.is_graph_ready(), Ok(false)));

        std::fs::remove_file(&hold).unwrap();
        slot2.store.whole_graph_reconciled().unwrap();
        let (res2, pending_rx2, delta2) = out2.pop().unwrap();
        let (held2, then2) = match (res2, pending_rx2) {
            (Some((v, _, _)), None) => (
                sanitize(v, realistic_copy),
                sanitize(
                    ipc_resolve_page(&window2, bgen2, "NonExistentPageXyz", "page"),
                    realistic_copy,
                ),
            ),
            (None, Some(rx)) => {
                let (v, _, _) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                (json!("wait"), sanitize(v, realistic_copy))
            }
            _ => unreachable!(),
        };
        slot2.store.close();
        settle_counters(100);

        cases.push(json!({
            "id": "A9_realistic10k_page_nondate_h9",
            "group": "A9",
            "precondition_ok": true,
            "precondition_detail": "load_held=true realistic10k=true h9_nondate_page=true",
            "warm_done": warm_done2,
            "held": held2,
            "then": then2,
            "counters": delta2,
            "budget": { "kind": "page_nondate_before_view" },
        }));
    }

    fn record_a10_today_tomorrow(cases: &mut Vec<Value>) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("graph");
        make_dirs(&root);
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        let hold = root.join(".tine-test-pause-load");
        std::fs::write(&hold, "").unwrap();

        let (_app, window, slot) = open_bound(&root, None);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        let today = JournalDate::today();
        let tomorrow = today.add_days(1);
        for (tag, day) in [("today", today), ("tomorrow", tomorrow)] {
            let title = day.title();
            let stem = day.file_stem();
            let before = CounterSnap::now();
            let raw = ipc_resolve_page(&window, bgen, &title, "journal");
            let delta = CounterSnap::now().delta(before);
            // Normalize calendar stem to `<TODAY>`/`<TOMORROW>` so the recording is midnight-proof.
            let norm = Value::String(
                serde_json::to_string(&raw)
                    .unwrap()
                    .replace(&stem, &format!("<{}>", tag.to_uppercase())),
            );
            cases.push(json!({
                "id": format!("A10_{tag}"),
                "group": "A10",
                "precondition_ok": true,
                "precondition_detail": "load_held=true",
                "warm_done": warm_done,
                "result": serde_json::from_str::<Value>(norm.as_str().unwrap()).unwrap(),
                "counters": delta,
                "budget": { "kind": "day_before_view" },
            }));
        }
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        slot.store.close();
        std::fs::remove_file(&hold).unwrap();
        settle_counters(80);
    }

    fn record_a11_journal_format_changed(cases: &mut Vec<Value>) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("graph");
        make_dirs(&root);
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        let ckpt = tmp.path().join("launch.bin");
        let opts = OpenOptions {
            watch: WatchMode::Poll,
            launch_checkpoint: Some(ckpt.clone()),
            ..Default::default()
        };
        let s1 = Store::open(&root, opts).unwrap().0;
        s1.whole_graph_reconciled().unwrap();
        assert!(matches!(
            s1.write_checkpoint_now(),
            Some(CheckpointWrite::Written { .. })
        ));
        s1.close();
        drop(s1);

        // Change journal file-name format while closed.
        std::fs::write(
            root.join("logseq/config.edn"),
            "{:journal/file-name-format \"yyyy-MM-dd\"}\n",
        )
        .unwrap();
        let hold = root.join(".tine-test-pause-load");
        std::fs::write(&hold, "").unwrap();

        let (_app, window, slot) = open_bound(&root, Some(ckpt));
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        let before = CounterSnap::now();
        let ans = sanitize(
            ipc_resolve_page(&window, bgen, "Oct 25th, 2026", "journal"),
            &root,
        );
        let delta = CounterSnap::now().delta(before);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        slot.store.close();
        std::fs::remove_file(&hold).unwrap();
        settle_counters(80);

        cases.push(json!({
            "id": "A11_journal_format_changed",
            "group": "A11",
            "precondition_ok": true,
            "precondition_detail": "load_held=true config_differs_from_ckpt=true",
            "warm_done": warm_done,
            "result": ans,
            "counters": delta,
            "budget": { "kind": "day_before_view" },
        }));
    }

    fn record_a12_a13_record_only(cases: &mut Vec<Value>) {
        // Build a checkpoint fixture containing real block references so A12's
        // `block_ref_counts()` is non-empty (P1).
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("graph");
        make_dirs(&root);
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        std::fs::write(
            root.join("pages/Templates.md"),
            "- Daily\n  template:: Daily\n  - body\n",
        )
        .unwrap();
        std::fs::write(
            root.join("pages/RefTarget.md"),
            "- target block\n  id:: 6500aaaa-0000-4000-8000-000000000099\n",
        )
        .unwrap();
        std::fs::write(
        root.join("pages/RefSource.md"),
        "- see ((6500aaaa-0000-4000-8000-000000000099))\n- again ((6500aaaa-0000-4000-8000-000000000099))\n",
    )
    .unwrap();
        let ckpt = dir.path().join("launch.bin");
        let opts = OpenOptions {
            watch: WatchMode::Poll,
            launch_checkpoint: Some(ckpt.clone()),
            ..Default::default()
        };
        let s1 = Store::open(&root, opts).unwrap().0;
        s1.whole_graph_reconciled().unwrap();
        assert!(matches!(
            s1.write_checkpoint_now(),
            Some(CheckpointWrite::Written { .. })
        ));
        s1.close();
        drop(s1);

        let diff_hold = root.join(".tine-test-pause-launch-diff");
        std::fs::write(&diff_hold, "").unwrap();

        let (_app, window, slot) = open_bound(&root, Some(ckpt));
        let served = slot.store.whole_graph().unwrap();
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        // A12: crate-index-5 checkpoint counts (record only, T10 open).
        let counts = served.block_ref_counts();
        let sorted_counts: std::collections::BTreeMap<String, usize> =
            counts.iter().map(|(k, &v)| (k.clone(), v)).collect();
        assert!(
            !sorted_counts.is_empty(),
            "A12: precondition failed: fixture must yield non-empty block_ref_counts"
        );
        drop(served);
        cases.push(json!({
        "id": "A12_checkpoint_counts",
        "group": "A12",
        "precondition_ok": true,
        "precondition_detail": "served_ckpt=true ready=false block_refs_present=true record_only=true",
        "warm_done": warm_done,
        "result": json!(sorted_counts),
    }));

        // A13: switcher-warm-1111 served resolve while launch diff held (record only, T6 open).
        let res = sanitize(ipc_resolve_page(&window, bgen, "Templates", "page"), &root);
        cases.push(json!({
            "id": "A13_switcher_warm_served",
            "group": "A13",
            "precondition_ok": true,
            "precondition_detail": "served_ckpt=true ready=false record_only=true",
            "warm_done": warm_done,
            "result": res,
        }));

        // Remove `.tine-test-pause-launch-diff` BEFORE `store.close()`: `checkpoint.rs:907..926`
        // holds `writer` across that pause loop (without checking `cancelled`), whereas `store.close()`
        // acquires `writer` — closing first deadlocks forever.
        std::fs::remove_file(&diff_hold).unwrap();
        slot.store.close();
        settle_counters(80);
    }

    fn record_a14_a15_failed_load(cases: &mut Vec<Value>) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("graph");
        make_dirs(&root);
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        std::fs::write(
            root.join("pages/Daily.md"),
            "- Daily\n  template:: Daily\n  - from disk\n",
        )
        .unwrap();
        let bad = format!("- {INDEX_PANIC_SENTINEL}\n");
        for i in 0..80 {
            let body = if i % 2 == 0 {
                bad.as_str()
            } else {
                "- ok filler\n"
            };
            std::fs::write(root.join(format!("pages/Page {i:02}.md")), body).unwrap();
        }

        let (_app, window, slot) = open_bound(&root, None);
        assert!(
            wait_until(Duration::from_secs(30), || {
                matches!(slot.store.is_graph_ready(), Err(LoadError::Failed { .. }))
            }),
            "A14/A15: precondition failed: load did not reach Failed state ({:?})",
            slot.store.is_graph_ready()
        );
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        // Exact graph_view error string for this failed load.
        let expected_err = match super::super::graph_view(&slot, Publication::Ready) {
            Err(e) => e,
            Ok(_) => panic!("graph_view must fail on Failed load"),
        };
        let expected_err_val = sanitize(json!({"err": expected_err}), &root);

        // A14: hold graph arm so R0's scan deterministically answers (proving D3),
        // while H has no graph-arm hold and returns graph_view's error string.
        let graph_hold = root.join(".tine-test-pause-template-graph");
        std::fs::write(&graph_hold, "").unwrap();
        let a14_res = sanitize(ipc_list_templates(&window, bgen, Some("Daily")), &root);
        let _ = std::fs::remove_file(&graph_hold);

        cases.push(json!({
            "id": "A14_template_after_failed_load",
            "group": "A14",
            "precondition_ok": true,
            "precondition_detail": "is_graph_ready=Err(Failed)",
            "warm_done": warm_done,
            "result": a14_res,
            "expected_tag": "D3",
            "expected_unit": {
                "result": expected_err_val.clone(),
            }
        }));

        // A15: resolve_page of an unclaimed day after a failed load.
        let a15_res = sanitize(
            ipc_resolve_page(&window, bgen, "Oct 26th, 2026", "journal"),
            &root,
        );
        cases.push(json!({
            "id": "A15_unclaimed_day_after_failed_load",
            "group": "A15",
            "precondition_ok": true,
            "precondition_detail": "is_graph_ready=Err(Failed)",
            "warm_done": warm_done,
            "result": a15_res,
            "expected_tag": "D4",
            "expected_unit": {
                "result": expected_err_val,
            }
        }));

        slot.store.close();
    }

    fn build_synthetic_500(root: &Path) {
        make_dirs(root);
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        for i in 0..500 {
            std::fs::write(
                root.join(format!("pages/Page {i:03}.md")),
                format!("- synthetic page {i}\n"),
            )
            .unwrap();
        }
        std::fs::write(root.join("journals/2026_06_01.md"), "- june 1\n").unwrap();
        std::fs::write(
            root.join("journals/stray-note.md"),
            "- rescued body bytes\n",
        )
        .unwrap();
    }

    fn find_new_page_file(
        root: &Path,
        dir_name: &str,
        before: &std::collections::BTreeSet<String>,
    ) -> Option<(String, String)> {
        let dir = root.join(dir_name);
        if !dir.is_dir() {
            return None;
        }
        let mut added: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| format!("{dir_name}/{}", e.file_name().to_string_lossy()))
            .filter(|rel| !before.contains(rel))
            .collect();
        added.sort();
        added.into_iter().next().map(|rel| {
            let bytes = std::fs::read(root.join(&rel)).unwrap();
            (rel, sha256_hex(&bytes))
        })
    }

    fn list_dir_files(root: &Path, dir_name: &str) -> std::collections::BTreeSet<String> {
        let dir = root.join(dir_name);
        if !dir.is_dir() {
            return Default::default();
        }
        std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| format!("{dir_name}/{}", e.file_name().to_string_lossy()))
            .collect()
    }

    fn record_rescue_cases(cases: &mut Vec<Value>) {
        // A16 (D5): config.edn edited between click and walk (unpublished at live read).
        {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().join("graph");
            build_synthetic_500(&root);
            let data = tmp.path().join("data");
            std::fs::create_dir_all(&data).unwrap();

            let opts = OpenOptions {
                watch: WatchMode::Poll,
                ..Default::default()
            };
            let store = Arc::new(Store::open(&root, opts).unwrap().0);
            store.whole_graph_reconciled().unwrap();
            let host = PageHost::start_for_tests(&store, &data).unwrap();
            let before_files = list_dir_files(&root, "pages");
            let src_bytes = std::fs::read(root.join("journals/stray-note.md")).unwrap();
            let src_sha = sha256_hex(&src_bytes);

            // Edit config.edn on disk; Poll watcher has not polled yet, so live config is still Legacy.
            std::fs::write(
                root.join("logseq/config.edn"),
                "{:file/name-format :triple-lowbar}\n",
            )
            .unwrap();
            assert_eq!(
                store.config().file_name_format,
                FileNameFormat::Legacy,
                "A16: precondition failed: live config already published before walk"
            );

            let before = CounterSnap::now();
            let res = tine_ops::pages::rename_file_to_page(
                &store,
                &host,
                "journals/stray-note.md",
                "Ns/Rescued",
            );
            let delta = CounterSnap::now().delta(before);

            let written = find_new_page_file(&root, "pages", &before_files);
            let src_exists_after = root.join("journals/stray-note.md").exists();
            let src_sha_after = src_exists_after
                .then(|| sha256_hex(&std::fs::read(root.join("journals/stray-note.md")).unwrap()));
            let res_json = match &res {
                Ok(()) => json!({"ok": true}),
                Err(e) => json!({"err": {"kind": format!("{:?}", e.kind()), "msg": e.to_string()}}),
            };
            let write_json = json!({
                "src_sha256_before": src_sha,
                "written_path": written.as_ref().map(|(p, _)| p),
                "written_sha256": written.as_ref().map(|(_, s)| s),
                "src_exists_after": src_exists_after,
                "src_sha256_after": src_sha_after,
            });
            store.close();

            cases.push(json!({
                "id": "A16_rescue_config_before_walk",
                "group": "A16",
                "precondition_ok": true,
                "precondition_detail": "unpublished_at_live_read=true",
                "warm_done": false,
                "result": res_json,
                "write": write_json,
                "counters": delta,
                "budget": { "kind": "rescue" },
                "expected_tag": "D5",
                "expected_unit": {
                    "result": {"ok": true},
                    "write": {
                        "src_sha256_before": src_sha,
                        "written_path": "pages/Ns___Rescued.md",
                        "written_sha256": src_sha,
                        "src_exists_after": false,
                        "src_sha256_after": null,
                    }
                }
            }));
        }

        // A16b (D5b): config.edn published between the walk and the first try (leaf changes).
        {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().join("graph");
            build_synthetic_500(&root);
            let data = tmp.path().join("data");
            std::fs::create_dir_all(&data).unwrap();

            let opts = OpenOptions {
                watch: WatchMode::Poll,
                ..Default::default()
            };
            let store = Arc::new(Store::open(&root, opts).unwrap().0);
            store.whole_graph_reconciled().unwrap();
            let host = Arc::new(PageHost::start_for_tests(&store, &data).unwrap());
            let before_files = list_dir_files(&root, "pages");
            let src_bytes = std::fs::read(root.join("journals/stray-note.md")).unwrap();
            let src_sha = sha256_hex(&src_bytes);

            let hold = root.join(".tine-test-pause-rescue");
            std::fs::write(&hold, "").unwrap();
            let listing_before = cost_counters::snapshot().listing_stamps;

            let (tx, rx) = mpsc::channel();
            let (s_clone, h_clone) = (Arc::clone(&store), Arc::clone(&host));
            std::thread::spawn(move || {
                let r = tine_ops::pages::rename_file_to_page(
                    &s_clone,
                    &h_clone,
                    "journals/stray-note.md",
                    "Ns/Rescued",
                );
                let _ = tx.send(r);
            });

            // Wait until plan_view walked the graph (listing_stamps excludes watcher cycles).
            assert!(
                wait_until(Duration::from_secs(30), || {
                    cost_counters::snapshot().listing_stamps >= listing_before + 500
                }),
                "A16b: precondition failed: rescue did not reach hold after plan_view"
            );
            std::thread::sleep(Duration::from_millis(100));
            assert!(
                matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)),
                "A16b: precondition failed: rescue returned before hold released"
            );

            // Write new config.edn and wait (30s bound) for Poll watcher to publish it.
            std::fs::write(
                root.join("logseq/config.edn"),
                "{:file/name-format :triple-lowbar}\n",
            )
            .unwrap();
            assert!(
                wait_until(Duration::from_secs(30), || {
                    store.config().file_name_format == FileNameFormat::TripleLowbar
                }),
                "A16b: precondition failed: Poll watcher did not publish config.edn within 30s"
            );
            assert!(
                matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)),
                "A16b: precondition failed: rescue returned while hold still stood"
            );

            // Wait for the Poll cycle that published config.edn to finish completely
            // and settle into its 3 s sleep, then snapshot without overwriting any counter (P3).
            settle_counters(150);
            let before_try = CounterSnap::now();
            std::fs::remove_file(&hold).unwrap();
            let res = rx.recv_timeout(Duration::from_secs(30)).unwrap();
            let delta = CounterSnap::now().delta(before_try);

            let written = find_new_page_file(&root, "pages", &before_files);
            let src_exists_after = root.join("journals/stray-note.md").exists();
            let src_sha_after = src_exists_after
                .then(|| sha256_hex(&std::fs::read(root.join("journals/stray-note.md")).unwrap()));
            let res_json = match &res {
                Ok(()) => json!({"ok": true}),
                Err(e) => json!({"err": {"kind": format!("{:?}", e.kind()), "msg": e.to_string()}}),
            };
            let write_json = json!({
                "src_sha256_before": src_sha,
                "written_path": written.as_ref().map(|(p, _)| p),
                "written_sha256": written.as_ref().map(|(_, s)| s),
                "src_exists_after": src_exists_after,
                "src_sha256_after": src_sha_after,
            });
            store.close();
            settle_counters(100);

            cases.push(json!({
            "id": "A16b_rescue_config_published_between_walk_and_try",
            "group": "A16b",
            "precondition_ok": true,
            "precondition_detail": "held_after_walk=true published_before_release=true variant=file_name_format",
            "warm_done": false,
            "result": res_json,
            "write": write_json,
            "counters": delta,
            "budget": { "kind": "rescue" },
            "expected_tag": "D5b",
            "expected_unit": {
                "result": {"err": {"kind": "AlreadyExists", "msg": "a page with that name already exists"}},
                "write": {
                    "src_sha256_before": src_sha,
                    "written_path": null,
                    "written_sha256": null,
                    "src_exists_after": true,
                    "src_sha256_after": src_sha,
                }
            }
        }));
        }

        // A16b (D5b, model §6 case — P4): config.edn gets a new `:pages-directory` published
        // between the walk and the first try.
        {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().join("graph");
            build_synthetic_500(&root);
            std::fs::create_dir_all(root.join("notes")).unwrap();
            let data = tmp.path().join("data");
            std::fs::create_dir_all(&data).unwrap();

            let opts = OpenOptions {
                watch: WatchMode::Poll,
                ..Default::default()
            };
            let store = Arc::new(Store::open(&root, opts).unwrap().0);
            store.whole_graph_reconciled().unwrap();
            let host = Arc::new(PageHost::start_for_tests(&store, &data).unwrap());
            let before_pages = list_dir_files(&root, "pages");
            let before_notes = list_dir_files(&root, "notes");
            let src_bytes = std::fs::read(root.join("journals/stray-note.md")).unwrap();
            let src_sha = sha256_hex(&src_bytes);

            let hold = root.join(".tine-test-pause-rescue");
            std::fs::write(&hold, "").unwrap();
            let listing_before = cost_counters::snapshot().listing_stamps;

            let (tx, rx) = mpsc::channel();
            let (s_clone, h_clone) = (Arc::clone(&store), Arc::clone(&host));
            std::thread::spawn(move || {
                let r = tine_ops::pages::rename_file_to_page(
                    &s_clone,
                    &h_clone,
                    "journals/stray-note.md",
                    "RescuedDir",
                );
                let _ = tx.send(r);
            });

            assert!(
                wait_until(Duration::from_secs(30), || {
                    cost_counters::snapshot().listing_stamps >= listing_before + 500
                }),
                "A16b_pages_dir: precondition failed: rescue did not reach hold after plan_view"
            );
            std::thread::sleep(Duration::from_millis(100));
            assert!(
                matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)),
                "A16b_pages_dir: precondition failed: rescue returned before hold released"
            );

            std::fs::write(
                root.join("logseq/config.edn"),
                "{:pages-directory \"notes\"}\n",
            )
            .unwrap();
            assert!(
            wait_until(Duration::from_secs(30), || {
                store.config().pages_dir == "notes"
            }),
            "A16b_pages_dir: precondition failed: Poll watcher did not publish :pages-directory within 30s"
        );
            assert!(
                matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)),
                "A16b_pages_dir: precondition failed: rescue returned while hold still stood"
            );

            settle_counters(150);
            let before_try = CounterSnap::now();
            std::fs::remove_file(&hold).unwrap();
            let res = rx.recv_timeout(Duration::from_secs(30)).unwrap();
            let delta = CounterSnap::now().delta(before_try);

            let written = find_new_page_file(&root, "pages", &before_pages)
                .or_else(|| find_new_page_file(&root, "notes", &before_notes));
            let src_exists_after = root.join("journals/stray-note.md").exists();
            let src_sha_after = src_exists_after
                .then(|| sha256_hex(&std::fs::read(root.join("journals/stray-note.md")).unwrap()));
            let res_json = match &res {
                Ok(()) => json!({"ok": true}),
                Err(e) => json!({"err": {"kind": format!("{:?}", e.kind()), "msg": e.to_string()}}),
            };
            let write_json = json!({
                "src_sha256_before": src_sha,
                "written_path": written.as_ref().map(|(p, _)| p),
                "written_sha256": written.as_ref().map(|(_, s)| s),
                "src_exists_after": src_exists_after,
                "src_sha256_after": src_sha_after,
            });
            store.close();
            settle_counters(100);

            cases.push(json!({
            "id": "A16b_rescue_pages_dir_published_between_walk_and_try",
            "group": "A16b",
            "precondition_ok": true,
            "precondition_detail": "held_after_walk=true published_before_release=true variant=pages_directory",
            "warm_done": false,
            "result": res_json,
            "write": write_json,
            "counters": delta,
            "budget": { "kind": "rescue" },
            "expected_tag": "D5b",
            "expected_unit": {
                "result": {"err": {"kind": "AlreadyExists", "msg": "a page with that name already exists"}},
                "write": {
                    "src_sha256_before": src_sha,
                    "written_path": null,
                    "written_sha256": null,
                    "src_exists_after": true,
                    "src_sha256_after": src_sha,
                }
            }
        }));
        }

        // A17: rescue, no config change.
        {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().join("graph");
            build_synthetic_500(&root);
            let data = tmp.path().join("data");
            std::fs::create_dir_all(&data).unwrap();
            let store = Arc::new(
                Store::open(
                    &root,
                    OpenOptions {
                        watch: WatchMode::Poll,
                        ..Default::default()
                    },
                )
                .unwrap()
                .0,
            );
            store.whole_graph_reconciled().unwrap();
            let host = PageHost::start_for_tests(&store, &data).unwrap();
            let before_files = list_dir_files(&root, "pages");
            let src_sha = sha256_hex(&std::fs::read(root.join("journals/stray-note.md")).unwrap());

            let before = CounterSnap::now();
            let res = tine_ops::pages::rename_file_to_page(
                &store,
                &host,
                "journals/stray-note.md",
                "FreshRescue",
            );
            let delta = CounterSnap::now().delta(before);

            let written = find_new_page_file(&root, "pages", &before_files);
            let src_exists_after = root.join("journals/stray-note.md").exists();
            let src_sha_after = src_exists_after
                .then(|| sha256_hex(&std::fs::read(root.join("journals/stray-note.md")).unwrap()));
            let res_json = match &res {
                Ok(()) => json!({"ok": true}),
                Err(e) => json!({"err": {"kind": format!("{:?}", e.kind()), "msg": e.to_string()}}),
            };
            store.close();

            cases.push(json!({
                "id": "A17_rescue_no_config_change",
                "group": "A17",
                "precondition_ok": true,
                "precondition_detail": "synthetic_500=true",
                "warm_done": false,
                "result": res_json,
                "write": {
                    "src_sha256_before": src_sha,
                    "written_path": written.as_ref().map(|(p, _)| p),
                    "written_sha256": written.as_ref().map(|(_, s)| s),
                    "src_exists_after": src_exists_after,
                    "src_sha256_after": src_sha_after,
                },
                "counters": delta,
                "budget": { "kind": "rescue" },
            }));
        }

        // A18: rescue onto a taken name, and onto a legacy pages/A:B.md.
        {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().join("graph");
            build_synthetic_500(&root);
            std::fs::write(root.join("pages/A:B.md"), "- legacy colon file\n").unwrap();
            let data = tmp.path().join("data");
            std::fs::create_dir_all(&data).unwrap();
            let store = Arc::new(
                Store::open(
                    &root,
                    OpenOptions {
                        watch: WatchMode::Poll,
                        ..Default::default()
                    },
                )
                .unwrap()
                .0,
            );
            store.whole_graph_reconciled().unwrap();
            let host = PageHost::start_for_tests(&store, &data).unwrap();

            for (cid, target) in [
                ("A18_rescue_taken_name", "Page 001"),
                ("A18_rescue_legacy_colon", "A:B"),
            ] {
                let before_files = list_dir_files(&root, "pages");
                let src_sha =
                    sha256_hex(&std::fs::read(root.join("journals/stray-note.md")).unwrap());
                let before = CounterSnap::now();
                let res = tine_ops::pages::rename_file_to_page(
                    &store,
                    &host,
                    "journals/stray-note.md",
                    target,
                );
                let delta = CounterSnap::now().delta(before);
                let written = find_new_page_file(&root, "pages", &before_files);
                let src_exists_after = root.join("journals/stray-note.md").exists();
                let src_sha_after = src_exists_after.then(|| {
                    sha256_hex(&std::fs::read(root.join("journals/stray-note.md")).unwrap())
                });
                let res_json = match &res {
                    Ok(()) => json!({"ok": true}),
                    Err(e) => {
                        json!({"err": {"kind": format!("{:?}", e.kind()), "msg": e.to_string()}})
                    }
                };
                cases.push(json!({
                    "id": cid,
                    "group": "A18",
                    "precondition_ok": true,
                    "precondition_detail": format!("target={target}"),
                    "warm_done": false,
                    "result": res_json,
                    "write": {
                        "src_sha256_before": src_sha,
                        "written_path": written.as_ref().map(|(p, _)| p),
                        "written_sha256": written.as_ref().map(|(_, s)| s),
                        "src_exists_after": src_exists_after,
                        "src_sha256_after": src_sha_after,
                    },
                    "counters": delta,
                }));
            }
            store.close();
        }
    }

    fn record_a19(cases: &mut Vec<Value>, wait_window: Duration) {
        // 1. Primary A19 fixture: br3's A19 files + the two H9 title:: day files + 20 filler pages.
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("graph");
        make_dirs(&root);
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        std::fs::write(root.join("journals/2026_10_18.md"), "- yesterday\n").unwrap();
        std::fs::write(
            root.join("pages/Owner.md"),
            "alias:: Oct 19th, 2026\n\n- owns\n",
        )
        .unwrap();
        std::fs::write(
            root.join("pages/Oct 20th, 2026.md"),
            "- a page file named as a day\n",
        )
        .unwrap();
        std::fs::write(root.join("pages/Plain.md"), "- plain\n").unwrap();
        std::fs::write(
            root.join("pages/Titled.md"),
            "title:: Oct 22nd, 2026\n\n- titled day\n",
        )
        .unwrap();
        std::fs::write(
            root.join("pages/Lower.md"),
            "title:: oct 23rd, 2026\n\n- lower titled day\n",
        )
        .unwrap();
        for i in 0..20 {
            std::fs::write(
                root.join(format!("pages/Filler {i:02}.md")),
                format!("- filler {i}\n"),
            )
            .unwrap();
        }

        // 1a. Isolated fresh-launch check for H9 (page-kind non-date name before view, cold cache).
        // Bracket only the ask's own reads via `run_shared_held_window` (P2), never the whole 30 s window.
        {
            settle_counters(150);
            let hold = root.join(".tine-test-pause-load");
            std::fs::write(&hold, "").unwrap();
            let (_app, window, slot) = open_bound(&root, None);
            assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
            let warm_done = slot.warm_done.load(Ordering::Acquire);
            let bgen = slot.binding_generation;

            let w = window.clone();
            let asks: Vec<Box<dyn FnOnce() -> Value + Send>> = vec![Box::new(move || {
                ipc_resolve_page(&w, bgen, "Plain", "page")
            })];
            let mut out = run_shared_held_window(asks, wait_window, None, 200);
            assert!(matches!(slot.store.is_graph_ready(), Ok(false)));

            std::fs::remove_file(&hold).unwrap();
            slot.store.whole_graph_reconciled().unwrap();
            let (res, pending_rx, delta) = out.pop().unwrap();
            let (held_val, then_val) = match (res, pending_rx) {
                (Some((v, _, _)), None) => (
                    sanitize(v, &root),
                    sanitize(ipc_resolve_page(&window, bgen, "Plain", "page"), &root),
                ),
                (None, Some(rx)) => {
                    let (v, _, _) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                    (json!("wait"), sanitize(v, &root))
                }
                _ => unreachable!(),
            };
            slot.store.close();
            settle_counters(100);
            cases.push(json!({
                "id": "A19_h9_isolated_page_Plain",
                "group": "A19",
                "precondition_ok": true,
                "precondition_detail": "load_held=true cold_cache=true h9_nondate_page=true",
                "warm_done": warm_done,
                "held": held_val,
                "then": then_val,
                "counters": delta,
                "budget": { "kind": "page_nondate_before_view" },
            }));
        }

        // 1b. All 12 A19 names x both kinds, before (held, shared 30s window with 120ms stagger for per-ask counters) & after Ready.
        // Mark which (name, kind) are D6 (unclaimed day asked with kind="page": develop waits, unit answers Absent immediately).
        let a19_items: &[(&str, bool)] = &[
            ("Oct 18th, 2026", false), // claimed journal
            ("Oct 19th, 2026", true),  // alias owner of day -> unclaimed day (D6 on page kind)
            ("Oct 20th, 2026", false), // page file named as a day -> claimed
            ("Oct 21st, 2026", true),  // unclaimed day (D6 on page kind)
            ("oct 21st, 2026", true),  // lowercase unclaimed day (D6 on page kind)
            ("2026_10_21", true),      // stem unclaimed day (D6 on page kind)
            ("2026-10-21", true),      // ISO unclaimed day (D6 on page kind)
            ("Oct 22nd, 2026", false), // title:: claimed day (H9 check)
            ("Oct 23rd, 2026", false), // lower title:: claimed day (H9 check)
            ("Owner", false),          // non-date page
            ("Plain", false),          // non-date page
            ("Nobody", false),         // absent non-date
        ];
        let hold = root.join(".tine-test-pause-load");
        std::fs::write(&hold, "").unwrap();
        let (_app, window, slot) = open_bound(&root, None);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        let mut pairs: Vec<(&str, &str, bool)> = Vec::new();
        for &(name, is_unclaimed_day) in a19_items {
            for kind in ["journal", "page"] {
                pairs.push((name, kind, is_unclaimed_day));
            }
        }
        let asks: Vec<Box<dyn FnOnce() -> Value + Send>> = pairs
            .iter()
            .map(|&(name, kind, _)| {
                let w = window.clone();
                Box::new(move || ipc_resolve_page(&w, bgen, name, kind))
                    as Box<dyn FnOnce() -> Value + Send>
            })
            .collect();
        let held_out = run_shared_held_window(asks, wait_window, None, 150);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));

        std::fs::remove_file(&hold).unwrap();
        slot.store.whole_graph_reconciled().unwrap();

        // First drain all held receivers so no background held ask overlaps post-Ready counters.
        let mut drained = Vec::with_capacity(held_out.len());
        for (i, (res, pending_rx, counters_held)) in held_out.into_iter().enumerate() {
            let (name, kind, is_unclaimed_day) = pairs[i];
            let (held_val, then_val) = match (res, pending_rx) {
                (Some((v, _, _)), None) => (
                    sanitize(v, &root),
                    sanitize(ipc_resolve_page(&window, bgen, name, kind), &root),
                ),
                (None, Some(rx)) => {
                    let (v, _, _) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                    (json!("wait"), sanitize(v, &root))
                }
                _ => unreachable!(),
            };
            drained.push((
                name,
                kind,
                is_unclaimed_day,
                held_val,
                then_val,
                counters_held,
            ));
        }

        for (name, kind, is_unclaimed_day, held_val, then_val, counters_held) in drained {
            let is_nondate = matches!(name, "Owner" | "Plain" | "Nobody");
            let budget = if kind == "page" && is_nondate {
                Some(json!({"kind": "page_nondate_before_view"}))
            } else if is_unclaimed_day {
                Some(json!({"kind": "day_before_view"}))
            } else {
                None
            };
            let mut row = json!({
                "id": format!("A19_br3_{kind}_{name}"),
                "group": "A19",
                "precondition_ok": true,
                "precondition_detail": "load_held=true",
                "warm_done": warm_done,
                "held": held_val,
                "then": then_val.clone(),
                "counters": counters_held,
            });
            if let Some(b) = budget {
                row["budget"] = b;
            }
            if kind == "page" && is_unclaimed_day {
                row["expected_tag"] = json!("D6");
                row["expected_unit"] = json!({
                    "held": then_val,
                    "then": then_val,
                });
            }
            cases.push(row);

            // Also record post-Ready resolve with day_after_ready budget for days.
            if !is_nondate {
                let before_ready = CounterSnap::now();
                let after_val = sanitize(ipc_resolve_page(&window, bgen, name, kind), &root);
                let delta_ready = CounterSnap::now().delta(before_ready);
                cases.push(json!({
                    "id": format!("A19_after_ready_{kind}_{name}"),
                    "group": "A19",
                    "precondition_ok": true,
                    "precondition_detail": "is_graph_ready=true",
                    "warm_done": warm_done,
                    "result": after_val,
                    "counters": delta_ready,
                    "budget": { "kind": "day_after_ready" },
                }));
            }
        }
        slot.store.close();

        // 2. md and org fixtures' days (claimed + unclaimed, both kinds).
        for (label, fixture_rel, days) in [
            (
                "md",
                "md",
                &[("Jun 12th, 2026", false), ("Jun 15th, 2026", true)][..],
            ),
            (
                "org",
                "org",
                &[("Jun 12th, 2026", false), ("Jun 15th, 2026", true)][..],
            ),
        ] {
            let tmp_f = tempfile::tempdir().unwrap();
            let froot = tmp_f.path().join("graph");
            copy_tree(&asis_fixtures_dir().join(fixture_rel), &froot);
            let fhold = froot.join(".tine-test-pause-load");
            std::fs::write(&fhold, "").unwrap();
            let (_app, window, slot) = open_bound(&froot, None);
            assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
            let warm_done = slot.warm_done.load(Ordering::Acquire);
            let bgen = slot.binding_generation;

            let mut fpairs: Vec<(&str, &str, bool)> = Vec::new();
            for &(day, is_unclaimed) in days {
                for kind in ["journal", "page"] {
                    fpairs.push((day, kind, is_unclaimed));
                }
            }
            let asks: Vec<Box<dyn FnOnce() -> Value + Send>> = fpairs
                .iter()
                .map(|&(day, kind, _)| {
                    let w = window.clone();
                    Box::new(move || ipc_resolve_page(&w, bgen, day, kind))
                        as Box<dyn FnOnce() -> Value + Send>
                })
                .collect();
            let held_out = run_shared_held_window(asks, wait_window, None, 150);
            assert!(matches!(slot.store.is_graph_ready(), Ok(false)));

            std::fs::remove_file(&fhold).unwrap();
            slot.store.whole_graph_reconciled().unwrap();
            for (i, (res, pending_rx, counters_held)) in held_out.into_iter().enumerate() {
                let (day, kind, is_unclaimed) = fpairs[i];
                let (held_val, then_val) = match (res, pending_rx) {
                    (Some((v, _, _)), None) => (
                        sanitize(v, &froot),
                        sanitize(ipc_resolve_page(&window, bgen, day, kind), &froot),
                    ),
                    (None, Some(rx)) => {
                        let (v, _, _) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                        (json!("wait"), sanitize(v, &froot))
                    }
                    _ => unreachable!(),
                };
                let mut row = json!({
                    "id": format!("A19_{label}_{kind}_{day}"),
                    "group": "A19",
                    "precondition_ok": true,
                    "precondition_detail": format!("fixture={label} load_held=true"),
                    "warm_done": warm_done,
                    "held": held_val,
                    "then": then_val.clone(),
                    "counters": counters_held,
                });
                if is_unclaimed {
                    row["budget"] = json!({"kind": "day_before_view"});
                }
                if kind == "page" && is_unclaimed {
                    row["expected_tag"] = json!("D6");
                    row["expected_unit"] = json!({
                        "held": then_val,
                        "then": then_val,
                    });
                }
                cases.push(row);
            }
            slot.store.close();
        }
    }

    fn page_named_json(res: Result<Option<tine_store::PageRead>, StoreError>) -> Value {
        match res {
            Ok(Some(read)) => json!({
                "some": {
                    "id": read.id.as_str(),
                    "name": read.doc.name,
                    "kind": read.doc.kind,
                    "blocks": read.doc.blocks.len(),
                }
            }),
            Ok(None) => json!("none"),
            Err(e) => json!({"err": format!("{e:?}")}),
        }
    }

    fn record_a20_page_named(
        cases: &mut Vec<Value>,
        label: &str,
        src_graph: &Path,
        queries: &[(&str, bool)],
        wait_window: Duration,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("graph");
        copy_tree(src_graph, &root);
        let hold = root.join(".tine-test-pause-load");
        std::fs::write(&hold, "").unwrap();
        let store = Arc::new(
            Store::open(
                &root,
                OpenOptions {
                    watch: WatchMode::Poll,
                    ..Default::default()
                },
            )
            .unwrap()
            .0,
        );
        assert!(matches!(store.is_graph_ready(), Ok(false)));

        // Before view (held)
        let asks: Vec<Box<dyn FnOnce() -> Value + Send>> = queries
            .iter()
            .map(|&(name, journal)| {
                let s = Arc::clone(&store);
                let n = name.to_owned();
                Box::new(move || {
                    let addr = if journal {
                        tine_names::persisted_journal(&n)
                    } else {
                        tine_names::persisted_page(&n)
                    };
                    page_named_json(s.page_named(&addr))
                }) as Box<dyn FnOnce() -> Value + Send>
            })
            .collect();
        let held_out = run_shared_held_window(asks, wait_window, None, 150);
        assert!(matches!(store.is_graph_ready(), Ok(false)));

        std::fs::remove_file(&hold).unwrap();
        store.whole_graph_reconciled().unwrap();

        // Drain all held receivers before measuring post-Ready counters.
        let mut drained = Vec::with_capacity(held_out.len());
        for (i, (res, pending_rx, counters_held)) in held_out.into_iter().enumerate() {
            let (name, journal) = queries[i];
            let (held_val, then_val) = match (res, pending_rx) {
                (Some((v, _, _)), None) => (v, None),
                (None, Some(rx)) => {
                    let (v, _, _) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                    (json!("wait"), Some(v))
                }
                _ => unreachable!(),
            };
            drained.push((name, journal, held_val, then_val, counters_held));
        }

        for (name, journal, held_val, maybe_then, counters_held) in drained {
            let kind_s = if journal { "journal" } else { "page" };
            let addr = if journal {
                tine_names::persisted_journal(name)
            } else {
                tine_names::persisted_page(name)
            };
            let before_after = CounterSnap::now();
            let after_val = page_named_json(store.page_named(&addr));
            let counters_after = CounterSnap::now().delta(before_after);
            let then_val = maybe_then.unwrap_or_else(|| after_val.clone());

            cases.push(json!({
                "id": format!("A20_{label}_before_{kind_s}_{name}"),
                "group": "A20",
                "precondition_ok": true,
                "precondition_detail": format!("fixture={label} load_held=true"),
                "warm_done": false,
                "held": held_val,
                "then": then_val,
                "counters": counters_held,
                "budget": { "kind": "page_named" },
            }));
            cases.push(json!({
                "id": format!("A20_{label}_after_{kind_s}_{name}"),
                "group": "A20",
                "precondition_ok": true,
                "precondition_detail": format!("fixture={label} is_graph_ready=true"),
                "warm_done": false,
                "result": after_val,
                "counters": counters_after,
                "budget": { "kind": "page_named" },
            }));
        }
        store.close();
    }

    /// Record digest-only checks on an external corpus (`TINE_TEST_GRAPH` / `TINE_ORG_GRAPH`).
    /// Never writes any page name, template name, or body text from the corpus into the output.
    fn record_corpus_digests(
        cases: &mut Vec<Value>,
        tag: &str,
        src_graph: &Path,
        wait_window: Duration,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("graph");
        copy_tree(src_graph, &root);

        // 1. Discover unique template names (at most 3) and 2 existing days from a Ready open.
        let (unique_tpls, sample_days) = {
            let store = Store::open(
                &root,
                OpenOptions {
                    watch: WatchMode::Poll,
                    ..Default::default()
                },
            )
            .unwrap()
            .0;
            let view = store.whole_graph_reconciled().unwrap();
            let all = view.templates();
            let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
            for t in &all {
                *counts.entry(t.name.clone()).or_default() += 1;
            }
            let uniq: Vec<String> = counts
                .into_iter()
                .filter(|(_, c)| *c == 1)
                .map(|(n, _)| n)
                .take(3)
                .collect();
            let mut days: Vec<String> = view
                .journal_content_days()
                .into_iter()
                .take(2)
                .map(|day| day.date().title())
                .collect();
            days.push("Dec 30th, 2099".to_string()); // guaranteed unclaimed day
            store.close();
            (uniq, days)
        };

        // 2. Held launch on corpus copy: templates (D-FT) + unclaimed/claimed days + H9 non-date page.
        let hold = root.join(".tine-test-pause-load");
        std::fs::write(&hold, "").unwrap();
        let (_app, window, slot) = open_bound(&root, None);
        assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
        let warm_done = slot.warm_done.load(Ordering::Acquire);
        let bgen = slot.binding_generation;

        // 2a. Unique templates (digest only!).
        if !unique_tpls.is_empty() {
            let asks: Vec<Box<dyn FnOnce() -> Value + Send>> = unique_tpls
                .iter()
                .map(|name| {
                    let w = window.clone();
                    let n = name.clone();
                    Box::new(move || {
                        let v = ipc_list_templates(&w, bgen, Some(&n));
                        json!({"sha256": canonical_json_sha256(&v)})
                    }) as Box<dyn FnOnce() -> Value + Send>
                })
                .collect();
            let held_out = run_shared_held_window(asks, wait_window, None, 250);
            assert!(matches!(slot.store.is_graph_ready(), Ok(false)));

            std::fs::remove_file(&hold).unwrap();
            slot.store.whole_graph_reconciled().unwrap();

            for (i, (res, pending_rx, counters)) in held_out.into_iter().enumerate() {
                let name = &unique_tpls[i];
                let (held_val, then_val) = match (res, pending_rx) {
                    (Some((v, _, _)), None) => {
                        let after = ipc_list_templates(&window, bgen, Some(name));
                        (v, json!({"sha256": canonical_json_sha256(&after)}))
                    }
                    (None, Some(rx)) => {
                        let (v, _, _) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                        (json!("wait"), v)
                    }
                    _ => unreachable!(),
                };
                cases.push(json!({
                    "id": format!("corpus_{tag}_tpl_{i}"),
                    "group": format!("corpus_{tag}"),
                    "precondition_ok": true,
                    "precondition_detail": "load_held=true digest_only=true",
                    "warm_done": warm_done,
                    "held": held_val,
                    "then": then_val.clone(),
                    "counters": counters,
                    "budget": { "kind": "tpl_before_view" },
                    "expected_tag": "D-FT",
                    "expected_unit": {
                        "held": "wait",
                        "then": then_val,
                    }
                }));
            }
        } else {
            std::fs::remove_file(&hold).unwrap();
        }
        slot.store.close();

        // 2b. Fresh held launch for unclaimed day (both kinds) + H9 non-date page on corpus.
        std::fs::write(&hold, "").unwrap();
        let (_app2, window2, slot2) = open_bound(&root, None);
        assert!(matches!(slot2.store.is_graph_ready(), Ok(false)));
        let bgen2 = slot2.binding_generation;

        let day_asks: Vec<(String, &str, bool)> = sample_days
            .iter()
            .enumerate()
            .flat_map(|(idx, title)| {
                let unclaimed = idx + 1 == sample_days.len();
                vec![
                    (title.clone(), "journal", unclaimed),
                    (title.clone(), "page", unclaimed),
                ]
            })
            .collect();
        let asks2: Vec<Box<dyn FnOnce() -> Value + Send>> = day_asks
            .iter()
            .map(|(title, kind, _)| {
                let w = window2.clone();
                let t = title.clone();
                let k = *kind;
                Box::new(move || {
                    let v = ipc_resolve_page(&w, bgen2, &t, k);
                    json!({"sha256": canonical_json_sha256(&v)})
                }) as Box<dyn FnOnce() -> Value + Send>
            })
            .collect();
        let held_out2 = run_shared_held_window(asks2, wait_window, None, 250);
        assert!(matches!(slot2.store.is_graph_ready(), Ok(false)));

        std::fs::remove_file(&hold).unwrap();
        slot2.store.whole_graph_reconciled().unwrap();
        for (i, (res, pending_rx, counters)) in held_out2.into_iter().enumerate() {
            let (ref title, kind, unclaimed) = day_asks[i];
            let (held_val, then_val) = match (res, pending_rx) {
                (Some((v, _, _)), None) => {
                    let after = ipc_resolve_page(&window2, bgen2, title, kind);
                    (v, json!({"sha256": canonical_json_sha256(&after)}))
                }
                (None, Some(rx)) => {
                    let (v, _, _) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
                    (json!("wait"), v)
                }
                _ => unreachable!(),
            };
            let mut row = json!({
                "id": format!("corpus_{tag}_day_{i}_{kind}"),
                "group": format!("corpus_{tag}"),
                "precondition_ok": true,
                "precondition_detail": "load_held=true digest_only=true",
                "warm_done": false,
                "held": held_val,
                "then": then_val.clone(),
                "counters": counters,
            });
            if unclaimed {
                row["budget"] = json!({"kind": "day_before_view"});
            }
            if kind == "page" && unclaimed {
                row["expected_tag"] = json!("D6");
                row["expected_unit"] = json!({
                    "held": then_val,
                    "then": then_val,
                });
            }
            cases.push(row);
        }
        slot2.store.close();
    }

    #[test]
    #[ignore = "index unit phase-0 harness; run with TINE_INDEX_HARNESS_OUT=<path>"]
    fn index_unit_phase0_record() {
        let out_path = std::env::var("TINE_INDEX_HARNESS_OUT")
            .expect("set TINE_INDEX_HARNESS_OUT to the output JSON path");
        let wait_secs: u64 = std::env::var("TINE_INDEX_WAIT_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_WAIT_SECS);
        let wait_window = Duration::from_secs(wait_secs);

        let mock_graph = Path::new(REPO_ROOT).join("src/mock/graph");
        let asis_fixtures = asis_fixtures_dir();
        let md_fixture = asis_fixtures.join("md");
        let org_fixture = asis_fixtures.join("org");
        let realistic_src = realistic10k_dir();

        let mut cases: Vec<Value> = Vec::new();

        // A1a, A1b, A1c (D1: served checkpoint with disk edited while closed).
        record_a1_variant(
            &mut cases,
            "A1a",
            Some(".tine-test-pause-template-scan"),
            false,
            wait_window,
        );
        record_a1_variant(
            &mut cases,
            "A1b",
            Some(".tine-test-pause-template-graph"),
            false,
            wait_window,
        );
        record_a1_variant(&mut cases, "A1c", None, true, wait_window);

        // A2 (D-FT: settled templates before any view).
        record_a2_fixture(&mut cases, "mock", &mock_graph, &["Absent"], wait_window);
        record_a2_fixture(
            &mut cases,
            "md",
            &md_fixture,
            &["Daily", "Café ☕", "Absent"],
            wait_window,
        );
        record_a2_fixture(
            &mut cases,
            "org",
            &org_fixture,
            &["Daily", "Other", "Absent"],
            wait_window,
        );

        // A3 (D7: F3 stray-day template).
        record_a3_f3(&mut cases, wait_window);

        // A4 (duplicate template name `weekly`).
        record_a4_duplicate(&mut cases, "md", &md_fixture, wait_window);

        // A5 (template after Ready).
        record_a5_after_ready(
            &mut cases,
            "md",
            &md_fixture,
            &["Daily", "weekly", "Absent"],
        );

        // A5b (warm launch, ask during decode, serve during wait).
        record_a5b_decode_then_serve(&mut cases, wait_window);

        // A6, A7, A8.
        record_a6_claimed_day(&mut cases, wait_window);
        record_a7_unreadable_alt_journal(&mut cases, wait_window);
        record_a8_retitled_from_day(&mut cases, wait_window);

        // Copy realistic10k once for A4, A5, A9.
        if realistic_src.is_dir() {
            let r_tmp = tempfile::tempdir().unwrap();
            let r_copy = r_tmp.path().join("realistic10k");
            copy_tree(&realistic_src, &r_copy);
            record_a4_duplicate(&mut cases, "realistic10k", &r_copy, wait_window);
            record_a5_after_ready(
                &mut cases,
                "realistic10k",
                &r_copy,
                &["weekly", "Absent", "Daily"],
            );
            record_a9_realistic10k_cost(&mut cases, &r_copy, wait_window);
        }

        // A10, A11, A12, A13, A14, A15.
        record_a10_today_tomorrow(&mut cases);
        record_a11_journal_format_changed(&mut cases);
        record_a12_a13_record_only(&mut cases);
        record_a14_a15_failed_load(&mut cases);

        // A16, A16b, A17, A18 (rescue).
        record_rescue_cases(&mut cases);

        // A19 (br3 + H9 title:: days + md/org days).
        record_a19(&mut cases, wait_window);

        // A20 (Store::page_named on mock, md, org).
        record_a20_page_named(
            &mut cases,
            "mock",
            &mock_graph,
            &[("Dec 31st, 2099", true), ("Tine", false)],
            wait_window,
        );
        record_a20_page_named(
            &mut cases,
            "md",
            &md_fixture,
            &[
                ("Jun 12th, 2026", true),
                ("Jun 15th, 2026", true),
                ("Tine", false),
                ("Templates", false),
                ("AbsentPage", false),
            ],
            wait_window,
        );
        record_a20_page_named(
            &mut cases,
            "org",
            &org_fixture,
            &[
                ("Jun 12th, 2026", true),
                ("Jun 15th, 2026", true),
                ("A", false),
                ("Templates", false),
                ("AbsentPage", false),
            ],
            wait_window,
        );

        // Optional supplied corpora (digests only; never quote anon-test text).
        if let Ok(path) = std::env::var("TINE_TEST_GRAPH") {
            let p = Path::new(&path);
            if p.is_dir() {
                record_corpus_digests(&mut cases, "test", p, wait_window);
            }
        }
        if let Ok(path) = std::env::var("TINE_ORG_GRAPH") {
            let p = Path::new(&path);
            if p.is_dir() {
                record_corpus_digests(&mut cases, "org", p, wait_window);
            }
        }

        // A21 (P5): cold journey (`e2e-journal-template-cold.mjs` with `E2E_HOLD_LOAD=1`, both launches),
        // recorded on a test-faults binary by `record-a21.mjs` and supplied via `TINE_INDEX_A21_JSON`.
        if let Ok(a21_path) = std::env::var("TINE_INDEX_A21_JSON") {
            let raw = std::fs::read_to_string(&a21_path).expect("read TINE_INDEX_A21_JSON");
            let parsed: Value = serde_json::from_str(&raw).expect("parse TINE_INDEX_A21_JSON");
            let a21_cases = parsed
                .get("cases")
                .and_then(|v| v.as_array())
                .expect("TINE_INDEX_A21_JSON must contain a cases array");
            assert!(
                a21_cases.len() >= 2,
                "TINE_INDEX_A21_JSON must contain both A21 launches (first and second)"
            );
            cases.extend(a21_cases.iter().cloned());
        }

        let doc = json!({
            "schema": "unit-index-phase0-v1",
            "wait_window_secs": wait_secs,
            "cases": cases,
        });
        let out = serde_json::to_string_pretty(&doc).unwrap() + "\n";
        std::fs::write(&out_path, out).unwrap();
    }

    /// Release timing worker for model §8.3 (+ H9 amendment).
    /// Driven by `$W/timing/bench.py` via `TINE_INDEX_BENCH_CELL` and `TINE_INDEX_BENCH_ITERS`.
    #[test]
    #[ignore = "index unit §8.3 timing worker; run via bench.py"]
    fn index_unit_timing_worker() {
        let cell = std::env::var("TINE_INDEX_BENCH_CELL").expect("TINE_INDEX_BENCH_CELL");
        let iters: usize = std::env::var("TINE_INDEX_BENCH_ITERS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);

        let (elapsed_ns, counters) = match cell.as_str() {
            "tpl_after_ready" => {
                let tmp = tempfile::tempdir().unwrap();
                let root = tmp.path().join("graph");
                let src = realistic10k_dir();
                if src.is_dir() {
                    copy_tree(&src, &root);
                } else {
                    build_synthetic_500(&root);
                }
                let (_app, window, slot) = open_bound(&root, None);
                slot.store.whole_graph_reconciled().unwrap();
                assert!(matches!(slot.store.is_graph_ready(), Ok(true)));
                let bgen = slot.binding_generation;

                settle_counters(100);
                let before = CounterSnap::now();
                let t0 = Instant::now();
                for _ in 0..iters {
                    for (name, expect_nonempty) in [
                        ("weekly", src.is_dir()),
                        ("Absent", false),
                        ("Daily", false),
                    ] {
                        let v = ipc_list_templates(&window, bgen, Some(name));
                        let arr = v.get("ok").and_then(|x| x.as_array()).expect("ok array");
                        assert_eq!(!arr.is_empty(), expect_nonempty, "{name}");
                    }
                }
                let ns = t0.elapsed().as_nanos() as u64;
                let delta = CounterSnap::now().delta(before);
                slot.store.close();
                (ns, delta)
            }
            "cold_launch_to_ready" => {
                let tmp = tempfile::tempdir().unwrap();
                let root = tmp.path().join("graph");
                let src = realistic10k_dir();
                if src.is_dir() {
                    copy_tree(&src, &root);
                } else {
                    build_synthetic_500(&root);
                }
                // P6: define a single Daily template on the realistic10k copy so
                // develop's scan reaches the counted file reads (~2N vs ~N).
                std::fs::write(
                    root.join("pages/DailyTemplate.md"),
                    "- Daily\n  template:: Daily\n  - cold launch daily row\n",
                )
                .unwrap();
                settle_counters(100);
                let before = CounterSnap::now();
                let t0 = Instant::now();
                let (_app, window, slot) = open_bound(&root, None);
                let bgen = slot.binding_generation;
                let v = ipc_list_templates(&window, bgen, Some("Daily"));
                let arr = v
                    .get("ok")
                    .and_then(|x| x.as_array())
                    .expect("Daily ok array");
                assert_eq!(arr.len(), 1, "expected 1 Daily template: {v}");
                assert!(
                    v.to_string().contains("cold launch daily row"),
                    "unexpected Daily body: {v}"
                );
                slot.store.whole_graph_reconciled().unwrap();
                assert!(matches!(slot.store.is_graph_ready(), Ok(true)));
                let ns = t0.elapsed().as_nanos() as u64;
                let delta = CounterSnap::now().delta(before);
                slot.store.close();
                (ns, delta)
            }
            "resolve_unclaimed_day_before" => {
                let tmp = tempfile::tempdir().unwrap();
                let root = tmp.path().join("graph");
                make_dirs(&root);
                std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
                for i in 0..50 {
                    std::fs::write(root.join(format!("pages/P{i:02}.md")), format!("- p {i}\n"))
                        .unwrap();
                }
                let hold = root.join(".tine-test-pause-load");
                std::fs::write(&hold, "").unwrap();
                let (_app, window, slot) = open_bound(&root, None);
                assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
                let bgen = slot.binding_generation;
                // Warm the name listing once so per-iter counters are constant across iters.
                let _ = ipc_resolve_page(&window, bgen, "Dec 30th, 2099", "journal");
                settle_counters(80);

                let before = CounterSnap::now();
                let t0 = Instant::now();
                for _ in 0..iters {
                    let v = ipc_resolve_page(&window, bgen, "Dec 31st, 2099", "journal");
                    assert_eq!(
                        v,
                        json!({"ok": {"kind": "absent", "id": "journals/2099_12_31.md"}})
                    );
                }
                let ns = t0.elapsed().as_nanos() as u64;
                let delta = CounterSnap::now().delta(before);
                slot.store.close();
                std::fs::remove_file(&hold).unwrap();
                (ns, delta)
            }
            "resolve_day_after_ready" => {
                let tmp = tempfile::tempdir().unwrap();
                let root = tmp.path().join("graph");
                make_dirs(&root);
                std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
                for i in 0..50 {
                    std::fs::write(root.join(format!("pages/P{i:02}.md")), format!("- p {i}\n"))
                        .unwrap();
                }
                let (_app, window, slot) = open_bound(&root, None);
                slot.store.whole_graph_reconciled().unwrap();
                let bgen = slot.binding_generation;

                settle_counters(80);
                let before = CounterSnap::now();
                let t0 = Instant::now();
                for _ in 0..iters {
                    let v = ipc_resolve_page(&window, bgen, "Dec 31st, 2099", "journal");
                    assert_eq!(
                        v,
                        json!({"ok": {"kind": "absent", "id": "journals/2099_12_31.md"}})
                    );
                }
                let ns = t0.elapsed().as_nanos() as u64;
                let delta = CounterSnap::now().delta(before);
                slot.store.close();
                (ns, delta)
            }
            "page_named_day_before"
            | "page_named_day_after"
            | "page_named_page_before"
            | "page_named_page_after" => {
                let tmp = tempfile::tempdir().unwrap();
                let root = tmp.path().join("graph");
                make_dirs(&root);
                std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
                for i in 0..50 {
                    std::fs::write(
                        root.join(format!("pages/Page {i:03}.md")),
                        format!("- p {i}\n"),
                    )
                    .unwrap();
                }
                let is_before = cell.ends_with("_before");
                let is_day = cell.contains("_day_");
                let hold = root.join(".tine-test-pause-load");
                if is_before {
                    std::fs::write(&hold, "").unwrap();
                }
                let store = Store::open(
                    &root,
                    OpenOptions {
                        watch: WatchMode::Poll,
                        ..Default::default()
                    },
                )
                .unwrap()
                .0;
                if !is_before {
                    store.whole_graph_reconciled().unwrap();
                } else {
                    // Warm listing once outside timed loop for stable per-iter counts.
                    let _ = store
                        .page_named(&tine_names::persisted_journal("Dec 30th, 2099"))
                        .unwrap();
                }

                settle_counters(80);
                let before = CounterSnap::now();
                let t0 = Instant::now();
                for _ in 0..iters {
                    if is_day {
                        let r = store
                            .page_named(&tine_names::persisted_journal("Dec 31st, 2099"))
                            .unwrap();
                        assert!(r.is_none());
                    } else {
                        let r = store
                            .page_named(&tine_names::persisted_page("Page 001"))
                            .unwrap();
                        assert_eq!(r.unwrap().id.as_str(), "pages/Page 001.md");
                    }
                }
                let ns = t0.elapsed().as_nanos() as u64;
                let delta = CounterSnap::now().delta(before);
                store.close();
                if is_before {
                    std::fs::remove_file(&hold).unwrap();
                }
                (ns, delta)
            }
            "rescue_500" => {
                let tmp = tempfile::tempdir().unwrap();
                let root = tmp.path().join("graph");
                build_synthetic_500(&root);
                let data = tmp.path().join("data");
                std::fs::create_dir_all(&data).unwrap();
                let store = Arc::new(
                    Store::open(
                        &root,
                        OpenOptions {
                            watch: WatchMode::Poll,
                            ..Default::default()
                        },
                    )
                    .unwrap()
                    .0,
                );
                store.whole_graph_reconciled().unwrap();
                let host = PageHost::start_for_tests(&store, &data).unwrap();

                settle_counters(80);
                let before = CounterSnap::now();
                let t0 = Instant::now();
                tine_ops::pages::rename_file_to_page(
                    &store,
                    &host,
                    "journals/stray-note.md",
                    "FreshRescue",
                )
                .expect("rescue succeeds");
                let ns = t0.elapsed().as_nanos() as u64;
                let delta = CounterSnap::now().delta(before);
                assert!(root.join("pages/FreshRescue.md").exists());
                store.close();
                (ns, delta)
            }
            other => panic!("unknown bench cell: {other}"),
        };

        let row = json!({
            "cell": cell,
            "iters": iters,
            "elapsed_ns": elapsed_ns,
            "counters": counters,
        });
        println!("BENCH_JSON {}", serde_json::to_string(&row).unwrap());
    }
}

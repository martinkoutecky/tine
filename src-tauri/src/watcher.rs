//! Device watch preference and the transport adapter for one graph window.

use crate::settings::{settings_path, update_settings};
use crate::state::{AppState, GraphSlot};
use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Instant, SystemTime};
use tauri::{Emitter, Manager, State};
use tine_store::{Change, ChangeKind, GraphRev, Origin, SubscriptionEnd, WatchBatch, WatchMode};

/// Above this many changed pages one publication is announced as ONE
/// `graph-changed-bulk` event (master 1229f32fb, GH #337): a checkout or big
/// sync otherwise costs the window one reload decision and one `dataRev` bump
/// per page. The store escalates its reconcile at the same boundary.
const BULK_CHANGE_THRESHOLD: usize = 32;

pub(crate) use tine_graph_features::graph_change_wire::GraphChange;

pub(crate) fn watch_mode(app: &tauri::AppHandle) -> WatchMode {
    watch_mode_from(settings_path(app))
}

/// `watch_mode` for a process without a Tauri handle (`tine serve`).
pub(crate) fn watch_mode_in(app_data: &std::path::Path) -> WatchMode {
    watch_mode_from(Some(crate::settings::settings_path_in(app_data)))
}

fn watch_mode_from(settings: Option<std::path::PathBuf>) -> WatchMode {
    let selected = settings
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|source| serde_json::from_str::<serde_json::Value>(&source).ok())
        .and_then(|settings| settings.get("watch_mode")?.as_str().map(str::to_owned));
    selected_watch_mode(selected.as_deref())
}

/// The device's `watch_mode` setting → mode. Unset (or unknown) means native
/// events on every platform, Android included (master 7e1b6ec42, GH #337);
/// "poll" stays the opt-in for filesystems without reliable events, and the
/// store degrades to polling by itself when the OS refuses a watch.
fn selected_watch_mode(selected: Option<&str>) -> WatchMode {
    match selected {
        Some("poll") => WatchMode::Poll,
        _ => WatchMode::Notify,
    }
}

#[tauri::command]
pub(crate) fn get_watch_mode(app: tauri::AppHandle) -> String {
    match watch_mode(&app) {
        WatchMode::Notify => "inotify",
        WatchMode::Poll => "poll",
    }
    .into()
}

#[tauri::command]
pub(crate) async fn set_watch_mode(
    mode: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mode = if mode == "poll" {
        WatchMode::Poll
    } else {
        WatchMode::Notify
    };
    // Snapshot first (R2): restarting a watcher must not hold the registry.
    let slots = state.graphs.read().unwrap().entries();
    // Settings fsync and watcher restarts (joins) (R3): off the main thread.
    crate::state::off_ui(move || {
        update_settings(&app, |settings| {
            settings["watch_mode"] = serde_json::json!(match mode {
                WatchMode::Notify => "inotify",
                WatchMode::Poll => "poll",
            });
        })?;
        for (_, slot) in slots {
            slot.store.set_watch_mode(mode);
        }
        Ok(())
    })
    .await
}

/// Spotlight's page updates include edits made by this window.
fn spotlight_events(change: &Change) -> crate::spotlight::Changed {
    if change.origin == Origin::Own {
        // Own publications intentionally have no Change::pages entries. The
        // existing answer envelope carries affected old/new name keys, including
        // removals and title changes; Spotlight resolves them on its worker.
        let answers = serde_json::to_value(change).expect("Change answer serialization");
        return answers["summary"]["pages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|name| name.as_str().map(|name| (name.to_owned(), None, false)))
            .collect();
    }
    window_events(change)
        .0
        .into_iter()
        .map(|event| (event.name, Some(event.kind), event.removed))
        .collect()
}

/// The v0.6.5 window events for one publication: `graph-changed` payloads in
/// file order, and whether `conflicts-changed` is due. Own changes emit none.
fn window_events(change: &Change) -> (Vec<GraphChange>, bool) {
    if change.origin == Origin::Own {
        return (Vec::new(), false);
    }
    let mut events = Vec::new();
    let mut conflicts_dirty = false;
    for (id, _, _) in &change.files {
        if id.as_str().starts_with("assets/") {
            continue; // the asset lane (`asset_event_payload`), never a page
        }
        if tine_core::model::path_is_sync_conflict(Path::new(id.as_str())) {
            conflicts_dirty = true;
        }
    }
    for (id, kind, page_kind, name) in change.pages() {
        events.push(GraphChange::of(id, kind, page_kind, name));
    }
    (events, conflicts_dirty)
}

/// The `asset-changed` window event for one publication (master d017d1afc):
/// the assets-relative paths of files an outside actor created, replaced or
/// deleted, so the WebView drops its cached blobs. Own writes and page files
/// carry none, and no absolute path crosses the bridge.
fn asset_event_payload(change: &Change, binding_generation: u64) -> Option<serde_json::Value> {
    if change.origin != Origin::External {
        return None;
    }
    let mut paths: Vec<&str> = change
        .files
        .iter()
        .filter_map(|(id, _, _)| id.as_str().strip_prefix("assets/"))
        .collect();
    if paths.is_empty() {
        return None;
    }
    paths.sort_unstable();
    paths.dedup();
    Some(serde_json::json!({ "paths": paths, "binding_generation": binding_generation }))
}

/// The `graph-custom-css-changed` window event: an outside actor created,
/// replaced or deleted `logseq/custom.css`, so the window re-reads and re-applies
/// it without reopening the graph. It carries only the graph binding; the window
/// fetches the bytes through `read_custom_css`, the one answerer. Own writes
/// carry none (the creating window already knows).
fn custom_css_event_payload(change: &Change, binding_generation: u64) -> Option<serde_json::Value> {
    (change.origin == Origin::External
        && change
            .files
            .iter()
            .any(|(id, _, _)| id.as_str() == "logseq/custom.css"))
    .then(|| serde_json::json!({ "binding_generation": binding_generation }))
}

/// Concord's share of one publication: the base ledger records it
/// off-thread (one channel send here) and the derived conflict queue
/// re-derives the entries it can affect. Returns whether the queue changed.
pub(crate) fn concord_observe(slot: &GraphSlot, change: &Change) -> bool {
    if let Some(ledger) = slot.concord_ledger.get() {
        ledger.observe(change);
    }
    match slot.conflict_queue.refresh_change(&slot.store, change) {
        Ok(changed) => changed,
        Err(error) => {
            crate::debug::diag_private("conflict-refresh-failed", error.to_string());
            true // notify clients to fetch the typed failure and keep their last inventory
        }
    }
}

// ---------------------------------------------------------------------------
// Watcher latency receipts (GH #337 diagnosis; master 388aede67)
// ---------------------------------------------------------------------------
// One receipt per external watcher publication: first notification ->
// reconcile start -> last window event emitted. A structured `--debug` line
// plus a 64-entry in-memory ring that `watcher_latency_recent` returns (a
// reporter runs it from the devtools console). No reads, no per-path data.

/// One external-change batch, as the watcher experienced it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct WatcherLatencyReceipt {
    /// Process-wide receipt number.
    seq: u64,
    /// Wall-clock Unix ms, to correlate with "I saved the file at ...".
    at_unix_ms: u64,
    /// Window page events emitted for this batch.
    pages: usize,
    #[serde(flatten)]
    timing: crate::flight::WatcherTiming,
}

const LATENCY_RECEIPT_CAP: usize = 64;
static LATENCY_RECEIPTS: Mutex<VecDeque<WatcherLatencyReceipt>> = Mutex::new(VecDeque::new());
static LATENCY_RECEIPT_SEQ: AtomicU64 = AtomicU64::new(0);

fn latency_receipt(batch: &WatchBatch, pages: usize, emitted_at: Instant) -> WatcherLatencyReceipt {
    let since = |earlier: Instant| emitted_at.saturating_duration_since(earlier).as_millis() as u64;
    WatcherLatencyReceipt {
        seq: 0,
        at_unix_ms: 0,
        pages,
        timing: crate::flight::WatcherTiming {
            mode: if batch.poll { "poll" } else { "inotify" },
            event_paths: batch.event_paths,
            full_diff: batch.full_diff,
            event_to_reconcile_ms: batch.first_event_at.map(|at| {
                batch
                    .reconcile_started
                    .saturating_duration_since(at)
                    .as_millis() as u64
            }),
            reconcile_ms: since(batch.reconcile_started),
            event_to_emit_ms: batch.first_event_at.map(since),
        },
    }
}

fn push_latency_receipt(
    ring: &mut VecDeque<WatcherLatencyReceipt>,
    receipt: WatcherLatencyReceipt,
) {
    while ring.len() >= LATENCY_RECEIPT_CAP {
        ring.pop_front();
    }
    ring.push_back(receipt);
}

fn record_latency_receipt(mut receipt: WatcherLatencyReceipt) {
    receipt.seq = LATENCY_RECEIPT_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
    receipt.at_unix_ms = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64);
    let stage = |value: Option<u64>| value.map_or_else(|| "n/a".to_owned(), |ms| format!("{ms}ms"));
    crate::debug::diag_private(
        "watcher-latency",
        format!(
            "watcher-latency seq={} mode={} pages={} event_paths={} full_diff={} event->reconcile={} reconcile={}ms event->emit={}",
            receipt.seq,
            receipt.timing.mode,
            receipt.pages,
            receipt.timing.event_paths,
            receipt.timing.full_diff,
            stage(receipt.timing.event_to_reconcile_ms),
            receipt.timing.reconcile_ms,
            stage(receipt.timing.event_to_emit_ms),
        ),
    );
    if let Ok(mut ring) = LATENCY_RECEIPTS.lock() {
        push_latency_receipt(&mut ring, receipt);
    }
}

/// Debug command for bug reports: the last 64 external-change latency
/// receipts, oldest first.
#[tauri::command]
pub(crate) fn watcher_latency_recent() -> Vec<WatcherLatencyReceipt> {
    LATENCY_RECEIPTS
        .lock()
        .map(|ring| ring.iter().cloned().collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Reload on focus (Concord L0; master d56219d73, b3d64addee39)
// ---------------------------------------------------------------------------
// Returning to the window asks for one full stat diff. It is not a second
// freshness path: whatever the diff finds is published by the store and
// emitted by the ordinary dispatch thread as `graph-changed` events. Once
// every event up to that publication has been emitted, `graph-rescan-complete`
// {sequence} follows on the same window-event channel, so the window can wait
// for its answer.

/// How far this binding's dispatch thread has emitted, and the rescans waiting
/// for it. One per `GraphSlot`.
#[derive(Default)]
pub(crate) struct RescanCursor {
    state: Mutex<(Option<GraphRev>, Vec<(GraphRev, u64)>)>,
}

static RESCAN_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn emit_rescan_complete(app: &tauri::AppHandle, label: &str, sequence: u64) {
    let _ = app.emit_to(label, "graph-rescan-complete", sequence);
}

impl RescanCursor {
    /// The last publication whose events this binding's dispatch thread has
    /// emitted (from the subscription's start on). Every later publication's
    /// events follow it, so the window takes this as its change-summary
    /// baseline at graph open. O(1): one uncontended lock.
    pub(crate) fn emitted(&self) -> Option<GraphRev> {
        self.state.lock().unwrap().0
    }

    /// The dispatch thread emitted every event up to publication `rev`;
    /// returns the rescans that are now complete.
    fn dispatched(&self, rev: GraphRev) -> Vec<u64> {
        let mut state = self.state.lock().unwrap();
        let done = state.0.map_or(rev, |seen| seen.max(rev));
        state.0 = Some(done);
        let mut complete = Vec::new();
        state.1.retain(|&(target, sequence)| {
            let finished = target <= done;
            if finished {
                complete.push(sequence);
            }
            !finished
        });
        complete
    }

    /// Whether `sequence` is already complete; otherwise it completes when
    /// publication `target` has been dispatched.
    fn wait(&self, target: GraphRev, sequence: u64) -> bool {
        let mut state = self.state.lock().unwrap();
        if state.0.is_some_and(|done| target <= done) {
            return true;
        }
        state.1.push((target, sequence));
        false
    }
}

/// Run one rescan for the calling window's graph and answer the sequence
/// number its `graph-rescan-complete` event will carry. By default it is the
/// full stat diff `Store::refresh(Depth::Stamps)` documents (one stat per graph-text
/// file plus the bytes of changed files), which the focus return uses; with
/// `rebuild` (Settings "Rescan graph") it is `Store::refresh(Depth::Rebuild)`, which
/// ignores every stamp and re-reads and re-parses every file. The scan runs
/// on the blocking pool and the command answers after it. A failed scan is
/// returned as the command's error (I-9), so the caller shows it instead of
/// recording a finished rescan; the watcher stays primary either way.
#[tauri::command]
pub(crate) async fn rescan_graph_now(
    state: crate::state::GraphContext<'_>,
    rebuild: Option<bool>,
) -> Result<u64, String> {
    let slot = crate::state::slot_for_context(&state)?;
    let app = state.window.app_handle().clone();
    let label = state.window.label().to_owned();
    let sequence = RESCAN_SEQUENCE.fetch_add(1, Ordering::Relaxed) + 1;
    let queued = std::time::Instant::now();
    tauri::async_runtime::spawn_blocking(move || {
        run_rescan(
            &slot.store,
            &slot.rescan,
            rebuild.unwrap_or(false),
            queued,
            sequence,
            || emit_rescan_complete(&app, &label, sequence),
        )
    })
    .await
    .map_err(|error| format!("rescan stopped: {error}"))?
}

/// One rescan: scan (or rebuild), then answer `sequence`, calling `complete`
/// now if publication already dispatched its events, or leaving it to the
/// dispatch thread. A failed scan publishes nothing and completes nothing:
/// it is logged and returned (I-9).
fn run_rescan(
    store: &tine_store::Store,
    rescan: &RescanCursor,
    rebuild: bool,
    queued: Instant,
    sequence: u64,
    complete: impl FnOnce(),
) -> Result<u64, String> {
    // GH #623: how long the blocking pool kept the scan waiting, and how
    // long the scan itself took, reach the diagnostics as numbers.
    let focus_scan = !rebuild;
    if focus_scan {
        crate::flight::record_timing("rescan.queue", queued.elapsed());
    }
    let began = std::time::Instant::now();
    let scanned = if rebuild {
        store.refresh(tine_store::Depth::Rebuild)
    } else {
        store.refresh(tine_store::Depth::Stamps)
    };
    if focus_scan {
        crate::flight::record_timing("rescan.scan", began.elapsed());
    }
    let target = scanned.map_err(|error| {
        let message = format!("rescan failed: {error:?}");
        crate::debug::diag_private("watcher-focus-rescan-failed", &message);
        message
    })?;
    if rescan.wait(target, sequence) {
        complete();
    }
    Ok(sequence)
}

/// One publication's page events as window events: one `graph-changed` per
/// page, or a single `graph-changed-bulk` above `BULK_CHANGE_THRESHOLD`.
pub(crate) fn page_event_payloads(
    events: Vec<GraphChange>,
    binding_generation: u64,
    answers: Option<serde_json::Value>,
) -> Vec<(&'static str, serde_json::Value)> {
    let payload = |event: GraphChange| {
        serde_json::json!({
            "path": event.path,
            "name": event.name,
            "kind": event.kind,
            "created": event.created,
            "removed": event.removed,
            "binding_generation": binding_generation,
        })
    };
    if events.len() > BULK_CHANGE_THRESHOLD || events.is_empty() && answers.is_some() {
        // Named `pages`: host_slot_guard_tests matches by name, and git_pull has a function `changes`.
        let pages: Vec<_> = events.into_iter().map(payload).collect();
        let bulk = serde_json::json!({ "changes": pages, "binding_generation": binding_generation, "answers": answers });
        vec![("graph-changed-bulk", bulk)]
    } else {
        events
            .into_iter()
            .enumerate()
            .map(|(i, event)| {
                let mut value = payload(event);
                if i == 0 {
                    value["answers"] = serde_json::json!(answers);
                }
                ("graph-changed", value)
            })
            .collect()
    }
}

/// Summary delivery is unconditional, including own text-only publications.
/// Own changes keep an empty page list, so this cannot request a page reload.
fn publication_event_payloads(
    events: Vec<GraphChange>,
    binding_generation: u64,
    change: &Change,
) -> Vec<(&'static str, serde_json::Value)> {
    let mut answers = serde_json::to_value(change).expect("Change answer serialization");
    if change.origin == Origin::External {
        if !change.journal_days().is_empty() {
            answers["journalDays"] = serde_json::json!(change.journal_days());
        }
        // A surviving name can suppress the logical removal event. A view
        // holding the removed file still needs the physical disappearance.
        let reported: HashSet<_> = events
            .iter()
            .filter(|event| event.removed)
            .map(|event| event.path.as_str())
            .collect();
        let removed: Vec<_> = change
            .files
            .iter()
            .filter(|(path, kind, _)| {
                *kind == ChangeKind::Removed
                    && !path.as_str().starts_with("assets/")
                    && !reported.contains(path.as_str())
            })
            .map(|(path, _, _)| path.as_str())
            .collect();
        if !removed.is_empty() {
            answers["removedPaths"] = serde_json::json!(removed);
        }
    }
    if let Some(delta) = change.name_delta(binding_generation) {
        answers["nameDelta"] = serde_json::Value::String(
            serde_json::to_string(&delta).expect("name delta serialization"),
        );
    }
    // A name-only inventory change carries its entries, so the window patches
    // its name maps instead of refetching the inventory (cost-model audit
    // 2026-11-02, row 1). Absent: the window refetches as before.
    if let Some(delta) = change.inventory_delta().1 {
        answers["inventoryDelta"] =
            serde_json::to_value(crate::commands::discovery::inventory_delta_wire(delta))
                .expect("inventory delta serialization");
    }
    page_event_payloads(events, binding_generation, Some(answers))
}

fn config_event_payload(change: &Change, slot: &GraphSlot) -> Option<serde_json::Value> {
    change
        .files
        .iter()
        .any(|(id, _, _)| id.as_str() == "logseq/config.edn")
        .then(|| {
            serde_json::json!({
                "binding_generation": slot.binding_generation,
                "meta": crate::state::graph_meta(slot),
                "config_problem": crate::graph::config_problem(&slot.store),
            })
        })
}

/// Emit one publication's window events; an external publication is also
/// recorded as a fixed-shape `watcher.batch` diagnostic event (counts only).
fn dispatch(app: &tauri::AppHandle, label: &str, slot: &Arc<GraphSlot>, change: Change) {
    let binding_generation = slot.binding_generation;
    let (events, copies_changed) = window_events(&change);
    crate::spotlight::observe(app, label, slot, spotlight_events(&change));
    let conflicts_dirty = concord_observe(slot, &change) || copies_changed;
    if conflicts_dirty {
        // Synchronous on this subscription bridge thread (I-21: no new worker).
        crate::concord::trash_identical_copies(app, label, slot);
    }
    let pages = events.len();
    let payloads = publication_event_payloads(events, binding_generation, &change);
    for (name, payload) in payloads {
        let _ = app.emit_to(label, name, payload);
    }
    if let Some(payload) = asset_event_payload(&change, binding_generation) {
        let _ = app.emit_to(label, "asset-changed", payload);
    }
    if let Some(payload) = custom_css_event_payload(&change, binding_generation) {
        let _ = app.emit_to(label, "graph-custom-css-changed", payload);
    }
    // Measured once, after the last window event: the flight event and the
    // devtools ring report the same numbers.
    let receipt = change
        .watch
        .as_ref()
        .filter(|_| change.origin == Origin::External && (pages > 0 || !change.files.is_empty()))
        .map(|batch| latency_receipt(batch, pages, Instant::now()));
    if pages > 0 || conflicts_dirty {
        let timing = receipt.as_ref().map(|receipt| &receipt.timing);
        crate::flight::record_watcher_batch(pages, conflicts_dirty, timing);
    }
    if let Some(receipt) = receipt {
        record_latency_receipt(receipt);
    }
    if conflicts_dirty {
        let _ = app.emit_to(label, "conflicts-changed", ());
    }
    if let Some(payload) = config_event_payload(&change, slot) {
        if change.origin == Origin::External {
            let _ = app.emit_to(label, "graph-config-changed", &payload);
        }
        // The scratch WebView uses this graph's editor preferences too. Its
        // listener rejects publications from any other binding generation.
        // Include own Settings writes: the graph view updates optimistically,
        // but the independent capture view cannot see that local signal.
        let _ = app.emit_to("capture", "graph-config-changed", &payload);
    }
}

/// Tell the window when the OS refuses live notifications for its graph (the
/// store then polls every three seconds and retries), and when they return.
/// In-scope scenarios: inotify's per-user watch limit reached by a second
/// large graph, a network mount or filesystem without notifications.
fn report_watch_status(
    app: &tauri::AppHandle,
    label: &str,
    slot: &Weak<GraphSlot>,
    refusal: Option<String>,
) {
    let current = app.state::<AppState>().graphs.read().unwrap().slot(label);
    let Some(slot) = slot.upgrade() else {
        return;
    };
    if !current.is_some_and(|current| Arc::ptr_eq(&current, &slot)) {
        return;
    }
    let refused = refusal.is_some();
    crate::flight::record_watch_refused(refused);
    let (event, message) = match refusal {
        Some(message) => ("graph-watch-refused", message),
        None => ("graph-watch-restored", String::new()),
    };
    crate::debug::diag_private(event, format!("{event} {message}"));
    let _ = app.emit_to(
        label,
        event,
        serde_json::json!({ "message": message, "binding_generation": slot.binding_generation }),
    );
}

pub(crate) fn start_slot_events(app: tauri::AppHandle, label: String, slot: &Arc<GraphSlot>) {
    let subscription = slot.store.subscribe();
    let weak: Weak<GraphSlot> = Arc::downgrade(slot);
    slot.rescan.dispatched(subscription.start_rev());
    {
        let (app, label, weak) = (app.clone(), label.clone(), weak.clone());
        subscription
            .observe_watch_status(move |status| report_watch_status(&app, &label, &weak, status));
    }
    std::thread::spawn(move || loop {
        let change = match subscription.recv() {
            Ok(change) => change,
            Err(SubscriptionEnd::StoreClosed) => break,
            Err(SubscriptionEnd::Displaced) => {
                crate::debug::diag("watch-subscription-displaced");
                break;
            }
        };
        let Some(slot) = weak.upgrade() else {
            break;
        };
        let current = app.state::<AppState>().graphs.read().unwrap().slot(&label);
        if current
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, &slot))
        {
            let rev = change.graph_rev;
            dispatch(&app, &label, &slot, change);
            for sequence in slot.rescan.dispatched(rev) {
                emit_rescan_complete(&app, &label, sequence);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tine_names::PageKind;

    #[test]
    fn live_config_publications_carry_the_read_problem_and_its_recovery() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("logseq")).unwrap();
        let config = root.path().join("logseq/config.edn");
        std::fs::write(&config, "{}\n").unwrap();
        let store = tine_store::Store::open(root.path(), Default::default())
            .unwrap()
            .0;
        store.whole_graph().unwrap();
        let slot = GraphSlot::new(store, root.path().to_path_buf());
        let subscription = slot.store.subscribe();
        for bytes in [b"{:a \"\xff\"}\n".as_slice(), b"{}\n".as_slice()] {
            std::fs::write(&config, bytes).unwrap();
            slot.store.refresh(tine_store::Depth::Stamps).unwrap();
            let mut delivered = false;
            while let Some(change) = subscription.try_recv().unwrap() {
                if let Some(payload) = config_event_payload(&change, &slot) {
                    assert_eq!(payload["config_problem"].is_object(), bytes.contains(&0xff));
                    if bytes.contains(&0xff) {
                        assert_eq!(payload["config_problem"]["kind"], "config-read");
                    }
                    delivered = true;
                }
            }
            assert!(delivered, "config transition was published");
        }
        slot.store.close();
    }

    #[test]
    fn own_workflow_changes_publish_the_bound_config_for_capture() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("pages")).unwrap();
        let store = tine_store::Store::open(root.path(), Default::default())
            .unwrap()
            .0;
        store.whole_graph().unwrap();
        let slot = GraphSlot::new(store, root.path().to_path_buf());
        let subscription = slot.store.subscribe();
        for workflow in ["todo", "now"] {
            tine_ops::config::set_preferred_workflow(&slot.store, workflow).unwrap();
            let change = subscription
                .try_recv()
                .unwrap()
                .expect("Settings publication");
            assert_eq!(change.origin, Origin::Own);
            let payload = config_event_payload(&change, &slot).expect("capture config event");
            assert_eq!(payload["meta"]["preferred_workflow"], workflow);
            assert_eq!(payload["binding_generation"], slot.binding_generation);
        }
    }

    fn rev(value: u64) -> GraphRev {
        GraphRev::try_from(value.to_string()).unwrap()
    }

    /// UI-FEED-FIRST-CHANGE-RESTART: the open answer's `published_rev` is the
    /// dispatch cursor, seeded with the subscription's start. The first
    /// publication the window then receives is the next revision, so the
    /// window reads its summary as a delta; a publication made before the
    /// subscription is inside the baseline, never a gap.
    #[test]
    fn open_baseline_is_the_revision_before_the_first_delivered_summary() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("pages")).unwrap();
        let store = tine_store::Store::open(root.path(), Default::default())
            .unwrap()
            .0;
        store.whole_graph().unwrap();
        let slot = GraphSlot::new(store, root.path().to_path_buf());
        // Published before the window subscribes: covered by the baseline.
        tine_ops::config::set_preferred_workflow(&slot.store, "now").unwrap();
        assert_eq!(slot.rescan.emitted(), None);
        let subscription = slot.store.subscribe();
        slot.rescan.dispatched(subscription.start_rev());
        let baseline = slot.rescan.emitted().expect("a bound slot has a baseline");
        assert_eq!(baseline, subscription.start_rev());
        assert!(
            baseline > rev(0),
            "the earlier publication is inside the baseline"
        );
        tine_ops::config::set_preferred_workflow(&slot.store, "todo").unwrap();
        let change = subscription.try_recv().unwrap().expect("first publication");
        let answers = serde_json::to_value(&change).unwrap();
        let next = (String::from(baseline).parse::<u64>().unwrap() + 1).to_string();
        assert_eq!(answers["rev"], next.as_str());
        assert_eq!(answers["summary"]["rev"], next.as_str());
        // The cursor never moves backwards on a late or repeated dispatch.
        slot.rescan.dispatched(change.graph_rev);
        slot.rescan.dispatched(baseline);
        assert_eq!(slot.rescan.emitted(), Some(change.graph_rev));
    }

    #[test]
    fn derived_answers_travel_once_per_single_or_bulk_publication() {
        let answers =
            serde_json::json!({"rev":"9", "inventoryChanged":true, "blockRefCounts":{"target":3}});
        let single = page_event_payloads(vec![page(0), page(1)], 7, Some(answers.clone()));
        assert_eq!(single[0].1["answers"], answers);
        assert!(single[1].1.get("answers").is_none());
        let bulk = page_event_payloads((0..40).map(page).collect(), 7, Some(answers.clone()));
        assert_eq!(bulk[0].1["answers"], answers);
        assert!(bulk[0].1["changes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c.get("answers").is_none()));
        let own = page_event_payloads(vec![], 7, Some(answers.clone()));
        assert_eq!(own[0].1["answers"], answers);
        assert_eq!(own[0].1["changes"], serde_json::json!([]));
        assert!(page_event_payloads(vec![], 7, None).is_empty());
    }

    /// REG-OG-C5-L08-B1 (I-9): a rescan whose scan fails returns the failure
    /// and completes nothing. Before, it emitted the same completion as a
    /// success, so Settings recorded a finished rescan and no error showed.
    #[test]
    fn failed_rescan_returns_its_error_and_never_completes() {
        let root = std::env::temp_dir().join(format!("tine-rescan-failure-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("pages")).unwrap();
        let (store, _, _) = tine_store::Store::open(&root, Default::default()).unwrap();
        store.close();
        let cursor = RescanCursor::default();
        let mut completed = false;
        for rebuild in [false, true] {
            let result = run_rescan(&store, &cursor, rebuild, Instant::now(), 1, || {
                completed = true
            });
            assert!(
                result.is_err(),
                "I-9: a failed rescan must reach the caller as an error; exemplar watcher.rs run_rescan"
            );
        }
        assert!(!completed, "a failed rescan must not report completion");
        let _ = std::fs::remove_dir_all(root);
    }

    fn page(index: usize) -> GraphChange {
        GraphChange {
            path: format!("pages/p{index}.md"),
            name: format!("p{index}"),
            kind: PageKind::Page,
            created: false,
            removed: false,
        }
    }

    /// og-T3 (master 7e1b6ec42): the default is native events on every
    /// platform. The source check is the platform observer: a per-target
    /// default compiles away on the Linux test host.
    #[test]
    fn unset_watch_mode_prefers_native_events_on_every_platform() {
        assert_eq!(selected_watch_mode(None), WatchMode::Notify);
        assert_eq!(selected_watch_mode(Some("inotify")), WatchMode::Notify);
        assert_eq!(selected_watch_mode(Some("poll")), WatchMode::Poll);
        let source = include_str!("watcher.rs");
        let selection = &source[source.find("fn watch_mode(").unwrap()..];
        let selection = &selection[..selection.find("#[tauri::command]").unwrap()];
        assert!(
            !selection.contains("target_os"),
            "the watch-mode default must not vary by platform (master 7e1b6ec42)"
        );
    }

    #[test]
    fn a_checkout_sized_publication_is_one_bulk_window_event() {
        let few = page_event_payloads((0..BULK_CHANGE_THRESHOLD).map(page).collect(), 7, None);
        assert_eq!(few.len(), BULK_CHANGE_THRESHOLD);
        assert!(few.iter().all(|(name, _)| *name == "graph-changed"));
        let many = page_event_payloads((0..=BULK_CHANGE_THRESHOLD).map(page).collect(), 7, None);
        assert_eq!(many.len(), 1, "one event for a checkout-sized batch");
        let (name, payload) = &many[0];
        assert_eq!(*name, "graph-changed-bulk");
        assert_eq!(
            payload["changes"].as_array().unwrap().len(),
            BULK_CHANGE_THRESHOLD + 1
        );
        assert_eq!(payload["binding_generation"], 7);
        assert_eq!(payload["changes"][3]["name"], "p3");
        assert_eq!(payload["changes"][3]["binding_generation"], 7);
    }

    #[test]
    fn an_own_text_save_delivers_its_summary_without_an_external_reload() {
        let root = std::env::temp_dir().join(format!(
            "tine-watch-summary-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::write(root.join("pages/A.md"), "- before\n").unwrap();
        let store = tine_store::Store::open(&root, Default::default())
            .unwrap()
            .0;
        store.whole_graph().unwrap();
        let store = std::sync::Arc::new(store);
        let app = tempfile::tempdir().unwrap();
        let host = tine_store::PageHost::start_for_tests(&store, app.path()).unwrap();
        let subscription = store.subscribe();
        let id = tine_names::PageId::from("pages/A.md");
        let mut read = store.page(&id).unwrap();
        read.doc.blocks[0].raw = "after".into();
        let mut tx = store.page_plan(Some(tine_store::EditKind::ReplacePage));
        tx.save_page(
            &[tine_store::EditKind::ReplacePage],
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &read.doc,
        );
        host.apply(tx.plan().unwrap()).unwrap();
        let change = subscription.try_recv().unwrap().expect("host publication");
        assert_eq!(change.origin, Origin::Own);
        let (events, _) = window_events(&change);
        // Spotlight indexes edits from this window too; those edits must still
        // produce no external page-reload event.
        assert!(events.is_empty());
        let spotlight = spotlight_events(&change);
        assert_eq!(spotlight, vec![("a".into(), None, false)]);
        let payloads = publication_event_payloads(events, 7, &change);
        assert_eq!(payloads.len(), 1);
        assert_eq!(payloads[0].0, "graph-changed-bulk");
        let payload = &payloads[0].1;
        assert_eq!(payload["changes"], serde_json::json!([]));
        assert_eq!(payload["binding_generation"], 7);
        assert_eq!(payload["answers"]["inventoryChanged"], false);
        assert!(payload["answers"].get("writerSession").is_none());
        assert_eq!(payload["answers"]["blockRefCounts"], serde_json::json!({}));
        assert_eq!(
            payload["answers"]["summary"]["pages"],
            serde_json::json!(["a"])
        );
        assert_eq!(payload["answers"]["summary"]["full"], false);
        store.close();
    }

    #[test]
    fn a_shadow_journal_removal_retains_its_physical_path() {
        let root = tempfile::tempdir().unwrap();
        let journals = root.path().join("journals");
        std::fs::create_dir(&journals).unwrap();
        let shadow = "journals/Jul 10th, 2026.md";
        std::fs::write(root.path().join(shadow), "- shadow\n").unwrap();
        std::fs::write(journals.join("2026_07_10.md"), "- day\n").unwrap();
        let (store, _, _) = tine_store::Store::open(
            root.path(),
            tine_store::OpenOptions {
                approved_external_assets: None,
                watch: WatchMode::Poll,
                launch_checkpoint: None,
            },
        )
        .unwrap();
        store.whole_graph().unwrap();
        let subscription = store.subscribe();
        std::fs::remove_file(root.path().join(shadow)).unwrap();
        store.refresh(tine_store::Depth::Stamps).unwrap();
        let change = std::iter::from_fn(|| subscription.try_recv().unwrap())
            .find(|change| {
                change
                    .files
                    .iter()
                    .any(|(path, _, _)| path.as_str() == shadow)
            })
            .expect("physical removal publication");
        let (events, _) = window_events(&change);
        assert!(events.iter().all(|event| !event.removed));
        let payloads = publication_event_payloads(events, 7, &change);
        assert_eq!(
            payloads[0].1["answers"]["removedPaths"],
            serde_json::json!([shadow])
        );
        store.close();
    }

    #[test]
    fn refresh_only_own_file_publications_carry_secondary_journal_claimants() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        for dir in ["logseq", "journals", "pages"] {
            std::fs::create_dir(root.join(dir)).unwrap();
        }
        std::fs::write(
            root.join("logseq/config.edn"),
            r#"{:journal/page-title-format "yyyy-MM"}"#,
        )
        .unwrap();
        std::fs::write(root.join("journals/2026_11_03.md"), "- opens the month\n").unwrap();
        let claim = "pages/Filed under.md";
        std::fs::write(root.join(claim), "title:: 2026-11-09\n- first claimant\n").unwrap();
        let (store, _, _) = tine_store::Store::open(
            root,
            tine_store::OpenOptions {
                watch: WatchMode::Poll,
                ..Default::default()
            },
        )
        .unwrap();
        store.whole_graph().unwrap();
        let subscription = store.subscribe();
        let publish = |path: &str, text: &str, expected_days: &[i64]| {
            atomic_write(root, path, text);
            store.refresh(tine_store::Depth::Stamps).unwrap();
            let change = std::iter::from_fn(|| subscription.try_recv().unwrap())
                .find(|change| change.files.iter().any(|(id, _, _)| id.as_str() == path))
                .expect("changed secondary file");
            let (events, _) = window_events(&change);
            assert!(events.is_empty());
            let payloads = publication_event_payloads(events, 7, &change);
            assert_eq!(payloads[0].0, "graph-changed-bulk");
            assert_eq!(
                payloads[0].1["answers"]["journalDays"],
                serde_json::json!(expected_days)
            );
        };
        publish(
            "journals/2026_11_09.md",
            "- preferred claimant\n",
            &[20261109],
        );
        publish(claim, "title:: 2026-11-09\n- other body\n", &[20261109]);
        publish(
            claim,
            "title:: 2026-11-10\n- moved claimant\n",
            &[20261109, 20261110],
        );
        store.close();
    }

    #[test]
    fn a_focus_rescan_completes_only_after_its_publication_is_dispatched() {
        let cursor = RescanCursor::default();
        assert!(cursor.dispatched(rev(4)).is_empty());
        assert!(
            cursor.wait(rev(4), 1),
            "nothing new published: complete at once"
        );
        assert!(
            !cursor.wait(rev(6), 2),
            "the rescan's publication is not emitted yet"
        );
        assert!(cursor.dispatched(rev(5)).is_empty());
        assert_eq!(cursor.dispatched(rev(6)), vec![2]);
        assert!(cursor.dispatched(rev(7)).is_empty(), "completes once");
    }

    #[test]
    fn latency_receipts_keep_the_last_sixty_four() {
        let started = Instant::now();
        let batch = WatchBatch {
            first_event_at: Some(started),
            reconcile_started: started + std::time::Duration::from_millis(200),
            poll: false,
            full_diff: false,
            event_paths: 2,
        };
        let receipt = latency_receipt(&batch, 1, started + std::time::Duration::from_millis(250));
        assert_eq!(receipt.timing.mode, "inotify");
        assert_eq!(receipt.timing.event_to_reconcile_ms, Some(200));
        assert_eq!(receipt.timing.reconcile_ms, 50);
        assert_eq!(receipt.timing.event_to_emit_ms, Some(250));
        let poll = WatchBatch {
            first_event_at: None,
            poll: true,
            full_diff: true,
            ..batch
        };
        assert_eq!(
            latency_receipt(&poll, 0, started).timing.event_to_emit_ms,
            None
        );
        let mut ring = VecDeque::new();
        for seq in 0..70 {
            push_latency_receipt(
                &mut ring,
                WatcherLatencyReceipt {
                    seq,
                    ..receipt.clone()
                },
            );
        }
        assert_eq!(ring.len(), LATENCY_RECEIPT_CAP);
        assert_eq!(ring.front().unwrap().seq, 6);
        assert_eq!(ring.back().unwrap().seq, 69);
    }

    /// Scan-refresh an external edit and return the window events it yields.
    fn events_after(slot: &GraphSlot, edit: impl FnOnce()) -> Vec<GraphChange> {
        changes_after(slot, edit)
            .iter()
            .flat_map(|change| window_events(change).0)
            .collect()
    }

    fn changes_after(slot: &GraphSlot, edit: impl FnOnce()) -> Vec<Change> {
        slot.store.whole_graph().unwrap();
        let subscription = slot.store.subscribe();
        edit();
        slot.store.refresh(tine_store::Depth::Stamps).unwrap();
        let mut changes = Vec::new();
        while let Some(change) = subscription.try_recv().unwrap() {
            changes.push(change);
        }
        changes
    }

    fn atomic_write(root: &Path, rel: &str, text: &str) {
        let temp = root.join(".adapter-write");
        std::fs::write(&temp, text).unwrap();
        std::fs::rename(temp, root.join(rel)).unwrap();
    }

    #[test]
    fn graph_changed_uses_the_store_page_name() {
        let root = std::env::temp_dir().join(format!(
            "tine-watch-names-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::create_dir_all(root.join("journals")).unwrap();
        std::fs::write(root.join("pages/foo.md"), "title:: Bar\n\n- one\n").unwrap();
        std::fs::write(root.join("journals/2026_07_10.md"), "- day\n").unwrap();
        std::fs::write(root.join("journals/Jul 10th, 2026.md"), "- shadow\n").unwrap();
        let store = tine_store::Store::open(
            &root,
            tine_store::OpenOptions {
                approved_external_assets: None,
                watch: WatchMode::Poll,
                launch_checkpoint: None,
            },
        )
        .unwrap()
        .0;
        let slot = GraphSlot::new(store, root.clone());
        let modified = |name: &str, path: &str, kind| GraphChange {
            path: path.into(),
            name: name.into(),
            kind,
            created: false,
            removed: false,
        };

        let events = events_after(&slot, || {
            atomic_write(&root, "pages/foo.md", "title:: Bar\n\n- two, longer\n")
        });
        assert_eq!(
            events,
            vec![modified("Bar", "pages/foo.md", PageKind::Page)]
        );

        let events = events_after(&slot, || {
            atomic_write(&root, "journals/Jul 10th, 2026.md", "- shadow edited\n")
        });
        assert_eq!(events, vec![], "a shadow journal is not a graph page");

        let events = events_after(&slot, || {
            atomic_write(&root, "journals/2026_07_10.md", "- day two\n")
        });
        assert_eq!(
            events,
            vec![modified(
                "Jul 10th, 2026",
                "journals/2026_07_10.md",
                PageKind::Journal
            )]
        );

        let events = events_after(&slot, || {
            std::fs::remove_file(root.join("pages/foo.md")).unwrap()
        });
        assert_eq!(
            events,
            vec![GraphChange {
                path: "pages/foo.md".into(),
                name: "Bar".into(),
                kind: PageKind::Page,
                created: false,
                removed: true,
            }]
        );
        drop(slot);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn graph_changes_follow_active_claimant_transitions() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("pages")).unwrap();
        std::fs::create_dir(root.join("journals")).unwrap();
        atomic_write(root, "pages/A.md", "title:: Shared\n- first\n");
        atomic_write(root, "pages/Z.md", "title:: Shared\n- losing\n");
        atomic_write(root, "journals/2026_07_10.md", "- journal\n");
        let store = tine_store::Store::open(
            root,
            tine_store::OpenOptions {
                watch: WatchMode::Poll,
                ..Default::default()
            },
        )
        .unwrap()
        .0;
        let slot = GraphSlot::new(store, root.to_path_buf());
        let modified = |path: &str, name: &str, kind| GraphChange {
            path: path.into(),
            name: name.into(),
            kind,
            created: false,
            removed: false,
        };
        let changes = changes_after(&slot, || {
            atomic_write(
                root,
                "pages/Z.md",
                "title:: Shared\nalias:: Hidden\n- losing edited [[HiddenTarget]]\n",
            )
        });
        assert!(!changes.is_empty(), "physical evidence is still published");
        for change in &changes {
            assert!(window_events(change).0.is_empty());
            assert!(spotlight_events(change).is_empty());
            assert!(change
                .files
                .iter()
                .any(|(id, _, _)| id.as_str() == "pages/Z.md"));
            assert_eq!(change.inventory_delta(), (false, None));
            let wire = serde_json::to_value(change).unwrap();
            assert_eq!(wire["summary"]["pages"], serde_json::json!([]));
            assert_eq!(wire["summary"]["full"], false);
            assert_eq!(wire["blockRefCounts"], serde_json::json!({}));
        }
        // A loser retitle can add/remove another active page while the
        // Shared opening remains unchanged.
        assert_eq!(
            events_after(&slot, || atomic_write(
                root,
                "pages/Z.md",
                "title:: Detached\n- detached\n"
            )),
            vec![modified("pages/Z.md", "Detached", PageKind::Page)]
        );
        let removed = GraphChange {
            removed: true,
            ..modified("pages/Z.md", "Detached", PageKind::Page)
        };
        assert_eq!(
            events_after(&slot, || atomic_write(
                root,
                "pages/Z.md",
                "title:: Shared\n- losing again\n"
            )),
            vec![removed]
        );
        assert_eq!(
            events_after(&slot, || atomic_write(
                root,
                "pages/A.md",
                "title:: Elsewhere\n- moved\n"
            )),
            vec![
                modified("pages/A.md", "Elsewhere", PageKind::Page),
                modified("pages/Z.md", "Shared", PageKind::Page),
            ]
        );
        assert_eq!(
            events_after(&slot, || atomic_write(
                root,
                "pages/A.md",
                "title:: Shared\n- returned\n"
            )),
            vec![modified("pages/A.md", "Shared", PageKind::Page)]
        );
        assert_eq!(
            events_after(&slot, || std::fs::remove_file(root.join("pages/A.md"))
                .unwrap()),
            vec![modified("pages/Z.md", "Shared", PageKind::Page)]
        );
        assert_eq!(
            events_after(&slot, || atomic_write(
                root,
                "pages/A.md",
                "title:: Shared\n- recreated\n"
            )),
            vec![GraphChange {
                created: true,
                ..modified("pages/A.md", "Shared", PageKind::Page)
            }]
        );
        // A pages file titled by a date claims that day, and the journals
        // file keeps it (CM-DAYFILE, CM-ORDER): the journal stays active
        // across the pages file's claim transitions, and the pages file
        // enters and leaves the day as a losing twin. (Superseded: before CM
        // step 2 the titled pages file masked the journal.)
        events_after(&slot, || {
            atomic_write(
                root,
                "pages/A.md",
                "title:: Jul 10th, 2026\n- a date title\n",
            )
        });
        assert_eq!(
            events_after(&slot, || atomic_write(
                root,
                "journals/2026_07_10.md",
                "- active journal edit\n"
            )),
            vec![modified(
                "journals/2026_07_10.md",
                "Jul 10th, 2026",
                PageKind::Journal
            )]
        );
        assert_eq!(
            events_after(&slot, || atomic_write(
                root,
                "pages/A.md",
                "title:: Elsewhere\n- away\n"
            )),
            vec![modified("pages/A.md", "Elsewhere", PageKind::Page)]
        );
        assert_eq!(
            events_after(&slot, || atomic_write(
                root,
                "pages/A.md",
                "title:: Jul 10th, 2026\n- a date title again\n"
            )),
            // As a loser retitle above: the page leaves under its old name.
            vec![GraphChange {
                removed: true,
                ..modified("pages/A.md", "Elsewhere", PageKind::Page)
            }]
        );
    }

    #[test]
    fn external_page_changes_keep_the_v065_payload_shape() {
        let root = std::env::temp_dir().join(format!(
            "tine-watch-adapter-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::create_dir_all(root.join("journals")).unwrap();
        let store = tine_store::Store::open(
            &root,
            tine_store::OpenOptions {
                approved_external_assets: None,
                watch: WatchMode::Poll,
                launch_checkpoint: None,
            },
        )
        .unwrap()
        .0;
        let slot = GraphSlot::new(store, root.clone());
        let event = |created, removed| GraphChange {
            path: "pages/New.md".into(),
            name: "New".into(),
            kind: PageKind::Page,
            created,
            removed,
        };
        assert_eq!(
            events_after(&slot, || atomic_write(&root, "pages/New.md", "- new\n")),
            vec![event(true, false)]
        );
        let file = std::fs::File::options()
            .write(true)
            .open(root.join("pages/New.md"))
            .unwrap();
        assert_eq!(
            events_after(&slot, || file
                .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(5))
                .unwrap()),
            vec![],
            "a touch publishes a generation but no window event"
        );
        assert_eq!(
            events_after(&slot, || std::fs::remove_file(root.join("pages/New.md"))
                .unwrap()),
            vec![event(false, true)]
        );
        atomic_write(&root, "pages/New.md", "title:: New\n\n- winner\n");
        slot.store.refresh(tine_store::Depth::Stamps).unwrap();
        slot.store.whole_graph().unwrap();
        let subscription = slot.store.subscribe();
        atomic_write(
            &root,
            "pages/New.sync-conflict-20260705-120000-ABCDEFG.md",
            "title:: New\n\n- theirs\n",
        );
        slot.store.refresh(tine_store::Depth::Stamps).unwrap();
        let change = subscription
            .try_recv()
            .unwrap()
            .expect("conflict copy publishes");
        assert_eq!(window_events(&change), (vec![], true));
        assert!(matches!(
            slot.store.whole_graph().unwrap().resolve("New", false),
            tine_names::Resolved::Existing { id, others, .. }
                if id.as_str() == "pages/New.md" && others.is_empty()
        ));
        assert!(
            tine_graph_features::conflicts::list_sync_conflicts(&slot.store)
                .unwrap()
                .iter()
                .any(|copy| copy.path == "pages/New.sync-conflict-20260705-120000-ABCDEFG.md")
        );
        drop(slot);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn external_bytes_dispatch_graph_changed() {
        let root = std::env::temp_dir().join(format!(
            "tine-watch-rollback-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::write(root.join("pages/A.md"), "- old A\n").unwrap();
        std::fs::write(root.join("pages/B.md"), "- old B\n").unwrap();
        let store = tine_store::Store::open(
            &root,
            tine_store::OpenOptions {
                approved_external_assets: None,
                watch: WatchMode::Poll,
                launch_checkpoint: None,
            },
        )
        .unwrap()
        .0;
        store.whole_graph().unwrap();
        let subscription = store.subscribe();
        std::fs::write(root.join("pages/B.md"), "- external\n").unwrap();
        store.refresh(tine_store::Depth::Stamps).unwrap();
        let events: Vec<_> = std::iter::from_fn(|| subscription.try_recv().unwrap())
            .flat_map(|change| window_events(&change).0)
            .collect();
        assert_eq!(
            events,
            vec![GraphChange {
                path: "pages/B.md".into(),
                name: "B".into(),
                kind: PageKind::Page,
                created: false,
                removed: false,
            }]
        );
        drop(store);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// og-J2 (master d017d1afc): an outside asset replace/create/delete is the
    /// window's `asset-changed` event with assets-relative paths and the
    /// binding generation; own writes, page files, and asset names that look
    /// like sync-conflict copies produce no page event and no conflicts flag.
    #[test]
    fn an_external_asset_change_is_one_asset_changed_event() {
        let root = std::env::temp_dir().join(format!(
            "tine-watch-assets-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::create_dir_all(root.join("assets/sub")).unwrap();
        std::fs::write(root.join("assets/pic.png"), b"one").unwrap();
        let store = tine_store::Store::open(
            &root,
            tine_store::OpenOptions {
                approved_external_assets: None,
                watch: WatchMode::Poll,
                launch_checkpoint: None,
            },
        )
        .unwrap()
        .0;
        let slot = GraphSlot::new(store, root.clone());
        slot.store.whole_graph().unwrap();
        let subscription = slot.store.subscribe();
        atomic_write(&root, "assets/pic.png", "two, longer");
        atomic_write(
            &root,
            "assets/sub/pic.sync-conflict-20260705-120000-ABCDEFG.png",
            "x",
        );
        atomic_write(&root, "pages/P.md", "- page\n");
        tine_ops::assets::save_asset(&slot.store, "own.png", b"mine").unwrap();
        slot.store.refresh(tine_store::Depth::Stamps).unwrap();
        let (mut payloads, mut page_events, mut conflicts) = (Vec::new(), 0, false);
        while let Some(change) = subscription.try_recv().unwrap() {
            let (events, dirty) = window_events(&change);
            page_events += events.len();
            conflicts |= dirty;
            payloads.extend(asset_event_payload(&change, 7));
        }
        // The background poll cycle may publish part of the batch first; the
        // contract is one event per publication, each asset reported once, the
        // own write never, and the graph binding on every payload.
        assert!(payloads
            .iter()
            .all(|payload| payload["binding_generation"] == 7));
        let mut paths: Vec<_> = payloads
            .iter()
            .flat_map(|payload| payload["paths"].as_array().unwrap().iter())
            .map(|path| path.as_str().unwrap().to_owned())
            .collect();
        paths.sort();
        assert_eq!(
            paths,
            [
                "pic.png",
                "sub/pic.sync-conflict-20260705-120000-ABCDEFG.png"
            ]
        );
        assert_eq!(page_events, 1, "only pages/P.md is a page event");
        assert!(!conflicts, "an asset is never a conflict copy");
        drop(slot);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// GH #610: an outside edit of `logseq/custom.css` reaches the window as one
    /// `graph-custom-css-changed` event carrying the graph binding, so the
    /// stylesheet re-applies without reopening the graph. The store's own
    /// creation of the file (Settings "Edit custom.css") sends none.
    #[test]
    fn an_external_custom_css_edit_is_announced_and_an_own_write_is_not() {
        let root = std::env::temp_dir().join(format!("tine-watch-css-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::create_dir_all(root.join("journals")).unwrap();
        std::fs::create_dir_all(root.join("logseq")).unwrap();
        let store = tine_store::Store::open(
            &root,
            tine_store::OpenOptions {
                approved_external_assets: None,
                watch: WatchMode::Poll,
                launch_checkpoint: None,
            },
        )
        .unwrap()
        .0;
        let slot = GraphSlot::new(store, root.clone());
        slot.store.whole_graph().unwrap();
        let subscription = slot.store.subscribe();
        atomic_write(&root, "logseq/custom.css", "a { color: red }\n");
        slot.store.refresh(tine_store::Depth::Stamps).unwrap();
        let mut payloads = Vec::new();
        while let Some(change) = subscription.try_recv().unwrap() {
            payloads.extend(custom_css_event_payload(&change, 7));
        }
        assert_eq!(payloads, [serde_json::json!({ "binding_generation": 7 })]);
        std::fs::remove_file(root.join("logseq/custom.css")).unwrap();
        slot.store.refresh(tine_store::Depth::Stamps).unwrap();
        while subscription.try_recv().unwrap().is_some() {}
        tine_ops::custom_css::ensure_custom_css(&slot.store).unwrap();
        slot.store.refresh(tine_store::Depth::Stamps).unwrap();
        while let Some(change) = subscription.try_recv().unwrap() {
            assert!(
                custom_css_event_payload(&change, 7).is_none(),
                "an own write must not announce"
            );
        }
        drop(slot);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Concord incremental marker check (Martin-approved, og 20a): a marker
    /// page written while the graph is open reaches the derived queue through
    /// the real device watcher's next external event, re-deriving only the
    /// changed file (the one full walk happened at open), and leaves it when
    /// an outside tool resolves the markers. The answer equals a full walk.
    #[test]
    fn a_marker_written_while_open_enters_the_queue_on_its_next_external_event() {
        let root = std::env::temp_dir().join(format!(
            "tine-watch-markers-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::create_dir_all(root.join("journals")).unwrap();
        std::fs::write(root.join("pages/Plain.md"), "- plain\n").unwrap();
        let store = tine_store::Store::open(
            &root,
            tine_store::OpenOptions {
                approved_external_assets: None,
                watch: WatchMode::Notify,
                launch_checkpoint: None,
            },
        )
        .unwrap()
        .0;
        let slot = GraphSlot::new(store, root.clone());
        slot.store.whole_graph().unwrap();
        assert!(slot
            .conflict_queue
            .inventory(&slot.store)
            .unwrap()
            .queue
            .is_empty());
        let subscription = slot.store.subscribe();
        // Deliver external changes as the dispatch thread does until `rel`
        // was among them; answers whether the queue changed.
        let deliver = |rel: &str| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
            let mut dirty = false;
            loop {
                match subscription.try_recv().unwrap() {
                    Some(change) => {
                        assert_eq!(change.origin, tine_store::Origin::External);
                        dirty |= concord_observe(&slot, &change);
                        if change.files.iter().any(|(id, _, _)| id.as_str() == rel) {
                            return dirty;
                        }
                    }
                    None if std::time::Instant::now() < deadline => {
                        std::thread::sleep(std::time::Duration::from_millis(20))
                    }
                    None => panic!("the watcher never published {rel}"),
                }
            }
        };
        let marked = "- before\n<<<<<<< HEAD\n- mine\n=======\n- theirs\n>>>>>>> other\n";
        atomic_write(&root, "pages/Marked.md", marked);
        assert!(deliver("pages/Marked.md"), "the queue changed");
        let queued = slot.conflict_queue.inventory(&slot.store).unwrap();
        assert_eq!(
            queued
                .vcs_markers
                .iter()
                .map(|m| m.path.as_str())
                .collect::<Vec<_>>(),
            vec!["pages/Marked.md"]
        );
        assert_eq!(queued.queue.len(), 1);
        assert_eq!(
            serde_json::to_string(&queued).unwrap(),
            serde_json::to_string(
                &tine_graph_features::conflicts::conflict_inventory(&slot.store).unwrap()
            )
            .unwrap(),
            "the incremental answer equals a full walk"
        );
        // An unrelated external edit re-derives only itself: no change.
        atomic_write(&root, "pages/Plain.md", "- plain edited\n");
        assert!(!deliver("pages/Plain.md"));
        // git resolved the markers outside Tine: the entry leaves.
        atomic_write(&root, "pages/Marked.md", "- before\n- merged\n");
        assert!(deliver("pages/Marked.md"));
        assert!(slot
            .conflict_queue
            .inventory(&slot.store)
            .unwrap()
            .queue
            .is_empty());
        drop(subscription);
        drop(slot);
        std::fs::remove_dir_all(root).unwrap();
    }
}

//! Always-on, privacy-safe diagnostic flight recorder (GH #343; og port of
//! master ADR 0058, in-memory form).
//!
//! **Questions answered.** `diagnostic_report` — the fixed-shape events of the
//! current run plus build/platform facts, as reviewable JSON the user may copy.
//! **Operations accepted.** `record_*` (Rust callers) and the
//! `diagnostic_ipc_event` / `diagnostic_frontend_event` commands append one
//! event; `diagnostic_timing_event` / [`record_timing`] count one duration of a
//! closed set of named timings into a fixed-size histogram (the report's
//! `latency` section); `clear_diagnostics` drops every event and histogram.
//!
//! **Privacy boundary (I-5).** An event carries a fixed event name, catalogued
//! command names, closed-vocabulary tokens, counts, booleans and durations —
//! never a message, path, page title, query, URL, note content or credential.
//! Every frontend-supplied string is checked against a closed vocabulary here
//! and dropped (the whole event) when it does not match. The opt-in detailed
//! trace (`crate::debug::diag_private`, `TINE_DEBUG`) is a separate channel and
//! is never copied into a report.
//!
//! **Retention.** The recorder lives in process memory, bounded to
//! [`FLIGHT_MAX_BYTES`] of encoded events (the oldest are evicted first). Once
//! [`persist_init`] has run it is also persisted in app data by
//! [`crate::flight_store`]: this run's events are republished at most every
//! [`FLUSH_INTERVAL`] while new events arrive, at a panic, at an orderly exit
//! and when a mobile app is hidden; the previous run's events and whether it
//! ended cleanly are read once at launch (og ADR 0058).
//!
//! **Cost.** Recording is O(event size) plus O(evicted events); a report is
//! O(retained bytes) ≤ 1 MiB; clearing is O(1). A poisoned recorder lock loses
//! that event and never panics a caller. Callers need not know whether the
//! recorder is empty, full or cleared.

use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::state::AppState;

pub(crate) const FLIGHT_SCHEMA_VERSION: u8 = 1;
/// Upper bound on retained encoded event bytes, newline included — so also
/// the size bound of the persisted history file (one master segment).
pub(crate) const FLIGHT_MAX_BYTES: usize = 1024 * 1024;
/// A dirty recorder is republished at most this often (og ADR 0058).
pub(crate) const FLUSH_INTERVAL: Duration = Duration::from_secs(30);

struct FlightRing {
    lines: VecDeque<String>,
    bytes: usize,
}

impl FlightRing {
    const fn new() -> Self {
        Self {
            lines: VecDeque::new(),
            bytes: 0,
        }
    }

    fn push(&mut self, line: String, max_bytes: usize) {
        self.bytes = self.bytes.saturating_add(line.len() + 1);
        self.lines.push_back(line);
        while self.bytes > max_bytes {
            let Some(old) = self.lines.pop_front() else {
                break;
            };
            self.bytes = self.bytes.saturating_sub(old.len() + 1);
        }
    }

    /// The history file's bytes: every line newline-terminated, `bytes` long.
    fn encoded(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.bytes);
        for line in &self.lines {
            out.extend_from_slice(line.as_bytes());
            out.push(b'\n');
        }
        out
    }
}

/// The persisted recorder of this process, once [`persist_init`] owns the
/// app-data directory. Lock order: `FLIGHT` is never held while taking this.
struct Persisted {
    store: crate::flight_store::FlightStore,
    previous: Vec<String>,
    previous_unclean: bool,
}

static PERSISTED: OnceLock<Mutex<Persisted>> = OnceLock::new();
static DIRTY: AtomicBool = AtomicBool::new(false);

static FLIGHT: Mutex<FlightRing> = Mutex::new(FlightRing::new());
/// One bounded latency histogram per timing name in [`TIMING_NAMES`].
static TIMINGS: Mutex<BTreeMap<&'static str, tine_base::latency::LatencyHist>> =
    Mutex::new(BTreeMap::new());
static START: OnceLock<std::time::Instant> = OnceLock::new();

fn elapsed_ms() -> u64 {
    u64::try_from(
        START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_millis(),
    )
    .unwrap_or(u64::MAX)
}

fn encode(event: &'static str, fields: Map<String, Value>) -> Option<String> {
    let mut line = Map::new();
    line.insert("schemaVersion".into(), json!(FLIGHT_SCHEMA_VERSION));
    line.insert("elapsedMs".into(), json!(elapsed_ms()));
    line.insert("event".into(), json!(event));
    line.extend(fields);
    serde_json::to_string(&line).ok()
}

/// Append one fixed-shape event. `event` is a source literal; every value in
/// `fields` must already be a closed-vocabulary token, a count, a boolean or a
/// duration. O(event size + evictions).
fn record_fixed_event(event: &'static str, fields: Map<String, Value>) {
    let Some(line) = encode(event, fields) else {
        return;
    };
    if let Ok(mut ring) = FLIGHT.lock() {
        ring.push(line, FLIGHT_MAX_BYTES);
    }
    DIRTY.store(true, Ordering::Release);
}

/// GH #809: closed-vocabulary milestones, with a process-local open number.
/// The top-level elapsedMs remains the recorder clock; openElapsedMs is time
/// since prepare (native) or launch (frontend), never a wall clock or label.
/// (`step`, not `stage`: host_slot_guard_tests reads a passed name as a call.)
pub(crate) fn record_workspace_open(
    sequence: u64,
    step: &'static str,
    open_elapsed_ms: u64,
    facts: Map<String, Value>,
) {
    record_fixed_event(
        "workspace.open",
        workspace_open_fields(sequence, step, open_elapsed_ms, facts),
    );
}

fn workspace_open_fields(
    sequence: u64,
    step: &'static str,
    open_elapsed_ms: u64,
    facts: Map<String, Value>,
) -> Map<String, Value> {
    let mut fields = Map::new();
    fields.insert("sequence".into(), json!(sequence));
    fields.insert("stage".into(), json!(step));
    fields.insert("openElapsedMs".into(), json!(open_elapsed_ms));
    fields.extend(facts);
    fields
}

/// Only numeric display facts; unknown or implausible values become null.
pub(crate) fn workspace_display_fields(
    logical: Option<(f64, f64)>,
    monitor_count: Option<usize>,
    target_scale: Option<f64>,
    physical: Option<(u32, u32)>,
) -> Map<String, Value> {
    let mut fields = Map::new();
    let logical = logical.filter(|(w, h)| {
        w.is_finite() && h.is_finite() && *w >= 1.0 && *h >= 1.0 && *w <= 16_384.0 && *h <= 16_384.0
    });
    fields.insert(
        "logicalWidth".into(),
        json!(logical.map(|v| v.0.round() as u32)),
    );
    fields.insert(
        "logicalHeight".into(),
        json!(logical.map(|v| v.1.round() as u32)),
    );
    fields.insert(
        "monitorCount".into(),
        json!(monitor_count.filter(|n| *n <= 64)),
    );
    fields.insert(
        "targetScaleMilli".into(),
        json!(target_scale
            .filter(|s| s.is_finite() && *s >= 0.1 && *s <= 16.0)
            .map(|s| (s * 1000.0).round() as u32)),
    );
    let physical = physical.filter(|(w, h)| *w > 0 && *h > 0 && *w <= 262_144 && *h <= 262_144);
    fields.insert("physicalWidth".into(), json!(physical.map(|v| v.0)));
    fields.insert("physicalHeight".into(), json!(physical.map(|v| v.1)));
    fields
}

#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub(crate) enum WorkspaceFrontendStage {
    PrepareDone,
    OpenCalled,
    OpenReturned,
    DocumentReady,
    BootstrapDone,
    FocusCalled,
    FocusDone,
    Failed,
}

impl WorkspaceFrontendStage {
    fn token(self) -> &'static str {
        match self {
            Self::PrepareDone => "frontend.prepare-done",
            Self::OpenCalled => "frontend.open-called",
            Self::OpenReturned => "frontend.open-returned",
            Self::DocumentReady => "frontend.document-ready",
            Self::BootstrapDone => "frontend.bootstrap-done",
            Self::FocusCalled => "frontend.focus-called",
            Self::FocusDone => "frontend.focus-done",
            Self::Failed => "frontend.failed",
        }
    }
}

/// Async so logging can reach the recorder even while the native loop is
/// blocked constructing a webview. No frontend string enters the recorder.
#[tine_interface::command]
pub(crate) async fn diagnostic_workspace_open(
    sequence: u64,
    stage: WorkspaceFrontendStage,
    open_elapsed_ms: u64,
) {
    record_workspace_open(sequence, stage.token(), open_elapsed_ms, Map::new());
}

pub(crate) fn record_main_thread_stall(threshold_ms: u64, delay_ms: u64, recovered: bool) {
    record_fixed_event(
        "runtime.main_thread_stall",
        main_thread_stall_fields(threshold_ms, delay_ms, recovered),
    );
}

fn main_thread_stall_fields(
    threshold_ms: u64,
    delay_ms: u64,
    recovered: bool,
) -> Map<String, Value> {
    let mut fields = Map::new();
    fields.insert("thresholdMs".into(), json!(threshold_ms));
    fields.insert("delayMs".into(), json!(delay_ms));
    fields.insert("recovered".into(), json!(recovered));
    fields
}

/// GH #713: a native window's webview could not be built. `window` names the
/// creation path and so which WebView2 environment it used: `"graph"` builds a
/// new environment (wry `create_environment`, no opener to share), `"workspace"`
/// shares its opener's. The HRESULT is the only part of `error` kept.
/// `openWindows` counts webview windows still open; `buildMs` is how long the
/// failed build took. The recorder's `elapsedMs` is the process (and so the
/// first environment's) age; a `frontend.health` heartbeat gap shows a sleep.
pub(crate) fn record_window_create_failed(
    window: &'static str,
    error: &str,
    open_windows: usize,
    build_ms: u64,
) {
    record_fixed_event(
        "window.create_failed",
        window_create_failed_fields(window, error, open_windows, build_ms),
    );
}

fn window_create_failed_fields(
    window: &'static str,
    error: &str,
    open_windows: usize,
    build_ms: u64,
) -> Map<String, Value> {
    let mut fields = Map::new();
    fields.insert("window".into(), json!(window));
    fields.insert(
        "hresult".into(),
        json!(hresult_in(error).map(|code| format!("0x{code:08X}"))),
    );
    fields.insert("openWindows".into(), json!(open_windows));
    fields.insert("buildMs".into(), json!(build_ms));
    fields
}

/// The HRESULT a WebView2 error's text carries (`HRESULT(0x80010108)`, as the
/// `windows` crate prints it), or `None`. O(message length).
fn hresult_in(error: &str) -> Option<u32> {
    let digits = error.split_once("HRESULT(0x")?.1.get(..8)?;
    u32::from_str_radix(digits, 16).ok()
}

/// Start the recorder's clock and record which build this run is: fixed tokens
/// only, so a report can tell an x86 session from an x64 one (GH #594). Call
/// once, first thing in `run()`.
pub(crate) fn flight_init() {
    START.get_or_init(std::time::Instant::now);
    record_fixed_event("runtime.started", runtime_started_fields());
}

fn runtime_started_fields() -> Map<String, Value> {
    let mut fields = Map::new();
    fields.insert("version".into(), json!(env!("CARGO_PKG_VERSION")));
    fields.insert("arch".into(), json!(std::env::consts::ARCH));
    fields
}

/// Record a panic as location, thread name and payload kind — never the
/// payload. Called from the panic hook, so it only TRIES the lock: a panic
/// raised while the recorder lock is held loses this event instead of
/// deadlocking.
pub(crate) fn record_panic(info: &std::panic::PanicHookInfo<'_>) {
    let mut fields = Map::new();
    fields.insert(
        "location".into(),
        info.location()
            .map(|location| format!("{}:{}", location.file(), location.line()))
            .unwrap_or_else(|| "unknown".into())
            .into(),
    );
    fields.insert(
        "thread".into(),
        std::thread::current().name().unwrap_or("unnamed").into(),
    );
    let message_kind = if info.payload().is::<&str>() {
        "str"
    } else if info.payload().is::<String>() {
        "string"
    } else {
        "non_string"
    };
    fields.insert("messageKind".into(), message_kind.into());
    let Some(line) = encode("runtime.panic", fields) else {
        return;
    };
    let Ok(mut ring) = FLIGHT.try_lock() else {
        return;
    };
    ring.push(line, FLIGHT_MAX_BYTES);
    // A panic crate code provokes and catches on purpose (an index probe
    // narrowing a failed build to its bad file, one per probe build) ends no
    // process: the flusher publishes it, no sync per panic.
    if tine_base::diag_line::panics_contained() {
        DIRTY.store(true, Ordering::Release);
        return;
    }
    let encoded = ring.encoded();
    drop(ring);
    // The process may be about to die: publish now, but never wait on a lock
    // the panicking thread might hold.
    if let Some(Ok(persisted)) = PERSISTED.get().map(Mutex::try_lock) {
        let _ = persisted.store.write_history(&encoded);
    }
}

/// Own `<app data>/diagnostics`: read the previous run, arm this run's
/// unclean-exit marker, publish the events recorded so far and start the
/// flusher. Call once from `setup()` (after the single-instance plugin has
/// forwarded a second launch). A directory another live process owns, or any
/// I/O failure, leaves this run in memory only; startup never fails here.
pub(crate) fn persist_init(dir: PathBuf) {
    let opened = match crate::flight_store::FlightStore::open(&dir) {
        Ok(opened) => opened,
        Err(error) => {
            crate::debug::diag_private("flight-history-unavailable", error.to_string());
            return;
        }
    };
    let previous_unclean = opened.previous_unclean;
    let persisted = Persisted {
        store: opened.store,
        previous: opened.previous,
        previous_unclean,
    };
    if PERSISTED.set(Mutex::new(persisted)).is_err() {
        return;
    }
    if previous_unclean {
        record_fixed_event("runtime.previous_exit_unclean", Map::new());
    }
    flush_now();
    let _ = std::thread::Builder::new()
        .name("flight-flush".into())
        .spawn(|| loop {
            std::thread::sleep(FLUSH_INTERVAL);
            if DIRTY.load(Ordering::Acquire) {
                flush_now();
            }
        });
}

/// Republish this run's events if the recorder is persisted. O(retained
/// bytes) ≤ [`FLIGHT_MAX_BYTES`]; a failed write keeps the events dirty for
/// the next attempt and is noted only in the opt-in debug log.
fn flush_now() {
    let Some(persisted) = PERSISTED.get() else {
        return;
    };
    DIRTY.store(false, Ordering::Release);
    let encoded = match FLIGHT.lock() {
        Ok(ring) => ring.encoded(),
        Err(_) => return,
    };
    let Ok(persisted) = persisted.lock() else {
        return;
    };
    if let Err(error) = persisted.store.write_history(&encoded) {
        DIRTY.store(true, Ordering::Release);
        crate::debug::diag_private("flight-history-write-failed", error.to_string());
    }
}

fn set_session_active(active: bool) {
    let Some(persisted) = PERSISTED.get() else {
        return;
    };
    if let Ok(persisted) = persisted.lock() {
        if let Err(error) = persisted.store.set_session_active(active) {
            crate::debug::diag_private("flight-marker-write-failed", error.to_string());
        }
    }
}

/// The orderly end of a run (`RunEvent::Exit`): record it, publish the
/// history, then clear the unclean-exit marker.
pub(crate) fn mark_clean_shutdown() {
    record_fixed_event("runtime.clean_shutdown", Map::new());
    flush_now();
    set_session_active(false);
}

/// GH #426. A mobile OS reaps a hidden app without notice, so on Android and
/// iOS the recorded session follows visibility: it ends when the app is hidden
/// and restarts when the user returns. Desktop ignores this — a minimised
/// window is still a live session whose crash the recorder must report, and
/// `RunEvent::Exit` is its orderly end.
#[tine_interface::command]
pub(crate) async fn diagnostic_session_active(active: bool) {
    if !cfg!(mobile) {
        return;
    }
    let mut fields = Map::new();
    fields.insert("active".into(), json!(active));
    record_fixed_event("runtime.session_active", fields);
    // The history and the marker are fsynced (R3): off the main thread.
    let _ = crate::state::off_ui(move || {
        flush_now();
        set_session_active(active);
        Ok(())
    })
    .await;
}

/// Whether the recorder is persisted, and whether the previous run ended
/// without an orderly shutdown. O(1).
pub(crate) fn persisted_state() -> (bool, bool) {
    match PERSISTED.get().map(Mutex::lock) {
        Some(Ok(persisted)) => (true, persisted.previous_unclean),
        _ => (false, false),
    }
}

/// How one external batch fared in the watcher: milliseconds and counts, never
/// a path. Carried by `watcher.batch` events and the watcher's devtools ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct WatcherTiming {
    /// "inotify" or "poll" (a poll cycle, chosen or after a refused watch).
    pub(crate) mode: &'static str,
    /// Exact event paths in the batch (0 for a pure full diff).
    pub(crate) event_paths: usize,
    /// Whether the full stat diff ran (poll, unclassifiable event, burst).
    pub(crate) full_diff: bool,
    /// First notification -> reconcile start; `None` for a poll cycle.
    pub(crate) event_to_reconcile_ms: Option<u64>,
    /// Reconcile start -> last window event emitted.
    pub(crate) reconcile_ms: u64,
    /// First notification -> last window event emitted.
    pub(crate) event_to_emit_ms: Option<u64>,
}

/// Record one externally caused graph publication that reached a window
/// (`watcher.batch`): how many page events it carried, whether the sync
/// conflict list changed and, when the watcher measured it, the batch's timing
/// (so a report can show that external edits arrived slowly). No page names or
/// paths. Unit cost: one ring line of about 200 bytes per external batch; an
/// edit of your own writes none.
pub(crate) fn record_watcher_batch(
    pages: usize,
    conflicts_changed: bool,
    timing: Option<&WatcherTiming>,
) {
    let mut fields = Map::new();
    fields.insert("pages".into(), json!(pages));
    fields.insert("conflictsChanged".into(), json!(conflicts_changed));
    if let Some(timing) = timing {
        fields.insert("mode".into(), json!(timing.mode));
        fields.insert("eventPaths".into(), json!(timing.event_paths));
        fields.insert("fullDiff".into(), json!(timing.full_diff));
        fields.insert(
            "eventToReconcileMs".into(),
            json!(timing.event_to_reconcile_ms),
        );
        fields.insert("reconcileMs".into(), json!(timing.reconcile_ms));
        fields.insert("eventToEmitMs".into(), json!(timing.event_to_emit_ms));
    }
    record_fixed_event("watcher.batch", fields);
}

/// The OS refused (or restored) live notifications for a graph root; the
/// watcher polls meanwhile (`watcher.refused`, fixed shape, no path or message).
pub(crate) fn record_watch_refused(refused: bool) {
    let mut fields = Map::new();
    fields.insert("refused".into(), json!(refused));
    record_fixed_event("watcher.refused", fields);
}

/// Commands whose own timing would only describe the recorder.
const SELF_COMMANDS: [&str; 10] = [
    "diagnostic_timing_event",
    "diagnostic_workspace_open",
    "diagnostic_ipc_event",
    "diagnostic_frontend_event",
    "diagnostic_report",
    "diagnostic_session_active",
    "save_diagnostic_report",
    "clear_diagnostics",
    "debug_info",
    "debug_log",
];

/// Record that an IPC command crossed the slow threshold, completed after
/// being slow, or failed (`ipc.command`). The name must be a registered
/// command ([`crate::command_surface::is_known_command`]) and the phase one of
/// `slow`/`completed`/`failed`; anything else is dropped unrecorded.
#[tine_interface::command]
pub(crate) fn diagnostic_ipc_event(command: String, phase: String, elapsed_ms: u64) {
    if !crate::command_surface::is_known_command(&command)
        || SELF_COMMANDS.contains(&command.as_str())
        || !matches!(phase.as_str(), "slow" | "completed" | "failed")
    {
        return;
    }
    let mut fields = Map::new();
    fields.insert("command".into(), json!(command));
    fields.insert("phase".into(), json!(phase));
    fields.insert("elapsedMs".into(), json!(elapsed_ms));
    record_fixed_event("ipc.command", fields);
}

/// The closed set of timings the report keeps a histogram for (GH #623: the
/// focus-return stall was invisible because only commands slower than 500 ms
/// were recorded). `rescan.*` are measured by the backend, `focus.*` by the
/// window around one focus rescan (IPC round trip, wait for the completion
/// event, graph-change applications, whole refresh, and how long the "Refreshing
/// changes from disk" notice was visible), and the rest are page-load commands
/// reported by the frontend. The command registry generates names for all
/// timed calls and for those soon after a window focus return (`.afterFocus`).
/// Each slice is sorted and consists of static names (I-5).
const TIMING_NAMES: &[&[&str]] = &[
    &[
        "focus.apply",
        "focus.banner",
        "focus.ipc",
        "focus.total",
        "focus.wait",
        "rescan.queue",
        "rescan.scan",
    ],
    crate::COMMAND_TIMING_NAMES,
];

/// Count one duration under a registered timing name; any other name is
/// dropped. O(log n), bounded memory (one fixed-size histogram per name).
pub(crate) fn record_timing(name: &str, elapsed: Duration) {
    let Some(name) = TIMING_NAMES
        .iter()
        .find_map(|names| names.binary_search(&name).ok().map(|index| names[index]))
    else {
        return;
    };
    if let Ok(mut timings) = TIMINGS.lock() {
        timings.entry(name).or_default().record(elapsed);
    }
}

/// Count one frontend-measured duration (`diagnostic_timing_event`). The name
/// must be one of [`TIMING_NAMES`]; anything else is dropped unrecorded.
#[tine_interface::command]
pub(crate) fn diagnostic_timing_event(name: String, elapsed_ms: u64) {
    record_timing(&name, Duration::from_millis(elapsed_ms));
}

fn timings_json() -> Value {
    let timings = TIMINGS.lock().map(|t| t.clone()).unwrap_or_default();
    Value::Object(
        timings
            .iter()
            .map(|(name, hist)| ((*name).to_owned(), hist.to_json()))
            .collect(),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub(crate) enum DiagnosticFrontendKind {
    UncaughtError,
    UnhandledRejection,
    HeartbeatDelay,
    UpdaterFailure,
    UpdaterManualOnly,
    CloseDiscardedUnsaved,
    ErrorToast,
    JournalFeed,
    PageOpenRefused,
    EditorFocusMissed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub(crate) enum JournalFeedReason {
    TemplateDeferred,
    TemplateStale,
    TemplateError,
    TemplateDayChanged,
    ActiveEdit,
    OwnerRetired,
    WindowUnbound,
    ReadStale,
    DayMismatch,
    GenerationChanged,
    AdmissionStale,
    AdmissionRefused,
    FeedError,
    RouteUnpublished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub(crate) enum JournalFeedCause {
    EmptyRejection,
    OtherRejection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub(crate) enum DiscardReason {
    Failed,
    StillSaving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub(crate) enum UpdaterFailureStage {
    ManifestFetch,
    ManifestParse,
    TargetSelection,
    Download,
    SignatureVerification,
    Install,
    Relaunch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub(crate) enum UpdaterFailureCause {
    Network,
    InvalidManifest,
    UnsupportedTarget,
    InvalidSignature,
    InstallFailed,
    RelaunchFailed,
    Unknown,
}

mod editor_focus;
mod page_open;

/// Record closed frontend health, updater, close, toast, journal-feed,
/// page-refusal and editor-focus facts. Free text never enters these event fields.
#[tine_interface::command]
#[allow(clippy::too_many_arguments)]
pub(crate) fn diagnostic_frontend_event(
    kind: DiagnosticFrontendKind,
    line: Option<u64>,
    column: Option<u64>,
    delay_ms: Option<u64>,
    updater_stage: Option<UpdaterFailureStage>,
    updater_cause: Option<UpdaterFailureCause>,
    close_reason: Option<DiscardReason>,
    pages: Option<u64>,
    journal_feed_reason: Option<JournalFeedReason>,
    journal_feed_cause: Option<JournalFeedCause>,
    page_open: Option<page_open::Refusal>,
    editor_focus: Option<editor_focus::Missed>,
) {
    match kind {
        DiagnosticFrontendKind::PageOpenRefused => page_open::record(page_open),
        DiagnosticFrontendKind::EditorFocusMissed => editor_focus::record(editor_focus),
        DiagnosticFrontendKind::JournalFeed => {
            if let Some(fields) = journal_feed_event_fields(journal_feed_reason, journal_feed_cause)
            {
                record_fixed_event("journal.feed", fields);
            }
        }
        other => {
            if let Some((event, fields)) = frontend_event_fields(
                other,
                line,
                column,
                delay_ms,
                updater_stage,
                updater_cause,
                close_reason,
                pages,
            ) {
                record_fixed_event(event, fields);
            }
        }
    }
}

/// GH #671: closed vocabulary enforced at deserialization so graph content can
/// never enter journal-feed diagnostic fields.
fn journal_feed_event_fields(
    reason: Option<JournalFeedReason>,
    cause: Option<JournalFeedCause>,
) -> Option<Map<String, Value>> {
    let reason = reason?;
    let mut fields = Map::new();
    fields.insert("reason".into(), json!(reason));
    if let Some(cause) = cause {
        fields.insert("cause".into(), json!(cause));
    }
    Some(fields)
}

/// GH #181: a link's quick closed-graph check ruled out `ruled_out` graphs and
/// no graph resolved the target, so they were fully opened; `rescued` of them
/// held it (each one a prefilter false negative). Counts only, never paths.
pub(crate) fn link_probe_rescue(ruled_out: u64, rescued: u64) {
    let mut fields = Map::new();
    fields.insert("ruledOut".into(), json!(ruled_out));
    fields.insert("rescued".into(), json!(rescued));
    record_fixed_event("link.probe.rescue", fields);
}

/// Capture the typed native failure before the bridge turns it into free text.
/// Error messages can contain graph paths and must never enter this report.
pub(crate) fn journal_feed_io_failure(kind: std::io::ErrorKind) {
    let mut fields = Map::new();
    fields.insert("reason".into(), json!(journal_feed_io_reason(kind)));
    record_fixed_event("journal.feed.read_failed", fields);
}

fn journal_feed_io_reason(kind: std::io::ErrorKind) -> &'static str {
    use std::io::ErrorKind;
    match kind {
        ErrorKind::PermissionDenied => "permission-denied",
        ErrorKind::NotFound => "not-found",
        ErrorKind::BrokenPipe => "broken-pipe",
        ErrorKind::InvalidData => "invalid-data",
        ErrorKind::Interrupted => "interrupted",
        ErrorKind::TimedOut => "timed-out",
        _ => "other-io",
    }
}

#[allow(clippy::too_many_arguments)]
fn frontend_event_fields(
    kind: DiagnosticFrontendKind,
    line: Option<u64>,
    column: Option<u64>,
    delay_ms: Option<u64>,
    updater_stage: Option<UpdaterFailureStage>,
    updater_cause: Option<UpdaterFailureCause>,
    close_reason: Option<DiscardReason>,
    pages: Option<u64>,
) -> Option<(&'static str, Map<String, Value>)> {
    let mut fields = Map::new();
    match kind {
        DiagnosticFrontendKind::CloseDiscardedUnsaved => {
            let reason = close_reason?;
            fields.insert("reason".into(), json!(reason));
            fields.insert("pages".into(), json!(pages.unwrap_or(0)));
            Some(("runtime.close_discarded_unsaved", fields))
        }
        DiagnosticFrontendKind::ErrorToast => Some(("frontend.error_toast", fields)),
        DiagnosticFrontendKind::UpdaterManualOnly => {
            fields.insert("reason".into(), json!("x86"));
            Some(("updater.manual_only", fields))
        }
        DiagnosticFrontendKind::UpdaterFailure => {
            fields.insert("stage".into(), json!(updater_stage?));
            fields.insert("cause".into(), json!(updater_cause?));
            Some(("updater.failure", fields))
        }
        DiagnosticFrontendKind::UncaughtError
        | DiagnosticFrontendKind::UnhandledRejection
        | DiagnosticFrontendKind::HeartbeatDelay => {
            fields.insert("kind".into(), json!(kind));
            fields.insert("line".into(), json!(line));
            fields.insert("column".into(), json!(column));
            fields.insert("delayMs".into(), json!(delay_ms));
            Some(("frontend.health", fields))
        }
        DiagnosticFrontendKind::JournalFeed
        | DiagnosticFrontendKind::PageOpenRefused
        | DiagnosticFrontendKind::EditorFocusMissed => None,
    }
}

/// The CPU architecture this binary was built for (`x86`, `x86_64`,
/// `aarch64`, …). The updater uses it to keep the experimental 32-bit Windows
/// build on manual updates. O(1); never fails.
#[tine_interface::command]
pub(crate) fn app_architecture() -> &'static str {
    std::env::consts::ARCH
}

fn safe_build_commit(value: String) -> Option<String> {
    (value.len() >= 7 && value.len() <= 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then_some(value)
}

fn safe_build_time(value: String) -> Option<String> {
    (value.len() <= 64
        && value.bytes().all(|byte| {
            byte.is_ascii_digit() || matches!(byte, b'-' | b':' | b'.' | b'T' | b'Z' | b'+')
        }))
    .then_some(value)
}

/// A diagnostic report the user reviews before sharing it.
#[derive(Clone, Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct DiagnosticReport {
    pub(crate) text: String,
    pub(crate) suggested_file_name: String,
}

fn build_diagnostic_report(
    graph_bindings: Option<usize>,
    graphs: Vec<Value>,
    build_commit: String,
    build_time: String,
    defender: crate::defender::Realtime,
) -> DiagnosticReport {
    let parse = |lines: &mut dyn Iterator<Item = &String>| -> Vec<Value> {
        lines
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    };
    let events = FLIGHT
        .lock()
        .map(|ring| parse(&mut ring.lines.iter()))
        .unwrap_or_default();
    let (retained, previous_unclean) = persisted_state();
    let previous = match PERSISTED.get().map(Mutex::lock) {
        Some(Ok(persisted)) => parse(&mut persisted.previous.iter()),
        _ => Vec::new(),
    };
    let generated_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0);
    let report = json!({
        "schemaVersion": FLIGHT_SCHEMA_VERSION,
        "generatedAtUnixMs": generated_at,
        "app": {
            "version": env!("CARGO_PKG_VERSION"),
            "buildCommit": safe_build_commit(build_commit),
            "buildTime": safe_build_time(build_time),
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
        },
        "privacy": {
            "automaticUpload": false,
            "containsGraphContent": false,
            // Counts, quantiles and durations of the open graphs (the `graphs`
            // section): numbers only, never a name, text or hash of either (I-5).
            "containsGraphStatistics": true,
            "containsPaths": false,
            "containsPageTitles": false,
            "containsQueriesOrUrls": false,
            "containsCredentials": false,
            "verboseDebugLogIncluded": false,
        },
        "runtime": {
            "recorderActive": true,
            "retainedAcrossRuns": retained,
            "previousExitUnclean": previous_unclean,
            "verboseDebugEnabled": crate::debug::debug_enabled(),
            "graphStateUnavailable": graph_bindings.is_none(),
            "graphBindings": graph_bindings.unwrap_or(0),
            // Windows Defender real-time protection (GH #623): a closed token,
            // `not-applicable` off Windows. Read-only probe, no administrator.
            "windowsDefenderRealtime": defender.token(),
        },
        "graphs": graphs,
        // Fixed-size latency histograms of the closed TIMING_NAMES (GH #623).
        "latency": timings_json(),
        "sessions": { "previous": previous, "current": events },
    });
    DiagnosticReport {
        text: serde_json::to_string_pretty(&report).unwrap_or_else(|_| {
            "{\"schemaVersion\":1,\"error\":\"report_serialization_failed\"}".into()
        }),
        suggested_file_name: format!("tine-diagnostics-{generated_at}.json"),
    }
}

fn graph_diagnostics(store: &tine_store::Store) -> Value {
    let mut report = store.diagnostics();
    // No launch-by-launch container path is persisted. The remembered graph
    // can predate the previous launch (e.g. a launch that never opened a graph),
    // so expose that useful comparison separately without claiming more.
    report["storage"]["iosAppContainerPathChangedSincePreviousLaunch"] =
        json!(if std::env::consts::OS == "ios" {
            "unknown"
        } else {
            "not-applicable"
        });
    report["storage"]["iosAppContainerComparedWithLastRememberedGraph"] =
        json!(crate::root_identity::container_change());
    report
}

/// Launch timings and graph-shape statistics of every open graph (GH #623):
/// reporters cannot share a graph, so the dump carries the numbers that
/// diagnose its performance instead. Statistics only, built by
/// `Store::diagnostics`. Runs on a blocking thread: the shape pass walks every
/// parsed page and may pay a one-time projection parse.
async fn collect_graph_diagnostics(app: &tauri::AppHandle) -> (Option<usize>, Vec<Value>) {
    let slots = {
        let state = tauri::Manager::state::<AppState>(app);
        state.graphs.read().ok().map(|graphs| graphs.entries())
    };
    let Some(slots) = slots else {
        return (None, Vec::new());
    };
    let bindings = slots.len();
    let graphs = tauri::async_runtime::spawn_blocking(move || {
        slots
            .iter()
            .map(|(_, slot)| graph_diagnostics(&slot.store))
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    (Some(bindings), graphs)
}

/// Windows Defender real-time protection, probed off the async executor (a
/// PowerShell start on Windows; a constant elsewhere).
async fn probe_defender() -> crate::defender::Realtime {
    tauri::async_runtime::spawn_blocking(crate::defender::probe)
        .await
        .unwrap_or(crate::defender::Realtime::Unknown)
}

/// Memory-only renderer samples supplied at export, never persisted as events.
#[derive(serde::Deserialize, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct RendererStalls {
    threshold_ms: u32,
    capacity: u32,
    supported: Vec<RendererObserver>,
    stalls: Vec<RendererStall>,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
enum RendererObserver {
    LongAnimationFrame,
    Event,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
enum RendererStallKind {
    Frame,
    KeyFrame,
    Loaf,
    Event,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields = nullable))]
#[serde(rename_all = "camelCase")]
struct RendererStall {
    kind: RendererStallKind,
    start_time: f64,
    duration: f64,
    blocking_duration: Option<f64>,
    scripts: Option<Vec<RendererScript>>,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields = nullable))]
struct RendererScript {
    source: Option<String>,
    position: Option<u64>,
    duration: f64,
}

// Export-only addition: never enters the persisted flight recorder.
fn with_renderer(
    mut report: DiagnosticReport,
    renderer: Option<RendererStalls>,
) -> DiagnosticReport {
    if let Some(mut renderer) = renderer {
        renderer.capacity = 32;
        renderer.threshold_ms = 100;
        renderer.supported.truncate(2);
        renderer.stalls.truncate(32);
        for stall in &mut renderer.stalls {
            if let Some(scripts) = &mut stall.scripts {
                scripts.truncate(8);
                for script in scripts {
                    if script.source.as_ref().is_some_and(|s| {
                        s.len() > 120
                            || !s.ends_with(".js")
                            || !s
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                    }) {
                        script.source = None;
                    }
                }
            }
        }
        if let Ok(mut value) = serde_json::from_str::<Value>(&report.text) {
            value["renderer"] = json!(renderer);
            if let Ok(text) = serde_json::to_string_pretty(&value) {
                report.text = text;
            }
        }
    }
    report
}

/// Build the report: validated build metadata, graph statistics, retained
/// events, and the bounded renderer snapshot. An unreadable graph registry is
/// reported as a flag.
#[tine_interface::command]
pub(crate) async fn diagnostic_report(
    app: tauri::AppHandle,
    build_commit: String,
    build_time: String,
    renderer: Option<RendererStalls>,
) -> DiagnosticReport {
    let (graph_bindings, graphs) = collect_graph_diagnostics(&app).await;
    let defender = probe_defender().await;
    with_renderer(
        build_diagnostic_report(graph_bindings, graphs, build_commit, build_time, defender),
        renderer,
    )
}

/// Save a freshly built report where the user chooses (desktop save dialog).
/// `false` when the user cancelled. Mobile has no save dialog: Copy report.
#[tine_interface::command]
pub(crate) async fn save_diagnostic_report(
    app: tauri::AppHandle,
    build_commit: String,
    build_time: String,
    renderer: Option<RendererStalls>,
) -> Result<bool, String> {
    let (graph_bindings, graphs) = collect_graph_diagnostics(&app).await;
    let defender = probe_defender().await;
    let report = with_renderer(
        build_diagnostic_report(graph_bindings, graphs, build_commit, build_time, defender),
        renderer,
    );
    #[cfg(desktop)]
    {
        use tauri_plugin_dialog::DialogExt as _;
        let suggested = report.suggested_file_name.clone();
        let chosen = tauri::async_runtime::spawn_blocking(move || {
            app.dialog()
                .file()
                .set_file_name(suggested)
                .add_filter("JSON", &["json"])
                .blocking_save_file()
        })
        .await
        .map_err(|_| "The save dialog failed.".to_owned())?;
        let Some(chosen) = chosen else {
            return Ok(false);
        };
        let path = chosen
            .into_path()
            .map_err(|_| "The chosen destination is not a local file.".to_owned())?;
        crate::flight_store::FlightStore::save_report(&path, &report.text).map_err(|error| {
            crate::debug::diag_private("diagnostic-report-save-failed", error.to_string());
            "The diagnostic report could not be saved.".to_owned()
        })?;
        Ok(true)
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, report);
        Err("Save report is available on desktop; use Copy report on this device.".into())
    }
}

/// Drop every retained event of this run and the previous one, record
/// `diagnostics.cleared` and republish the history. O(1) plus one flush.
#[tine_interface::command]
pub(crate) async fn clear_diagnostics() {
    if let Ok(mut ring) = FLIGHT.lock() {
        *ring = FlightRing::new();
    }
    if let Ok(mut timings) = TIMINGS.lock() {
        timings.clear();
    }
    if let Some(Ok(mut persisted)) = PERSISTED.get().map(Mutex::lock) {
        persisted.previous.clear();
    }
    record_fixed_event("diagnostics.cleared", Map::new());
    // The cleared history is fsynced (R3): off the main thread.
    let _ = crate::state::off_ui(|| {
        flush_now();
        Ok(())
    })
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_open_event_has_only_the_fixed_stage_sequence_and_clocks() {
        for token in [
            "prepare-done",
            "open-called",
            "open-returned",
            "document-ready",
            "bootstrap-done",
            "focus-called",
            "focus-done",
            "failed",
        ] {
            let stage: WorkspaceFrontendStage = serde_json::from_value(json!(token)).unwrap();
            let line = encode(
                "workspace.open",
                workspace_open_fields(7, stage.token(), 42, Map::new()),
            )
            .unwrap();
            let value: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(value.as_object().unwrap().len(), 6);
            assert_eq!(value["event"], "workspace.open");
            assert_eq!(value["sequence"], 7);
            assert_eq!(value["stage"], format!("frontend.{token}"));
            assert_eq!(value["openElapsedMs"], 42);
            assert_eq!(value["schemaVersion"], 1);
            assert!(value["elapsedMs"].is_u64());
        }
        for private in ["/private/graph", "Secret page", "native.build-returned", ""] {
            assert!(serde_json::from_value::<WorkspaceFrontendStage>(json!(private)).is_err());
        }
    }

    #[test]
    fn workspace_display_facts_are_numeric_bounded_and_unknown_is_null() {
        let fields =
            workspace_display_fields(Some((900.0, 760.0)), Some(6), Some(1.5), Some((1350, 1140)));
        assert_eq!(
            json!(fields),
            json!({"logicalWidth":900,"logicalHeight":760,
            "monitorCount":6,"targetScaleMilli":1500,"physicalWidth":1350,"physicalHeight":1140})
        );
        let line = encode(
            "workspace.open",
            workspace_open_fields(8, "native.prepared", 12, fields),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&line).unwrap()["monitorCount"],
            6
        );
        for fields in [
            workspace_display_fields(None, None, None, None),
            workspace_display_fields(
                Some((f64::NAN, 760.0)),
                Some(65),
                Some(f64::INFINITY),
                Some((0, 1140)),
            ),
            workspace_display_fields(
                Some((16_385.0, 760.0)),
                Some(65),
                Some(17.0),
                Some((262_145, 1140)),
            ),
        ] {
            assert!(fields.values().all(Value::is_null));
        }
    }

    #[test]
    fn main_thread_stall_event_has_a_fixed_numeric_shape() {
        for recovered in [false, true] {
            let line = encode(
                "runtime.main_thread_stall",
                main_thread_stall_fields(2000, 2100, recovered),
            )
            .unwrap();
            let value: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(value.as_object().unwrap().len(), 6);
            assert_eq!(value["thresholdMs"], 2000);
            assert_eq!(value["delayMs"], 2100);
            assert_eq!(value["recovered"], recovered);
            assert_eq!(value["event"], "runtime.main_thread_stall");
        }
    }

    #[test]
    fn window_create_failure_keeps_the_hresult_and_nothing_else_of_the_error() {
        // GH #713, the reporter's text verbatim (0.9.0-beta.12, Windows).
        let reported = "runtime error: failed to create webview: WebView2 error: \
            WindowsError(Error { code: HRESULT(0x80010108), message: \"The object \
            invoked has disconnected from its clients.\" })";
        let line = encode(
            "window.create_failed",
            window_create_failed_fields("graph", reported, 2, 3277),
        )
        .unwrap();
        let value: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 7);
        assert_eq!(value["event"], "window.create_failed");
        assert_eq!(value["window"], "graph");
        assert_eq!(value["hresult"], "0x80010108");
        assert_eq!(value["openWindows"], 2);
        assert_eq!(value["buildMs"], 3277);
        assert!(!line.contains("disconnected"));

        // Another platform's (or a private) message keeps no text at all.
        for error in [
            "failed to create webview: /home/someone/Private Graph",
            "WebView2 error: HRESULT(0x8001",
            "HRESULT(0xZZZZZZZZ)",
        ] {
            let fields = window_create_failed_fields("workspace", error, 1, 5);
            assert_eq!(fields["hresult"], Value::Null, "{error}");
            assert!(!serde_json::to_string(&fields).unwrap().contains("Private"));
        }
    }

    #[test]
    fn renderer_ipc_accepts_omitted_attribution() {
        let minimal = json!({
            "kind": "loaf", "startTime": 1, "duration": 200,
            "scripts": [{ "duration": 100 }]
        });
        let sample: RendererStall = serde_json::from_value(minimal).unwrap();
        assert_eq!(
            serde_json::to_value(sample).unwrap(),
            json!({
                "kind": "loaf", "startTime": 1.0, "duration": 200.0,
                "blockingDuration": null,
                "scripts": [{ "source": null, "position": null, "duration": 100.0 }]
            })
        );
    }

    #[test]
    fn renderer_export_bounds_samples_and_redacts_script_paths() {
        let sample = json!({"kind":"loaf", "startTime":1, "duration":200,
            "scripts": (0..12).map(|_| json!({"source":"/private/graph.js", "duration":100})).collect::<Vec<_>>()});
        let renderer = serde_json::from_value(json!({"thresholdMs":0,"capacity":999,
            "supported":["event"],"stalls":vec![sample; 100]}))
        .unwrap();
        let report = with_renderer(
            DiagnosticReport {
                text: "{}".into(),
                suggested_file_name: "test.json".into(),
            },
            Some(renderer),
        );
        let value: Value = serde_json::from_str(&report.text).unwrap();
        assert_eq!(value["renderer"]["stalls"].as_array().unwrap().len(), 32);
        assert_eq!(
            value["renderer"]["stalls"][0]["scripts"]
                .as_array()
                .unwrap()
                .len(),
            8
        );
        assert_eq!(value["renderer"]["capacity"], 32);
        assert!(!report.text.contains("private"));
        assert!(!report.text.contains("graph.js"));
    }

    fn production() -> &'static str {
        include_str!("flight.rs")
            .split("#[cfg(test)]")
            .next()
            .expect("production precedes tests")
    }

    #[test]
    fn the_ring_evicts_oldest_events_and_stays_bounded() {
        let mut ring = FlightRing::new();
        for index in 0..10 {
            ring.push(format!("{index:0>40}"), 100);
        }
        assert!(ring.bytes <= 100, "{}", ring.bytes);
        assert_eq!(ring.lines.len(), 2);
        assert!(ring.lines.back().unwrap().ends_with('9'));
    }

    #[test]
    fn a_report_carries_recorded_events_and_the_build_but_no_free_text() {
        diagnostic_ipc_event("page_submit".into(), "slow".into(), 612);
        diagnostic_ipc_event(
            "/home/someone/graph/pages/secret.md".into(),
            "slow".into(),
            1,
        );
        let report = build_diagnostic_report(
            Some(1),
            Vec::new(),
            "abcdef1".into(),
            "/home/x".into(),
            crate::defender::Realtime::NotApplicable,
        );
        let parsed: Value = serde_json::from_str(&report.text).unwrap();
        let events = parsed["sessions"]["current"].as_array().unwrap();
        assert!(events.iter().any(|event| event["event"] == "ipc.command"
            && event["command"] == "page_submit"
            && event["elapsedMs"] == 612));
        assert_eq!(parsed["app"]["buildCommit"], "abcdef1");
        assert!(parsed["app"]["buildTime"].is_null());
        assert_eq!(parsed["runtime"]["retainedAcrossRuns"], false);
        assert!(!report.text.contains("/home/"), "{}", report.text);
        assert!(!report.text.contains("secret"), "{}", report.text);
    }

    #[test]
    fn storage_report_is_copyable_and_private() {
        let dir = tempfile::tempdir().unwrap();
        let secret = "Secret SB2 medical page";
        std::fs::create_dir(dir.path().join("pages")).unwrap();
        std::fs::write(
            dir.path().join("pages").join(format!("{secret}.md")),
            "- private note body",
        )
        .unwrap();
        let store = tine_store::Store::open(dir.path(), Default::default())
            .unwrap()
            .0;
        let _ = store.whole_graph();
        store.record_draft_namespace_adoption(tine_store::DraftAdoptionReason::UserRecovery);
        let report = build_diagnostic_report(
            Some(1),
            vec![graph_diagnostics(&store)],
            String::new(),
            String::new(),
            crate::defender::Realtime::NotApplicable,
        );
        let parsed: Value = serde_json::from_str(&report.text).unwrap();
        let storage = &parsed["graphs"][0]["storage"];
        assert_eq!(storage["pageSaves"]["uncertain"], 0);
        assert_eq!(storage["draftNamespaceAdoptions"]["userRecovery"], 1);
        assert_eq!(storage["backendClass"], "unclassified");
        assert_eq!(
            storage["iosAppContainerComparedWithLastRememberedGraph"],
            crate::root_identity::container_change()
        );
        assert_eq!(
            storage["iosAppContainerPathChangedSincePreviousLaunch"],
            if std::env::consts::OS == "ios" {
                "unknown"
            } else {
                "not-applicable"
            }
        );
        assert!(!report.text.contains(secret));
        assert!(!report.text.contains("private note body"));
        assert!(!report.text.contains(dir.path().to_str().unwrap()));
        store.close();
        let reopened = tine_store::Store::open(dir.path(), Default::default())
            .unwrap()
            .0;
        assert_eq!(
            reopened.diagnostics()["storage"]["draftNamespaceAdoptions"]["userRecovery"],
            1
        );
        reopened.close();
    }

    #[test]
    fn the_report_carries_each_graphs_statistics_and_says_so() {
        let graph = json!({ "launch": { "readyMs": 4200 }, "shape": { "pages": 1075 } });
        let report = build_diagnostic_report(
            Some(1),
            vec![graph.clone()],
            String::new(),
            String::new(),
            crate::defender::Realtime::NotApplicable,
        );
        let parsed: Value = serde_json::from_str(&report.text).unwrap();
        assert_eq!(parsed["graphs"], json!([graph]));
        assert_eq!(parsed["privacy"]["containsGraphStatistics"], true);
        // Statistics are not content: the other flags stay false.
        assert_eq!(parsed["privacy"]["containsGraphContent"], false);
        assert_eq!(parsed["privacy"]["containsPageTitles"], false);
        let empty = build_diagnostic_report(
            None,
            Vec::new(),
            String::new(),
            String::new(),
            crate::defender::Realtime::NotApplicable,
        );
        let parsed: Value = serde_json::from_str(&empty.text).unwrap();
        assert_eq!(parsed["graphs"], json!([]));
    }

    #[test]
    fn the_report_names_defender_realtime_protection_as_a_closed_token() {
        use crate::defender::Realtime;
        for (state, token) in [
            (Realtime::On, "on"),
            (Realtime::Off, "off"),
            (Realtime::Unknown, "unknown"),
            (Realtime::NotApplicable, "not-applicable"),
        ] {
            let report =
                build_diagnostic_report(Some(1), Vec::new(), String::new(), String::new(), state);
            let parsed: Value = serde_json::from_str(&report.text).unwrap();
            assert_eq!(parsed["runtime"]["windowsDefenderRealtime"], token);
            assert_eq!(parsed["privacy"]["containsPaths"], false);
        }
    }

    #[test]
    fn unknown_commands_phases_and_self_timings_are_not_recorded() {
        diagnostic_ipc_event("My secret page".into(), "slow".into(), 1);
        diagnostic_ipc_event("page_submit".into(), "a path /tmp/x".into(), 1);
        diagnostic_ipc_event("diagnostic_report".into(), "slow".into(), 1);
        let ring = FLIGHT.lock().unwrap();
        for forbidden in [
            "My secret page",
            "/tmp/x",
            "\"command\":\"diagnostic_report\"",
        ] {
            assert!(
                !ring.lines.iter().any(|line| line.contains(forbidden)),
                "{forbidden}"
            );
        }
    }

    /// Master 271885b20: a report shows how slowly external edits arrived.
    /// The batch event carries timings and counts, never a path or a name.
    #[test]
    fn a_report_carries_watcher_batch_timings_but_no_paths() {
        let timing = WatcherTiming {
            mode: "inotify",
            event_paths: 2,
            full_diff: false,
            event_to_reconcile_ms: Some(731_001),
            reconcile_ms: 17,
            event_to_emit_ms: Some(731_018),
        };
        record_watcher_batch(3, true, Some(&timing));
        let report = build_diagnostic_report(
            Some(1),
            Vec::new(),
            String::new(),
            String::new(),
            crate::defender::Realtime::NotApplicable,
        );
        let report: Value = serde_json::from_str(&report.text).unwrap();
        let batch = report["sessions"]["current"]
            .as_array()
            .unwrap()
            .iter()
            .find(|event| event["event"] == "watcher.batch" && event["eventToEmitMs"] == 731_018)
            .expect("a timed watcher.batch event");
        assert_eq!(batch["mode"], "inotify");
        assert_eq!(batch["eventPaths"], 2);
        assert_eq!(batch["fullDiff"], false);
        assert_eq!(batch["eventToReconcileMs"], 731_001);
        assert_eq!(batch["reconcileMs"], 17);
        assert_eq!(batch["pages"], 3);
        assert_eq!(batch["conflictsChanged"], true);
    }

    fn timing_count(report: &Value, name: &str) -> u64 {
        report["latency"][name]["count"].as_u64().unwrap_or(0)
    }

    fn latency_report() -> Value {
        let report = build_diagnostic_report(
            Some(1),
            Vec::new(),
            String::new(),
            String::new(),
            crate::defender::Realtime::NotApplicable,
        );
        serde_json::from_str(&report.text).unwrap()
    }

    /// GH #623: a page click after a focus return is visible as a number even
    /// when it is far below the 500 ms slow-command threshold.
    #[test]
    fn a_report_carries_a_bounded_latency_histogram_per_registered_timing() {
        let before = timing_count(&latency_report(), "get_page.afterFocus");
        for ms in [3, 40, 3_100] {
            diagnostic_timing_event("get_page.afterFocus".into(), ms);
        }
        for _ in 0..1_000 {
            diagnostic_timing_event("get_page.afterFocus".into(), 1);
        }
        let report = latency_report();
        let hist = &report["latency"]["get_page.afterFocus"];
        assert_eq!(timing_count(&report, "get_page.afterFocus"), before + 1_003);
        assert!(hist["maxMs"].as_f64().unwrap() >= 3_100.0);
        assert!(
            hist["lastMs"].as_array().unwrap().len() <= 8,
            "the recent ring stays fixed-size whatever the traffic"
        );
    }

    #[test]
    fn an_unregistered_timing_name_is_dropped_and_names_no_user_text() {
        diagnostic_timing_event("My secret page".into(), 5);
        diagnostic_timing_event("/home/someone/graph".into(), 5);
        let text = serde_json::to_string(&latency_report()["latency"]).unwrap();
        assert!(!text.contains("secret") && !text.contains("someone"));
        let latency = latency_report();
        for name in latency["latency"].as_object().unwrap().keys() {
            assert!(
                TIMING_NAMES
                    .iter()
                    .any(|names| names.contains(&name.as_str())),
                "{name}"
            );
        }
    }

    #[test]
    fn journal_feed_reasons_are_closed_and_never_record_graph_content() {
        for reason in [
            "template-deferred",
            "template-stale",
            "template-error",
            "template-day-changed",
            "active-edit",
            "owner-retired",
            "window-unbound",
            "read-stale",
            "day-mismatch",
            "generation-changed",
            "admission-stale",
            "admission-refused",
            "feed-error",
            "route-unpublished",
        ] {
            let parsed: JournalFeedReason = serde_json::from_value(json!(reason)).unwrap();
            let fields = journal_feed_event_fields(Some(parsed), None).unwrap();
            assert_eq!(fields.len(), 1);
            assert_eq!(fields["reason"], json!(reason));
        }
        assert!(journal_feed_event_fields(None, None).is_none());
        for refused in [
            "Daily Template",
            "/private/graph",
            "read failed: secret page",
        ] {
            assert!(serde_json::from_value::<JournalFeedReason>(json!(refused)).is_err());
        }
        for cause in ["empty-rejection", "other-rejection"] {
            let parsed: JournalFeedCause = serde_json::from_value(json!(cause)).unwrap();
            let fields =
                journal_feed_event_fields(Some(JournalFeedReason::FeedError), Some(parsed))
                    .unwrap();
            assert_eq!(fields["cause"], json!(cause));
            assert_eq!(fields.len(), 2);
        }
        assert!(serde_json::from_value::<JournalFeedCause>(json!("/private/graph")).is_err());
    }

    #[test]
    fn journal_feed_native_failures_use_typed_io_categories() {
        use std::io::ErrorKind;
        for (kind, reason) in [
            (ErrorKind::PermissionDenied, "permission-denied"),
            (ErrorKind::NotFound, "not-found"),
            (ErrorKind::BrokenPipe, "broken-pipe"),
            (ErrorKind::InvalidData, "invalid-data"),
            (ErrorKind::Interrupted, "interrupted"),
            (ErrorKind::TimedOut, "timed-out"),
            (ErrorKind::Other, "other-io"),
        ] {
            assert_eq!(journal_feed_io_reason(kind), reason);
        }
    }

    /// The recorder accepts exactly the generated window commands and focus phases.
    #[test]
    fn the_timing_names_equal_the_frontend_list() {
        let (_, phases) = include_str!("../../src/focusTiming.ts")
            .split_once("export const FOCUS_PHASES = [")
            .unwrap();
        let (phases, _) = phases.split_once(']').unwrap();
        let mut expected: Vec<_> = phases
            .split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect();
        for &command in crate::TIMED_COMMANDS {
            assert!(
                crate::command_surface::is_known_command(command),
                "{command}"
            );
            expected.extend([command.to_owned(), format!("{command}.afterFocus")]);
        }
        let mut recorded: Vec<_> = TIMING_NAMES
            .iter()
            .copied()
            .flatten()
            .copied()
            .filter(|name| !name.starts_with("rescan."))
            .collect();
        expected.sort_unstable();
        recorded.sort_unstable();
        assert_eq!(recorded, expected);
        for names in TIMING_NAMES {
            assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
        }
    }

    #[test]
    fn a_session_start_names_its_version_and_arch() {
        let fields = runtime_started_fields();
        assert_eq!(
            fields.get("version"),
            Some(&json!(env!("CARGO_PKG_VERSION")))
        );
        assert_eq!(fields.get("arch"), Some(&json!(std::env::consts::ARCH)));
        assert_eq!(fields.len(), 2);
        assert!(production()
            .contains("record_fixed_event(\"runtime.started\", runtime_started_fields())"));
    }

    /// GH #594: the x86 build's manual-update policy is its own event, not an
    /// `updater.failure unsupported_target` on every launch.
    #[test]
    fn a_manual_only_build_is_not_an_updater_failure() {
        let (event, fields) = frontend_event_fields(
            DiagnosticFrontendKind::UpdaterManualOnly,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(event, "updater.manual_only");
        assert_eq!(fields.get("reason"), Some(&json!("x86")));
        assert_eq!(fields.len(), 1);
    }

    /// OG-TOAST: every error toast leaves a fixed-shape trace in the persisted
    /// recorder, with no text field at all.
    #[test]
    fn an_error_toast_is_recorded_without_its_text() {
        let (event, fields) = frontend_event_fields(
            DiagnosticFrontendKind::ErrorToast,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(event, "frontend.error_toast");
        assert!(fields.is_empty());
    }

    #[test]
    fn updater_failures_accept_only_fixed_stage_and_cause_tokens() {
        let (event, fields) = frontend_event_fields(
            DiagnosticFrontendKind::UpdaterFailure,
            None,
            None,
            None,
            Some(UpdaterFailureStage::Download),
            Some(UpdaterFailureCause::Network),
            None,
            None,
        )
        .unwrap();
        assert_eq!(event, "updater.failure");
        assert_eq!(fields.get("stage"), Some(&json!("download")));
        assert!(serde_json::from_value::<UpdaterFailureCause>(json!(
            "GET https://example.test/x failed"
        ))
        .is_err());
        assert!(serde_json::from_value::<UpdaterFailureStage>(json!("C:\\Users\\me")).is_err());
        assert!(frontend_event_fields(
            DiagnosticFrontendKind::UpdaterFailure,
            None,
            None,
            None,
            None,
            Some(UpdaterFailureCause::Network),
            None,
            None,
        )
        .is_none());
    }

    /// GH #540: a close that discarded drafts records only a fixed reason and a
    /// page count, never page titles.
    #[test]
    fn a_close_that_discards_drafts_records_only_a_fixed_reason_and_a_count() {
        let (event, fields) = frontend_event_fields(
            DiagnosticFrontendKind::CloseDiscardedUnsaved,
            None,
            None,
            None,
            None,
            None,
            Some(DiscardReason::Failed),
            Some(3),
        )
        .unwrap();
        assert_eq!(event, "runtime.close_discarded_unsaved");
        assert_eq!(fields.get("reason"), Some(&json!("failed")));
        assert_eq!(fields.get("pages"), Some(&json!(3)));
        assert_eq!(fields.len(), 2);
        assert!(frontend_event_fields(
            DiagnosticFrontendKind::CloseDiscardedUnsaved,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(1),
        )
        .is_none());
        for refused in ["", "My secret page", "/home/someone/graph"] {
            assert!(serde_json::from_value::<DiscardReason>(json!(refused)).is_err());
        }
        assert!(serde_json::from_value::<DiagnosticFrontendKind>(json!("free text kind")).is_err());
    }

    #[test]
    fn build_metadata_rejects_strings_that_could_smuggle_report_content() {
        assert_eq!(
            safe_build_commit("abcdef1".into()).as_deref(),
            Some("abcdef1")
        );
        assert_eq!(safe_build_commit("page title".into()), None);
        assert_eq!(
            safe_build_time("2026-08-25T10:00:00.000Z".into()).as_deref(),
            Some("2026-08-25T10:00:00.000Z")
        );
        assert_eq!(safe_build_time("/home/person/graph".into()), None);
    }

    /// I-5: no event helper takes a free-form message, path or detail field,
    /// and the recorder never writes a file (retention is in memory).
    #[test]
    fn fixed_event_shape_contains_no_free_form_message_fields() {
        let production = production();
        for forbidden in [
            "fields.insert(\"message\"",
            "fields.insert(\"path\"",
            "fields.insert(\"detail\"",
            "fields.insert(\"name\"",
            "std::fs::",
            "File::",
        ] {
            assert!(!production.contains(forbidden), "{forbidden}");
        }
        assert!(production.contains("\"verboseDebugLogIncluded\": false"));
    }

    #[test]
    fn a_panic_is_recorded_as_location_thread_and_kind_without_its_payload() {
        // The hook only TRIES the recorder lock (a panic under the lock must
        // not deadlock), so a concurrent test holding it can drop one probe;
        // repeat until one lands.
        let recorded = || {
            FLIGHT
                .lock()
                .unwrap()
                .lines
                .iter()
                .find(|line| line.contains("flight-panic-probe"))
                .cloned()
        };
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(|info| record_panic(info)));
        for _ in 0..200 {
            let caught = std::thread::Builder::new()
                .name("flight-panic-probe".into())
                .spawn(|| {
                    std::panic::catch_unwind(|| {
                        std::panic::panic_any(String::from("PRIVATE_PAYLOAD_42"))
                    })
                })
                .unwrap()
                .join()
                .unwrap();
            assert!(caught.is_err());
            if recorded().is_some() {
                break;
            }
        }
        std::panic::set_hook(previous);
        let line = recorded().expect("panic event");
        let ring = FLIGHT.lock().unwrap();
        assert!(line.contains("\"messageKind\":\"string\""), "{line}");
        assert!(line.contains("flight.rs:"), "{line}");
        assert!(!ring
            .lines
            .iter()
            .any(|line| line.contains("PRIVATE_PAYLOAD_42")));
    }

    /// One launch of the persisted recorder, run as a child process so each
    /// launch gets fresh process globals. Inert unless a probe parent sets
    /// `TINE_FLIGHT_PROBE_DIR`.
    #[test]
    fn persisted_run_child_probe() {
        let Some(dir) = std::env::var_os("TINE_FLIGHT_PROBE_DIR") else {
            return;
        };
        flight_init();
        record_watcher_batch(3, false, None); // recorded before the store exists
        persist_init(PathBuf::from(dir));
        match std::env::var("TINE_FLIGHT_PROBE_MODE").unwrap().as_str() {
            "report" => {
                let report = build_diagnostic_report(
                    None,
                    Vec::new(),
                    String::new(),
                    String::new(),
                    crate::defender::Realtime::NotApplicable,
                );
                let compact: Value = serde_json::from_str(&report.text).unwrap();
                println!("PROBE-REPORT {compact}");
                mark_clean_shutdown();
            }
            "killed" => std::process::abort(),
            "clean" => {
                println!("PROBE-DIRTY {}", DIRTY.load(Ordering::Acquire));
                mark_clean_shutdown();
            }
            "panic" => {
                crate::debug::install_panic_logger();
                std::panic::panic_any(String::from("PRIVATE_PROBE_PAYLOAD"));
            }
            "contained-panic" => {
                crate::debug::install_panic_logger();
                let contained = tine_base::diag_line::ContainedPanics::enter();
                let caught = std::panic::catch_unwind(|| {
                    std::panic::panic_any(String::from("PRIVATE_PROBE_PAYLOAD"))
                });
                drop(contained);
                let ring = (FLIGHT.lock().unwrap().lines.iter())
                    .any(|line| line.contains("runtime.panic"));
                let dirty = DIRTY.load(Ordering::Acquire);
                println!(
                    "PROBE-CONTAINED caught={} ring={ring} dirty={dirty}",
                    caught.is_err()
                );
                std::process::abort();
            }
            "flood" => {
                for pages in 0..40_000 {
                    record_watcher_batch(pages, pages % 2 == 0, None);
                }
                flush_now();
                std::process::abort();
            }
            other => panic!("unknown probe mode {other}"),
        }
    }

    fn launch(dir: &std::path::Path, mode: &str) -> Option<Value> {
        launch_output(dir, mode)
            .lines()
            .find_map(|line| line.split_once("PROBE-REPORT ").map(|(_, json)| json))
            .map(|json| serde_json::from_str(json).unwrap())
    }

    fn launch_output(dir: &std::path::Path, mode: &str) -> String {
        let output = std::process::Command::new(tine_store::test_binary::own_test_binary())
            .args([
                "--exact",
                "flight::tests::persisted_run_child_probe",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("TINE_FLIGHT_PROBE_DIR", dir)
            .env("TINE_FLIGHT_PROBE_MODE", mode)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// I-25 unit cost: an edit writes nothing to diagnostics. The edit path
    /// (`page_commands.rs`, the page host's commands) never reaches the
    /// recorder, so typing never dirties it and the flusher never rewrites
    /// the history because of it; a clean launch leaves only its two files.
    #[test]
    fn ordinary_edits_cost_no_diagnostic_bytes() {
        let edits = include_str!("page_commands.rs");
        for recorder in ["flight::", "record_fixed_event"] {
            assert!(
                !edits.contains(recorder),
                "I-25: an edit records no diagnostic event; page_commands.rs names {recorder}"
            );
        }
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("diagnostics");
        let output = launch_output(&dir, "clean");
        assert!(output.contains("PROBE-DIRTY false"), "{output}");
        let history = std::fs::read_to_string(dir.join(crate::flight_store::HISTORY_FILE)).unwrap();
        let files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        let mut files = files;
        files.sort();
        // A clean exit leaves the lock and the history; no temp, no marker.
        assert_eq!(files, ["history.jsonl", "process.lock"]);
        println!(
            "UNIT-COST history after one clean launch: {} bytes",
            history.len()
        );
    }

    fn events<'a>(report: &'a Value, session: &str) -> Vec<&'a str> {
        report["sessions"][session]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| event["event"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn an_unclean_exit_is_reported_on_the_next_launch_and_a_clean_one_is_not() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("diagnostics");
        let first = launch(&dir, "report").expect("first launch report");
        assert_eq!(first["runtime"]["previousExitUnclean"], false);
        assert_eq!(first["runtime"]["retainedAcrossRuns"], true);

        launch(&dir, "killed");
        let after_kill = launch(&dir, "report").expect("report after a kill");
        assert_eq!(after_kill["runtime"]["previousExitUnclean"], true);
        assert_eq!(
            events(&after_kill, "previous"),
            ["runtime.started", "watcher.batch"]
        );
        assert!(events(&after_kill, "current").contains(&"runtime.previous_exit_unclean"));

        // That launch ended through mark_clean_shutdown, the RunEvent::Exit path.
        let after_clean = launch(&dir, "report").expect("report after a clean exit");
        assert_eq!(after_clean["runtime"]["previousExitUnclean"], false);
        assert_eq!(
            events(&after_clean, "previous").last(),
            Some(&"runtime.clean_shutdown")
        );
    }

    #[test]
    fn a_panic_reaches_the_next_launch_without_its_payload() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("diagnostics");
        launch(&dir, "panic");
        let report = launch(&dir, "report").expect("report after a panic");
        assert_eq!(report["runtime"]["previousExitUnclean"], true);
        assert!(events(&report, "previous").contains(&"runtime.panic"));
        let history = std::fs::read_to_string(dir.join(crate::flight_store::HISTORY_FILE));
        assert!(!report.to_string().contains("PRIVATE_PROBE_PAYLOAD"));
        assert!(!history.unwrap().contains("PRIVATE_PROBE_PAYLOAD"));
    }

    /// An index probe provokes and catches one panic
    /// per probe build, and each rewrote and synced the history under the
    /// graph's writer. A contained panic waits in the ring for the flusher.
    #[test]
    fn a_contained_panic_waits_for_the_flusher_instead_of_syncing() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("diagnostics");
        let output = launch_output(&dir, "contained-panic");
        let report = launch(&dir, "report").expect("report after the run");
        assert!(
            !events(&report, "previous").contains(&"runtime.panic"),
            "the contained panic was synced at once"
        );
        assert!(
            output.contains("PROBE-CONTAINED caught=true ring=true dirty=true"),
            "kept for the flusher: {output}"
        );
    }

    #[test]
    fn the_persisted_history_stays_within_its_bound() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("diagnostics");
        launch(&dir, "flood");
        let history = dir.join(crate::flight_store::HISTORY_FILE);
        let size = std::fs::metadata(&history).unwrap().len();
        assert!(size <= FLIGHT_MAX_BYTES as u64, "{size}");
        assert!(
            size > FLIGHT_MAX_BYTES as u64 - 200,
            "the flood fills it: {size}"
        );
        let report = launch(&dir, "report").expect("report after a flood");
        let previous = events(&report, "previous");
        assert!(previous.len() > 10_000 && !previous.contains(&"runtime.started"));
    }

    #[test]
    fn a_truncated_history_is_discarded_and_rebuilt_at_launch() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("diagnostics");
        std::fs::create_dir_all(&dir).unwrap();
        let history = dir.join(crate::flight_store::HISTORY_FILE);
        std::fs::write(&history, "{\"schemaVersion\":1,\"elapsedMs\":0,\"ev").unwrap();
        let report = launch(&dir, "report").expect("launch over a torn history");
        assert!(events(&report, "previous").is_empty());
        let rebuilt = std::fs::read_to_string(&history).unwrap();
        assert!(rebuilt.ends_with('\n') && !rebuilt.contains("\"ev\n"));
        for line in rebuilt.lines() {
            let event: Value = serde_json::from_str(line).unwrap();
            assert!(event["event"].is_string());
        }
    }

    /// og ADR 0058 states the persisted bounds; the code must agree.
    #[test]
    fn the_adr_states_the_persisted_bounds_the_code_enforces() {
        let adr = include_str!("../../docs/adr/0058-privacy-safe-diagnostic-flight-recorder.md");
        assert_eq!(FLIGHT_MAX_BYTES, 1024 * 1024);
        assert_eq!(
            crate::flight_store::HISTORY_READ_CAP,
            FLIGHT_MAX_BYTES as u64
        );
        for fact in [
            "at most 1 MiB (1,048,576 bytes)".to_owned(),
            format!("every {} s", FLUSH_INTERVAL.as_secs()),
            format!("`{}`", crate::flight_store::HISTORY_FILE),
            format!("`{}`", crate::flight_store::MARKER_FILE),
            format!("`{}`", crate::flight_store::LOCK_FILE),
            "`<app data>/diagnostics/`".to_owned(),
        ] {
            assert!(adr.contains(&fact), "og ADR 0058 must state {fact}");
        }
    }
}

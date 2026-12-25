use crate::backup::backup_async;
use crate::settings::{
    approved_external_assets, remember_external_assets_approval, remember_graph,
};
use crate::state::{
    canonical_graph_root, graph_meta, slot_for_window, AppState, GraphSlot, PageHostSlot,
};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{Emitter, Manager, State};
use tine_index::model::GraphMeta;
use tine_store::{GraphRev, OpenError, OpenOptions, Store};

pub(crate) fn open_error_text(error: OpenError, layout_prefix: bool) -> String {
    let text = error.to_string();
    if layout_prefix {
        format!("unsafe graph layout: {text}")
    } else {
        text
    }
}

/// Reset the warm flag for a new graph load and return the new warm generation
/// (passed to `warm_cache_async`, which only reports done if still current).
pub(crate) fn begin_warm_cache(slot: &GraphSlot) -> u64 {
    slot.begin_startup_warm()
}

/// Resolve the graph root: explicit path, else env var, else the graph named by
/// the launch command line (`cli::launch_request`; desktop only).
pub(crate) fn resolve_root(path: &str) -> Option<String> {
    if !path.is_empty() {
        return Some(path.to_string());
    }
    for var in ["TINE_GRAPH"] {
        if let Ok(p) = std::env::var(var) {
            if !p.is_empty() {
                return Some(p);
            }
        }
    }
    #[cfg(desktop)]
    if let crate::cli::LaunchRequest::Open(path) = crate::cli::launch_request_env() {
        return Some(path.display().to_string());
    }
    None
}

/// A remembered path is optional startup state: a moved or deleted graph
/// sends the app to the picker instead of aborting Tauri setup.
pub(crate) fn usable_last_graph_path(path: Option<String>) -> Option<String> {
    path.filter(|root| Store::canonical_root(Path::new(root)).is_ok())
}

#[tine_interface::command]
pub(crate) fn startup_graph_path(app: tauri::AppHandle) -> Option<String> {
    resolve_root("").or_else(|| usable_last_graph_path(crate::settings::last_graph_path(&app)))
}

#[tine_interface::command]
pub(crate) fn capture_target(state: State<'_, AppState>) -> Result<String, String> {
    capture_target_for_state(&state)
}

fn capture_target_for_state(state: &AppState) -> Result<String, String> {
    let preferred = state.last_focused.lock().unwrap().clone();
    // One registry read answers both questions (R2: no re-read under a guard).
    let registry = state.graphs.read().unwrap();
    if let Some(label) = preferred.filter(|label| registry.slot(label).is_some()) {
        return Ok(label);
    }
    registry
        .entries()
        .into_iter()
        .next()
        .map(|entry| entry.0)
        .ok_or_else(|| "no graph window is open".to_string())
}

#[derive(serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct CaptureGraphBindingResult {
    pub(crate) binding_generation: u64,
    pub(crate) meta: GraphMeta,
}

/// Complete this native show's read lease. A newer show returns None and
/// retains its own selection; an unbound cold launch errors and stays pending.
/// Cost O(open windows); the frontend reads the frozen lease, never reselects.
pub(crate) fn refresh_capture_graph_binding(
    state: &AppState,
    show_generation: u64,
) -> Result<Option<u64>, String> {
    let target = capture_target_for_state(state)?;
    let slot = slot_for_window(state, &target)?;
    let binding_generation = slot.binding_generation;
    Ok(state
        .complete_capture_show(show_generation, target, binding_generation)
        .then_some(binding_generation))
}

/// Return the binding selected by the native capture-show path. This is
/// intentionally separate from `GraphRegistry::bind`: the capture surface must
/// never become a second owner/writer for the graph root. Do not choose again
/// here: the frontend must receive the exact target/generation selected for
/// this show, so an old asynchronous activation cannot retarget itself.
#[tine_interface::command]
pub(crate) fn capture_graph_binding(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<CaptureGraphBindingResult, String> {
    if window.label() != "capture" {
        return Err("capture graph binding is only available to quick capture".into());
    }
    capture_graph_config(&state)
}

fn capture_graph_config(state: &AppState) -> Result<CaptureGraphBindingResult, String> {
    let binding = state
        .capture_graph_binding()
        .ok_or("no graph bound for quick capture")?;
    let slot = slot_for_window(state, &binding.target)?;
    if slot.binding_generation != binding.binding_generation {
        return Err("quick capture graph binding is stale".into());
    }
    Ok(CaptureGraphBindingResult {
        binding_generation: binding.binding_generation,
        meta: graph_meta(&slot),
    })
}

struct LoadedGraph {
    store: Store,
    meta: GraphMeta,
}

/// One launch-owned result, consumed under `graph_load` before binding a slot.
/// Failed opens remain command errors, never setup errors. Dropping an unused
/// result drops its Store and cancels its worker; no thread can bind a window.
#[derive(Default)]
pub(crate) struct StartupGraph(
    std::sync::Mutex<
        Option<(
            std::path::PathBuf,
            std::thread::JoinHandle<Result<LoadedGraph, String>>,
        )>,
    >,
);

impl StartupGraph {
    fn begin(
        &self,
        root: std::path::PathBuf,
        approved: Option<std::path::PathBuf>,
        watch: tine_store::WatchMode,
        app_data: Option<std::path::PathBuf>,
    ) {
        let requested = root.clone();
        let worker = std::thread::Builder::new()
            .name("tine-startup-open".into())
            .spawn(move || {
                open_graph_for_load(
                    &requested.display().to_string(),
                    approved.as_deref(),
                    watch,
                    app_data.as_deref(),
                )
            });
        match worker {
            Ok(worker) => *self.0.lock().unwrap() = Some((root, worker)),
            Err(_) => crate::debug::diag("startup-open worker unavailable; load command will open"),
        }
    }

    fn take(&self, root: &Path) -> Option<Result<LoadedGraph, String>> {
        let (requested, worker) = self.0.lock().unwrap().take()?;
        if requested != root {
            return None;
        }
        Some(
            worker
                .join()
                .unwrap_or_else(|_| Err("startup graph open panicked".into())),
        )
    }
}

/// Start read-only Store opening/warming while JS boots; the webview still owns
/// activation and error presentation through its ordinary load command (I-22).
pub(crate) fn prepare_startup_graph(app: &tauri::AppHandle) {
    let Some(root) = startup_graph_path(app.clone()) else {
        return;
    };
    let Ok(root) = canonical_graph_root(&root) else {
        return;
    };
    app.state::<StartupGraph>().begin(
        root.clone(),
        approved_external_assets(app, &root),
        crate::watcher::watch_mode(app),
        checkpoint_app_data(app),
    );
}

/// Open a graph without writing to it. Title-named journal files are proposed
/// for renaming in Settings, never renamed here (master e6f9b6e1ceae): a
/// rename at open lands as an unrequested change in a synced or git-kept graph.
fn open_graph_for_load(
    root: &str,
    approved_assets: Option<&Path>,
    watch: tine_store::WatchMode,
    app_data: Option<&Path>,
) -> Result<LoadedGraph, String> {
    let (store, mut meta, _) = Store::open(
        Path::new(root),
        OpenOptions {
            approved_external_assets: approved_assets.map(Path::to_path_buf),
            watch,
            launch_checkpoint: app_data.map(|dir| launch_checkpoint_path(dir, Path::new(root))),
        },
    )
    .map_err(|error| open_error_text(error, true))?;
    meta.session_id = tine_owner::session_id(Path::new(&meta.root));
    Ok(LoadedGraph { store, meta })
}

/// The app-data directory launch checkpoints live under (ADR 0070): Tauri's
/// `app_data_dir`, as `concord_ledger::attach` uses, on all five shipped
/// targets (Linux, Windows, macOS, iOS, Android) with no platform branch.
/// The `dirs` crate it replaces has no Android arm (it falls to `$HOME`) and
/// is not the app sandbox on mobile. Unit tests keep no checkpoint, so they
/// never touch the developer's app data.
pub(crate) fn checkpoint_app_data(
    app: &tauri::AppHandle<impl tauri::Runtime>,
) -> Option<std::path::PathBuf> {
    if cfg!(test) {
        return None;
    }
    app.path().app_data_dir().ok()
}

/// The graph's launch checkpoint (ADR 0070): one file under `app_data`, never
/// under the graph root, keyed like the session and drafts files.
pub(crate) fn launch_checkpoint_path(app_data: &Path, root: &Path) -> std::path::PathBuf {
    let stem = crate::settings::host_graph_id(root);
    app_data
        .join("launch-checkpoints")
        .join(format!("{stem}.bin"))
}

/// Removing a graph from Tine deletes its launch checkpoint (ADR 0070).
/// Best-effort: the checkpoint is a disposable cache, so a failure (already
/// gone, a disk error) is ignored and never fails the removal; nothing in the
/// graph is touched.
pub(crate) fn forget_launch_checkpoint(app_data: Option<&Path>, root: &str) {
    if let Some(app_data) = app_data {
        let _ = std::fs::remove_file(launch_checkpoint_path(app_data, Path::new(root)));
    }
}

#[derive(serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct GraphAccessInspection {
    graph_root: String,
    display_graph_root: String,
    wsl_rootfs: bool,
    external_assets_path: Option<String>,
    display_external_assets_path: Option<String>,
    approved: bool,
    /// `previous` names this same graph: the root both spellings resolve to.
    same_graph: bool,
}

/// Inspect graph access before binding it to a window. This is intentionally a
/// separate, read-only command so the frontend can show the resolved external
/// target and obtain informed consent before any graph/asset operation begins.
/// `previous` is the graph the window had (bound or remembered): whether the
/// open is a switch is whether its root differs.
#[tine_interface::command]
pub(crate) fn inspect_graph_access(
    path: String,
    previous: Option<String>,
    app: tauri::AppHandle,
) -> Result<GraphAccessInspection, String> {
    let root = resolve_root(&path)
        .ok_or_else(|| "no graph path provided (set TINE_GRAPH or pass a path)".to_string())?;
    let root = canonical_graph_root(&root)?;
    let inspection = Store::inspect(&root).map_err(|error| open_error_text(error, false))?;
    let approved = inspection.external_assets.is_none()
        || approved_external_assets(&app, &root)
            .is_some_and(|path| inspection.approves_external_assets(&path).unwrap_or(false));
    Ok(GraphAccessInspection {
        wsl_rootfs: cfg!(target_os = "windows")
            && tine_base::graph_paths::is_windows_wsl_rootfs(&root.to_string_lossy()),
        graph_root: root.display().to_string(),
        display_graph_root: tine_base::graph_paths::display_graph_path(&root.display().to_string()),
        display_external_assets_path: inspection
            .external_assets
            .as_ref()
            .map(|path| tine_base::graph_paths::normalize_graph_path(&path.display().to_string())),
        external_assets_path: inspection
            .external_assets
            .map(|path| path.display().to_string()),
        approved,
        same_graph: previous.is_some_and(|p| canonical_graph_root(&p).is_ok_and(|p| p == root)),
    })
}

/// Persist consent only if the submitted target still exactly matches the
/// graph's live canonical assets target (TOCTOU/retarget guard).
#[tine_interface::command]
pub(crate) async fn approve_external_assets(
    graph_root: String,
    assets_path: String,
    app: tauri::AppHandle,
) -> Result<(), String> {
    // Inspects the graph and fsyncs the settings file (R3): off the main thread.
    crate::state::off_ui(move || approve_external_assets_blocking(graph_root, assets_path, app))
        .await
}

fn approve_external_assets_blocking(
    graph_root: String,
    assets_path: String,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let root = canonical_graph_root(&graph_root)?;
    let inspection = Store::inspect(&root).map_err(|error| open_error_text(error, false))?;
    let live = inspection
        .external_assets
        .clone()
        .ok_or_else(|| "graph no longer uses an external assets directory".to_string())?;
    let matches = inspection
        .approves_external_assets(Path::new(&assets_path))
        .map_err(|error| format!("couldn't resolve external assets path: {error}"))?;
    if !matches {
        return Err(format!(
            "external assets directory changed before approval (now {})",
            live.display()
        ));
    }
    remember_external_assets_approval(&app, &root, &live)
}

/// Open (or focus) the graph at `path` for the calling window. Runs on the
/// blocking pool (I-13, master abf7af831884): a synchronous command runs on
/// the UI thread, and an in-place switch tears the displaced graph's Store
/// down (~200 ms for a Ready graph on a copy of the anonymized graph) besides
/// opening the new one. If the window closed while the open ran, the binding
/// this open created is released again and the open reports an error.
#[tine_interface::command]
pub(crate) async fn load_graph(
    path: String,
    relocated_from: Option<String>,
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<LoadGraphResult, String> {
    let label = window.label().to_string();
    drop(window);
    let worker_app = app.clone();
    let worker_label = label.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = worker_app.state::<AppState>();
        load_graph_with_relocation(path, relocated_from, &worker_app, &worker_label, &state)
    })
    .await
    .map_err(|error| format!("graph-open worker failed: {error}"))??;
    if app.get_webview_window(&label).is_none() {
        if let Some(binding_generation) = result.binding_generation() {
            let state = app.state::<AppState>();
            let released = state
                .graphs
                .write()
                .unwrap()
                .release_binding(&label, binding_generation);
            if released.is_some() {
                crate::spotlight::released(&app, &label, Some(binding_generation));
            }
            // Closed (and its ~200 ms Store teardown) outside the lock.
            drop(released);
        }
        return Err("graph window closed while the graph was opening".into());
    }
    #[cfg(desktop)]
    if let LoadGraphResult::Loaded {
        binding_generation, ..
    }
    | LoadGraphResult::AlreadyCurrent {
        binding_generation, ..
    } = &result
    {
        crate::complete_pending_capture_show(&app, label.clone(), *binding_generation);
    }
    // The iOS Simulator probe (.github/workflows/ios-probe.yml) copies the Guide
    // into the graph it just opened, through the same bound-slot writer as the
    // Guide button (master 3fa9d51d7). Simulator-only, so a hidden launch
    // argument never becomes product behaviour on physical devices.
    #[cfg(all(target_os = "ios", target_abi = "sim"))]
    if std::env::args().any(|argument| argument == "--tine-ci-copy-guide") {
        let binding_generation = result
            .binding_generation()
            .ok_or_else(|| "iOS Guide-copy probe did not retain the requested graph".to_string())?;
        let worker_app = app.clone();
        let worker_label = label.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let state = worker_app.state::<AppState>();
            let slot = crate::state::slot_for_bound_window(
                &state,
                &worker_label,
                Some(binding_generation),
            )?;
            // A local, so the host guard drops before `slot` (E0597).
            let copied = tine_ops::guide::copy_guide_into_graph(
                &slot.store,
                slot.host_slot()?.running()?,
                "Tine Guide",
            )
            .map_err(|error| error.to_string());
            copied
        })
        .await
        .map_err(|error| format!("iOS Guide-copy probe worker failed: {error}"))?
        .map_err(|error| format!("iOS Guide-copy probe failed: {error}"))?;
        crate::debug::diag("ios-guide-copy-probe-completed");
    }
    Ok(result)
}

/// The "root is already bound" branch of `load_graph_for_label`: the calling
/// window's own graph answers `AlreadyCurrent`; a graph bound in another window
/// is activated there (`activate` returns whether that window exists) and,
/// when that moves capture routing, remembered as the last graph (`remember`
/// fsyncs the settings file). `None` means no window owns `root_key`.
fn route_bound_root(
    state: &AppState,
    root_key: &Path,
    window_label: &str,
    activate: impl FnOnce(&str) -> bool,
    remember: impl FnOnce(&GraphSlot),
) -> Result<Option<LoadGraphResult>, String> {
    // R2: snapshot under one read guard and release it before acting. A
    // guard kept alive by an `if let` head (edition 2021) would stay held
    // while this thread re-reads the registry; std's RwLock queues that read
    // behind a waiting writer (`bind`, the `Destroyed` handler), which waits
    // on our guard: both threads and the UI freeze.
    let (owner, own_slot) = {
        let registry = state.graphs.read().unwrap();
        let Some(owner) = registry.owner(root_key) else {
            return Ok(None);
        };
        let own_slot = (owner == window_label).then(|| registry.slot(&owner));
        (owner, own_slot)
    };
    if let Some(slot) = own_slot {
        let slot = slot.ok_or_else(|| format!("no graph loaded for window {owner}"))?;
        return Ok(Some(LoadGraphResult::AlreadyCurrent {
            meta: graph_meta(&slot),
            binding_generation: slot.binding_generation,
            config_problem: config_problem(&slot.store),
            draft_status: crate::page_commands::draft_status(&slot),
            published_rev: slot.rescan.emitted(),
        }));
    }
    // `FocusedExisting` is an explicit activation request. Update capture
    // routing now instead of depending solely on a subsequent OS focus event,
    // which is not guaranteed on every WM/headless environment.
    if activate(&owner) && state.note_focused(&owner) {
        if let Ok(slot) = slot_for_window(state, &owner) {
            remember(&slot);
        }
    }
    Ok(Some(LoadGraphResult::FocusedExisting {
        window_label: owner,
    }))
}

/// The page host for a new graph-window binding (STEP3 §3, step 3b P2b): the
/// only writer of the window's page edits, its crash drafts under
/// `<app data>/drafts-v2/<graph id>`, keyed like the session file. It fails
/// when the platform names no app data directory, so no crash draft could be
/// written; the open then fails and the Store closes with the dropped slot.
/// Draft I/O failures do not fail it (`PageHost::start`).
fn start_host(
    app: &tauri::AppHandle,
    window_label: &str,
    store: &Arc<Store>,
    root_key: &Path,
    drafts: tine_pagehost::DraftOwnership,
) -> Result<tine_pagehost::PageHost, String> {
    // Settings and the launch checkpoint already live under app data; with
    // none there is no place for crash drafts (E-P2b-1).
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("no app data directory for crash drafts: {error}"))?;
    launch_host(
        store,
        &app_data,
        root_key,
        drafts,
        crate::page_commands::page_mail_sink(app.clone(), window_label.to_string()),
    )
}

/// Start a graph's page host, the only writer of its page edits: crash drafts
/// under `<app data>/drafts-v2/<graph id>`, the app's edit-kinds log as its
/// kinds sink (OG-RULES Rule 8). Every production host starts here: the
/// graph-window binding (`start_host`) and the command-line owner
/// (`owner::serve`). The owner lock (CLI PROTOCOL §3) admits one of them per
/// graph across processes, so a graph's drafts have one driver; a host
/// whose claim holds no lock starts with drafts unowned
/// (`owner::lease::draft_ownership`).
pub(crate) fn launch_host(
    store: &Arc<Store>,
    app_data: &Path,
    root_key: &Path,
    drafts: tine_pagehost::DraftOwnership,
    mail: impl FnMut(tine_pagehost::PageMail) + Send + 'static,
) -> Result<tine_pagehost::PageHost, String> {
    let graph_id = crate::settings::host_graph_id(root_key);
    tine_pagehost::PageHost::start(
        store,
        app_data,
        &graph_id,
        drafts,
        crate::page_commands::log_edit_kinds,
        mail,
    )
}

/// How the binding came by its owner lease.
enum Owner {
    Adopted(tine_owner::lease::Lease),
    Claimed(tine_owner::lease::Claimed),
}

/// How long an open waits for `tine serve` to hand the graph over.
const OWNER_HANDOVER_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// The owner lock for a fresh host (CLI PROTOCOL §3.5, §4): taken, or
/// handed over by a `tine serve` that owns the graph. `None` opens the
/// graph without a command endpoint (no arbitration on this platform or
/// filesystem); an open never refuses over the lock, it only waits for a
/// handover, and fails when that does not finish in time.
fn claim_owner(
    app: &tauri::AppHandle,
    window_label: &str,
    root_key: &Path,
    failure: &mut Option<tine_owner::OwnerError>,
) -> Result<Option<tine_owner::lease::Claimed>, String> {
    let Ok(app_data) = app.path().app_data_dir() else {
        // `start_host` refuses this open with the reason.
        return Ok(None);
    };
    let drafts = tine_owner::wire::Drafts {
        app_data: app_data.display().to_string(),
        graph_id: crate::settings::host_graph_id(root_key),
    };
    // The window hears each change of serve's progress (§4.5), not only the start.
    let mut told: Option<String> = None;
    crate::owner::claim_for_app(
        root_key,
        drafts,
        OWNER_HANDOVER_WAIT,
        |progress| {
            if told.as_deref() == Some(progress) {
                return;
            }
            if told.is_none() {
                crate::debug::diag("graph-open-waits-for-the-command-line-owner");
            }
            told = Some(progress.to_string());
            let _ = app.emit_to(
                window_label,
                crate::event_surface::GRAPH_OPEN_OWNER_WAITING,
                progress.to_string(),
            );
        },
        |error| *failure = Some(error.clone()),
    )
}

/// How long an open waits for an overlapping graph that is still saving.
const RETIRING_OVERLAP_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

pub(crate) fn load_graph_for_label(
    path: String,
    app: &tauri::AppHandle,
    window_label: &str,
    state: &State<'_, AppState>,
) -> Result<LoadGraphResult, String> {
    load_graph_with_relocation(path, None, app, window_label, state)
}

fn load_graph_with_relocation(
    path: String,
    relocated_from: Option<String>,
    app: &tauri::AppHandle,
    window_label: &str,
    state: &State<'_, AppState>,
) -> Result<LoadGraphResult, String> {
    let _load = state.graph_load.lock().unwrap();
    load_graph_locked(path, relocated_from, app, window_label, state)
}

/// [`load_graph_for_label`] for a caller that holds `graph_load`.
pub(crate) fn load_graph_locked(
    path: String,
    relocated_from: Option<String>,
    app: &tauri::AppHandle,
    window_label: &str,
    state: &State<'_, AppState>,
) -> Result<LoadGraphResult, String> {
    let root = resolve_root(&path)
        .ok_or_else(|| "no graph path provided (set TINE_GRAPH or pass a path)".to_string())?;
    let root_key = canonical_graph_root(&root)?;
    let routed = route_bound_root(
        state,
        &root_key,
        window_label,
        |owner| {
            let Some(existing) = app.get_webview_window(owner) else {
                return false;
            };
            let _ = existing.show();
            #[cfg(desktop)]
            let _ = existing.unminimize();
            let _ = existing.set_focus();
            true
        },
        |slot| {
            let _ = remember_graph(app, &slot.root_key.display().to_string());
        },
    )?;
    if let Some(result) = routed {
        return Ok(result);
    }
    // This window's own graph, when it overlaps the new root, retires first
    // (F6). A graph that overlaps this root and is still saving its pages
    // closes first; the window hears that it waits (`graph-open-waiting`).
    crate::state::release_own_overlap(&state.graphs, window_label, &root_key);
    crate::state::wait_for_retiring_overlaps(
        &state.graphs,
        &root_key,
        RETIRING_OVERLAP_WAIT,
        |saving| {
            crate::debug::diag("graph-open-waits-for-a-retiring-graph");
            let _ = app.emit_to(
                window_label,
                crate::event_surface::GRAPH_OPEN_WAITING,
                saving.display().to_string(),
            );
        },
    )?;
    // A root whose page host is still retiring comes back with its Store
    // and host (plan v3 §3, S2): a fresh binding (lease, background work,
    // session on `page_window_reloaded`) and page mail to this window.
    let retirement = state.graphs.read().unwrap().retirement.clone();
    let (slot, meta, lease) = match retirement.adopt(&root_key) {
        Some((store, host, lease)) => {
            let mut slot = GraphSlot::new(store, root_key);
            if let PageHostSlot::Running(host) = &host {
                host.retarget(crate::page_commands::page_mail_sink(
                    app.clone(),
                    window_label.to_string(),
                ));
            }
            *slot.host.get_mut().unwrap() = host;
            let meta = graph_meta(&slot);
            (slot, meta, lease.map(Owner::Adopted))
        }
        None => {
            #[cfg(target_os = "android")]
            if let Ok(data) = app.path().app_data_dir() {
                crate::graph_move::resume(&data, &root_key)?;
            }
            #[cfg(target_os = "ios")]
            let mut draft_namespace_adopted = false;
            // Only a fresh open may move namespaces, after the retirement
            // wait and before owner claim/host attachment. A live local host
            // of either namespace makes relocation skip without blocking open.
            if let Some(old) = relocated_from {
                #[cfg(target_os = "ios")]
                if crate::root_identity::is_container_rebase(Path::new(&old), &root_key) {
                    if let Ok(data) = app.path().app_data_dir() {
                        let relocation = crate::root_identity::relocate_if_idle(
                            &data,
                            Path::new(&old),
                            &root_key,
                            &state.graphs.read().unwrap(),
                        );
                        match relocation {
                            Ok(adopted) => draft_namespace_adopted = adopted,
                            Err(error) => {
                                crate::debug::diag_private("graph-relocation-owner-held", error)
                            }
                        }
                    }
                } else {
                    crate::debug::diag("graph-relocation-invalid-container-rebase");
                }
                #[cfg(any(
                    target_os = "linux",
                    target_os = "macos",
                    target_os = "windows",
                    target_os = "android"
                ))]
                {
                    let _ = old;
                    crate::debug::diag("graph-relocation-ignored-on-this-platform");
                }
            }
            let root = root_key.display().to_string();
            let approved_assets = approved_external_assets(app, &root_key);
            let LoadedGraph { store, meta } = match app.state::<StartupGraph>().take(&root_key) {
                Some(result) => result,
                None => open_graph_for_load(
                    &root,
                    approved_assets.as_deref(),
                    crate::watcher::watch_mode(app),
                    checkpoint_app_data(app).as_deref(),
                ),
            }?;
            let mut slot = GraphSlot::new(store, root_key);
            #[cfg(target_os = "ios")]
            if draft_namespace_adopted {
                slot.store.record_draft_namespace_adoption(
                    tine_store::DraftAdoptionReason::AppContainerMove,
                );
            }
            // The owner lock before the host (CLI PROTOCOL §3.2); a
            // command-line owner yields first (§4).
            let mut failure = None;
            let claimed = claim_owner(app, window_label, &slot.root_key, &mut failure)?;
            *slot.owner_failure.get_mut().unwrap() = failure;
            // On failure the dropped slot closes the Store, and the dropped
            // claim releases the lock.
            let drafts = tine_owner::lease::draft_ownership(claimed.as_ref());
            let host = start_host(app, window_label, &slot.store, &slot.root_key, drafts)?;
            *slot.host.get_mut().unwrap() = PageHostSlot::Running(host);
            (slot, meta, claimed.map(Owner::Claimed))
        }
    };
    let slot = Arc::new(slot);
    let lease = match lease {
        Some(Owner::Adopted(lease)) => {
            lease.adopted_by(&slot);
            Some(lease)
        }
        Some(Owner::Claimed(claimed)) => Some(crate::owner::serve_app(claimed, &slot)),
        None => None,
    };
    *slot.owner.lock().unwrap() = lease;
    let warm_generation = begin_warm_cache(&slot);
    let displaced = {
        let mut registry = state.graphs.write().unwrap();
        match registry.bind(window_label.to_string(), slot.clone()) {
            Ok(displaced) => displaced,
            Err(error) => {
                // The new or adopted host retires (its drafts are kept).
                let released = registry.retirement.retire(slot);
                drop(registry);
                drop(released);
                return Err(error);
            }
        }
    };
    // The replaced graph's Store closes here, after the registry lock is
    // released, so other graph commands do not wait on its teardown.
    // The previous binding's pages leave Spotlight; this graph's reindex
    // follows its warm.
    crate::spotlight::bound(app, window_label, &slot);
    drop(displaced);
    state.note_focused(window_label);
    crate::concord_ledger::attach(app.path().app_data_dir().ok(), &slot);
    let _ = slot.window.set(crate::owner::window::WindowLink::new(
        app.clone(),
        window_label.to_string(),
        slot.binding_generation,
        Arc::downgrade(&slot.store),
    ));
    crate::owner_protection::start_retry(app, &slot);
    crate::watcher::start_slot_events(app.clone(), window_label.to_string(), &slot);
    backup_async(app.clone(), slot.clone());
    crate::seen::bound(app, &slot);
    crate::git_settings::bound(app, &slot);
    // The graph is bound above; a settings write that fails (disk full, EIO)
    // must not return early, or `open_graph_window` skips its cleanup and the
    // graph stays owned by a window that never existed (master graph.rs:629).
    if remember_graph(app, &meta.root).is_err() {
        crate::debug::diag("remembering the opened graph in settings failed");
    }
    if let Some(window) = app.get_webview_window(window_label) {
        let name = Path::new(&meta.root)
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("Graph");
        let _ = window.set_title(&format!("Tine — {name}"));
    }
    let binding_generation = slot.binding_generation;
    let config_problem = config_problem(&slot.store);
    let draft_status = crate::page_commands::draft_status(&slot);
    // After `start_slot_events`: at least the subscription's start revision.
    let published_rev = slot.rescan.emitted();
    warm_cache_async(app.clone(), window_label.to_string(), slot, warm_generation);
    Ok(LoadGraphResult::Loaded {
        meta,
        binding_generation,
        config_problem,
        draft_status,
        published_rev,
    })
}

#[tine_interface::command]
pub(crate) async fn open_graph_window(
    path: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<LoadGraphResult, String> {
    #[cfg(desktop)]
    {
        let _ = state;
        tauri::async_runtime::spawn_blocking(move || open_graph_window_blocking(&app, path))
            .await
            .map_err(|error| format!("graph-open worker failed: {error}"))?
    }
    #[cfg(not(desktop))]
    {
        let _ = (path, app, state);
        Err("multiple graph windows are desktop-only".to_string())
    }
}

/// Load `path` for a new graph window and build that window, off the event
/// thread (`open_graph_window`, and the exit that finds a graph still
/// saving, STEP3 B-QA). A root another window owns only focuses it.
#[cfg(desktop)]
pub(crate) fn open_graph_window_blocking(
    app: &tauri::AppHandle,
    path: String,
) -> Result<LoadGraphResult, String> {
    let state = app.state::<AppState>();
    let id = state.next_window.fetch_add(1, Ordering::Relaxed);
    let label = format!("graph-{id}");
    let result = load_graph_for_label(path, app, &label, &state)?;
    if let LoadGraphResult::Loaded { ref meta, .. } = result {
        let name = Path::new(&meta.root)
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("Graph");
        let builder = tauri::WebviewWindowBuilder::new(
            app,
            &label,
            tauri::WebviewUrl::App("index.html".into()),
        )
        .title(format!("Tine — {name}"))
        .inner_size(1200.0, 820.0)
        .min_inner_size(
            crate::workspace_windows::GRAPH_WINDOW_MIN_SIZE.0,
            crate::workspace_windows::GRAPH_WINDOW_MIN_SIZE.1,
        )
        .initialization_script(format!(
            "window.__GRAPH_PATH__ = {};",
            serde_json::to_string(&meta.root).unwrap_or_else(|_| "\"\"".to_string())
        ))
        // Its boot card in the language current now, not at process start (tine#107).
        .initialization_script(crate::i18n_shell::window_boot_text_script(app));
        #[cfg(target_os = "macos")]
        let builder = builder
            .decorations(true)
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true);
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let builder = builder.decorations(crate::settings::native_frame_active());
        #[cfg(target_os = "windows")]
        let builder =
            builder.additional_browser_args(&crate::webview2_args::windows_browser_args_from_env());
        #[cfg(target_os = "linux")]
        let builder = crate::youtube_identity::configure(builder, app);
        let builder = crate::workspace_windows::attach(builder, app, &label);
        let build_started = std::time::Instant::now();
        let built = builder.build();
        match built {
            Ok(window) => {
                crate::workspace_windows::allow_script_windows(&window);
                #[cfg(target_os = "linux")]
                crate::linux_window_identity::apply_to_window(&window);
                #[cfg(any(target_os = "linux", target_os = "windows"))]
                crate::native_mouse_history::install(&window);
                let _ = window.set_focus();
            }
            Err(error) => {
                let error = error.to_string();
                crate::flight::record_window_create_failed(
                    "graph",
                    &error,
                    app.webview_windows().len(),
                    u64::try_from(build_started.elapsed().as_millis()).unwrap_or(u64::MAX),
                );
                let _ = crate::state::release_window_graph(&state.graphs, &label);
                crate::spotlight::released(app, &label, None);
                return Err(format!("couldn't create graph window: {error}"));
            }
        }
    }
    Ok(result)
}

pub(crate) use tine_interface::config_problem::ConfigProblem;
/// Serialize the store's current config read problem; O(1), no disk access.
pub(crate) fn config_problem(store: &Store) -> Option<ConfigProblem> {
    tine_interface::config_problem::config_problem(&store.config())
}

#[derive(serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) enum LoadGraphResult {
    Loaded {
        meta: GraphMeta,
        binding_generation: u64,
        config_problem: Option<ConfigProblem>,
        /// Crash-recovery availability (§4, B-Q1); None with no page host.
        draft_status: Option<tine_pagehost::DraftStatus>,
        /// The last publication whose window events were already emitted
        /// when this answer was made (`RescanCursor::emitted`); every later
        /// publication's change summary follows on the event channel. The
        /// window's change-summary baseline (`changeSummary.ts`), so its
        /// first summary is read as the delta it is. None: no dispatch yet.
        published_rev: Option<GraphRev>,
    },
    AlreadyCurrent {
        meta: GraphMeta,
        binding_generation: u64,
        config_problem: Option<ConfigProblem>,
        draft_status: Option<tine_pagehost::DraftStatus>,
        /// As for `Loaded`.
        published_rev: Option<GraphRev>,
    },
    FocusedExisting {
        window_label: String,
    },
}

impl LoadGraphResult {
    /// The binding this result created or found in the calling window; a
    /// focus hand-off to another window binds nothing here.
    fn binding_generation(&self) -> Option<u64> {
        match self {
            Self::Loaded {
                binding_generation, ..
            }
            | Self::AlreadyCurrent {
                binding_generation, ..
            } => Some(*binding_generation),
            Self::FocusedExisting { .. } => None,
        }
    }
}

/// Create a brand-new demo graph (the onboarding "Create a new graph" path) and
/// return its root path for the frontend to open. Creates the named child of
/// `dir`, reusing only an empty directory. Does NOT load the graph — the frontend
/// calls `load_graph` with the returned path (matching the "open existing" flow).
#[tine_interface::command]
pub(crate) async fn create_graph(dir: String, name: String) -> Result<CreatedGraph, String> {
    // Writes and fsyncs every demo page (R3): off the main thread.
    crate::state::off_ui(move || {
        create_graph_blocking(dir, name).map(|root| CreatedGraph {
            display_root: tine_base::graph_paths::display_graph_path(&root),
            root,
        })
    })
    .await
}

#[derive(serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct CreatedGraph {
    root: String,
    display_root: String,
}

#[tine_interface::command]
pub(crate) async fn suggest_graph_name(dir: String) -> Result<String, String> {
    crate::state::off_ui(move || {
        tine_store::Store::suggest_graph_name(Path::new(&dir)).map_err(graph_creation_error)
    })
    .await
}

fn graph_creation_error(error: OpenError) -> String {
    match error {
        OpenError::NotAFolder(path) => format!("{} is not a folder", path.display()),
        OpenError::CreateFailed { cause, .. } | OpenError::Io(cause) => cause.message,
        other => format!("Couldn't create the graph: {other}"),
    }
}

fn create_graph_blocking(dir: String, name: String) -> Result<String, String> {
    let dir = dir.as_str();
    if dir.is_empty() {
        return Err("no folder was chosen".into());
    }
    let root =
        tine_ops::guide::create_demo_graph(Path::new(dir), &name).map_err(graph_creation_error)?;
    Ok(root.display().to_string())
}

/// This process's local clock: UTC offset in minutes and the instant sampled.
/// The backend's zone rules are the app's calendar authority (GH #607).
#[derive(serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct LocalClock {
    offset_minutes: i32,
    unix_ms: i64,
}

#[tine_interface::command]
pub(crate) fn local_clock() -> LocalClock {
    let (offset_minutes, unix_ms) = tine_config::date::JournalDate::local_utc_offset_now();
    LocalClock {
        offset_minutes,
        unix_ms,
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) enum AppPlatform {
    Android,
    Ios,
    Desktop,
}

impl std::fmt::Debug for AppPlatform {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&serde_json::to_string(self).map_err(|_| std::fmt::Error)?)
    }
}

#[tine_interface::command]
pub(crate) fn app_platform() -> AppPlatform {
    if cfg!(target_os = "android") {
        AppPlatform::Android
    } else if cfg!(target_os = "ios") {
        AppPlatform::Ios
    } else {
        AppPlatform::Desktop
    }
}

#[cfg(test)]
#[test]
fn platform_initialization_and_ipc_use_the_same_literal() {
    let platform = app_platform();
    let json = serde_json::to_string(&platform).unwrap();
    assert!(matches!(
        json.as_str(),
        r#""android""# | r#""ios""# | r#""desktop""#
    ));
    assert_eq!(json, format!("{platform:?}"));
}

/// Give the first journal paint a head start, then wait for a whole-graph view
/// off the hot path. When the current graph's warm ends, mark it settled for
/// the launch backup and start the Spotlight reindex.
pub(crate) fn warm_cache_async<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window_label: String,
    slot: Arc<GraphSlot>,
    warm_generation: u64,
) {
    std::thread::spawn(move || {
        // Brief delay to reduce contention with the first journal paint.
        // Store::open owns the initial parse; whole_graph waits for its result.
        std::thread::sleep(std::time::Duration::from_millis(250));
        if slot.background_cancelled.load(Ordering::Acquire)
            || slot.warm_generation.load(Ordering::Acquire) != warm_generation
        {
            return; // the graph was switched while we slept — a newer warm owns it
        }
        // Each graph's wait is its own: Store::open owns the parse, so one slow
        // graph must not delay another's warm completion (audit L7s4-04).
        let cancelled = || {
            slot.background_cancelled.load(Ordering::Acquire)
                || slot.warm_generation.load(Ordering::Acquire) != warm_generation
        };
        if cancelled() {
            return;
        }
        settle_launch_warm(
            || {
                // A failed whole-graph read still settles: the waiting reads
                // then take their ordinary (error-reporting) route.
                let _ = slot.store.whole_graph();
            },
            cancelled,
            || {
                let state: State<'_, AppState> = app.state();
                let current = state.graphs.read().unwrap().slot(&window_label);
                let still_current = current.as_ref().is_some_and(|current| {
                    current.binding_generation == slot.binding_generation
                        && current.root_key == slot.root_key
                });
                if still_current {
                    current.unwrap().finish_startup_warm(warm_generation);
                    // The graph is warm: (re)build its Spotlight index (iOS).
                    crate::spotlight::reindex(&app, &window_label, &slot);
                }
            },
        );
    });
}

/// Run a launch warm's `work` and call `finish` exactly once unless cancelled,
/// including after a failed read or panic. The launch backup can then wait for
/// startup idle and the Spotlight reindex can start. O(1) beyond `work`.
fn settle_launch_warm(work: impl FnOnce(), cancelled: impl Fn() -> bool, finish: impl FnOnce()) {
    struct Settle<C: Fn() -> bool, F: FnOnce()> {
        cancelled: C,
        finish: Option<F>,
    }
    impl<C: Fn() -> bool, F: FnOnce()> Drop for Settle<C, F> {
        fn drop(&mut self) {
            if !(self.cancelled)() {
                if let Some(finish) = self.finish.take() {
                    finish();
                }
            }
        }
    }
    let _settle = Settle {
        cancelled,
        finish: Some(finish),
    };
    work();
}

#[cfg(test)]
mod tests {
    #[test]
    fn graph_window_replies_keep_nullable_keys_and_decimal_publication_revisions() {
        use super::*;
        use serde_json::{json, to_value};

        let meta = || {
            GraphMeta::from_config(
                "graph".into(),
                &tine_config::Config::default(),
                &tine_config::date::JournalFormat::default(),
            )
        };
        let loaded = to_value(LoadGraphResult::Loaded {
            meta: meta(),
            binding_generation: 19,
            config_problem: None,
            draft_status: Some(tine_pagehost::DraftStatus::default()),
            published_rev: Some(GraphRev::try_from("9007199254740993".to_owned()).unwrap()),
        })
        .unwrap();
        assert_eq!(loaded["kind"], "loaded");
        assert_eq!(loaded["binding_generation"], 19);
        assert_eq!(loaded["published_rev"], "9007199254740993");
        assert_eq!(
            loaded["draft_status"],
            json!({"unavailable": null, "unreadable": [], "unsaved": [], "kept": []})
        );
        assert_eq!(
            loaded.as_object().unwrap().get("config_problem"),
            Some(&serde_json::Value::Null)
        );

        let current = to_value(LoadGraphResult::AlreadyCurrent {
            meta: meta(),
            binding_generation: 19,
            config_problem: None,
            draft_status: None,
            published_rev: None,
        })
        .unwrap();
        assert_eq!(current["kind"], "already_current");
        for field in ["config_problem", "draft_status", "published_rev"] {
            assert_eq!(
                current.as_object().unwrap().get(field),
                Some(&serde_json::Value::Null)
            );
        }
        assert_eq!(
            to_value(LoadGraphResult::FocusedExisting {
                window_label: "main".into()
            })
            .unwrap(),
            json!({"kind": "focused_existing", "window_label": "main"})
        );
        assert_eq!(
            to_value(CaptureGraphBindingResult {
                binding_generation: 19,
                meta: meta()
            })
            .unwrap(),
            json!({"binding_generation": 19, "meta": loaded["meta"]})
        );
        assert_eq!(
            to_value(GraphAccessInspection {
                graph_root: "graph".into(),
                display_graph_root: "Graph".into(),
                wsl_rootfs: false,
                external_assets_path: None,
                display_external_assets_path: None,
                approved: true,
                same_graph: true,
            })
            .unwrap(),
            json!({"graph_root": "graph", "display_graph_root": "Graph", "wsl_rootfs": false,
            "external_assets_path": null, "display_external_assets_path": null, "approved": true,
            "same_graph": true})
        );
    }

    /// APP-bound: `inspect_graph_access`'s `same_graph` compares the roots two
    /// spellings resolve to, not the spellings.
    #[test]
    fn two_spellings_of_one_graph_resolve_to_one_root() {
        let dir = scratch("same-graph-spellings");
        let slash = format!("{}/", dir.display());
        let dotted = format!("{}/journals/..", dir.display());
        let root = canonical_graph_root(&dir.display().to_string()).unwrap();
        assert_eq!(canonical_graph_root(&slash).unwrap(), root);
        assert_eq!(canonical_graph_root(&dotted).unwrap(), root);
        assert_ne!(
            canonical_graph_root(&format!("{}/pages", dir.display())).unwrap(),
            root
        );
    }

    #[test]
    fn background_startup_result_is_owned_once_and_open_errors_reach_load() {
        let dir = scratch("startup-owned-result");
        let startup = StartupGraph::default();
        startup.begin(dir.clone(), None, Default::default(), None);
        // Wait for completion before the webview requests its result: warming
        // starts at setup rather than at the first load command.
        while !startup.0.lock().unwrap().as_ref().unwrap().1.is_finished() {
            std::thread::yield_now();
        }
        let loaded = startup.take(&dir).unwrap().unwrap();
        assert_eq!(loaded.meta.root, dir.display().to_string());
        assert!(
            startup.take(&dir).is_none(),
            "launch result has exactly one owner"
        );
        drop(loaded);
        let missing = dir.join("missing");
        startup.begin(missing.clone(), None, Default::default(), None);
        assert!(
            startup.take(&missing).unwrap().is_err(),
            "I-22: open errors reach the load command, never setup"
        );
        startup.begin(dir.clone(), None, Default::default(), None);
        assert!(
            startup.take(&missing).is_none(),
            "a changed launch target cannot consume the old graph"
        );
        assert!(startup.take(&dir).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Master 39b88bd69 (GH #543): a launch warm that ended without being
    /// cancelled always sends its completion signal exactly once -- on success,
    /// after a failed read, and after a panic; a cancelled warm stays silent.
    #[test]
    fn a_launch_warm_that_ends_uncancelled_always_signals_completion() {
        let signalled = std::cell::Cell::new(0);
        settle_launch_warm(|| {}, || false, || signalled.set(signalled.get() + 1));
        assert_eq!(
            signalled.get(),
            1,
            "ended: not exactly one completion signal"
        );

        let signalled = std::sync::atomic::AtomicBool::new(false);
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            settle_launch_warm(
                || panic!("warm panicked"),
                || false,
                || signalled.store(true, Ordering::Release),
            )
        }));
        assert!(panicked.is_err());
        assert!(
            signalled.load(Ordering::Acquire),
            "panicked: no completion signal"
        );

        let signalled = std::cell::Cell::new(false);
        settle_launch_warm(|| {}, || true, || signalled.set(true));
        assert!(
            !signalled.get(),
            "cancelled: a newer warm owns the window's signal"
        );
    }
    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn moved_last_graph_reaches_a_canonical_root_error() {
        let missing =
            std::env::temp_dir().join(format!("tine-moved-last-graph-{}", std::process::id()));
        assert!(Store::canonical_root(&missing).is_err());
        assert_eq!(
            usable_last_graph_path(Some(missing.display().to_string())),
            None
        );
        let present = Path::new(env!("CARGO_MANIFEST_DIR")).display().to_string();
        assert_eq!(usable_last_graph_path(Some(present.clone())), Some(present));
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tine-graph-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("journals")).unwrap();
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        dir
    }

    fn bound_state(root: &Path, window: &str, focused: &str) -> Arc<AppState> {
        let state = AppState {
            graphs: std::sync::RwLock::new(Default::default()),
            graph_load: std::sync::Mutex::new(()),
            last_focused: std::sync::Mutex::new(Some(focused.into())),
            capture_graph: std::sync::Mutex::new(Default::default()),
            #[cfg(desktop)]
            next_window: std::sync::atomic::AtomicU64::new(2),
        };
        let store = Store::open(root, OpenOptions::default()).unwrap().0;
        state
            .graphs
            .write()
            .unwrap()
            .bind(
                window.into(),
                Arc::new(GraphSlot::new(store, root.to_path_buf())),
            )
            .unwrap();
        Arc::new(state)
    }

    #[test]
    fn capture_config_uses_the_shows_graph_and_rejects_a_replaced_binding() {
        let dir = scratch("capture-workflow");
        std::fs::create_dir_all(dir.join("logseq")).unwrap();
        std::fs::write(dir.join("logseq/config.edn"), "{:preferred-workflow :todo}").unwrap();
        let state = bound_state(&dir, "graph-1", "another-window");
        let slot = slot_for_window(&state, "graph-1").unwrap();
        state.bind_capture_graph("graph-1".into(), slot.binding_generation);
        let result = capture_graph_config(&state).unwrap();
        assert_eq!(result.binding_generation, slot.binding_generation);
        assert_eq!(result.meta.preferred_workflow, "todo");
        assert_eq!(result.meta.root, dir.display().to_string());
        // The same label now owns a new binding. Never return its config for
        // the old show, even if focus still points at that label.
        state.bind_capture_graph("graph-1".into(), slot.binding_generation + 1);
        assert!(capture_graph_config(&state).is_err());
        drop(slot);
        drop(state);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn opening_a_root_bound_in_another_window_survives_a_queued_registry_writer() {
        // R2 / I-21: the "already open in another window" branch must not hold
        // a registry read guard while it activates that window and re-reads
        // the registry. std's RwLock blocks a new reader behind a queued
        // writer (a window bind or the `Destroyed` handler), so a guard kept
        // alive by an `if let` scrutinee (edition 2021) deadlocks both threads
        // and the UI. Exemplar: `route_bound_root` snapshots, then acts.
        use std::sync::mpsc::channel;
        use std::time::Duration;
        let dir = scratch("bound-root-queued-writer");
        let state = bound_state(&dir, "graph-1", "graph-2");
        let (entered_tx, entered) = channel();
        let (go, go_rx) = channel::<()>();
        let (done_tx, done) = channel();
        let routing = {
            let (state, dir) = (state.clone(), dir.clone());
            std::thread::spawn(move || {
                let result = route_bound_root(
                    &state,
                    &dir,
                    "graph-2",
                    |_| {
                        entered_tx.send(()).unwrap();
                        go_rx.recv().unwrap();
                        true
                    },
                    |_| {},
                );
                let _ = done_tx.send(result.map(|routed| routed.is_some()));
            })
        };
        entered.recv_timeout(Duration::from_secs(30)).unwrap();
        let (wrote_tx, wrote) = channel();
        {
            let state = state.clone();
            std::thread::spawn(move || {
                drop(state.graphs.write().unwrap());
                let _ = wrote_tx.send(());
            });
        }
        // Give the writer time to queue behind any guard the router holds.
        std::thread::sleep(Duration::from_millis(300));
        go.send(()).unwrap();
        let routed = done.recv_timeout(Duration::from_secs(10));
        assert_eq!(
            routed,
            Ok(Ok(true)),
            "the bound-root branch deadlocked against a queued registry writer"
        );
        wrote.recv_timeout(Duration::from_secs(10)).unwrap();
        routing.join().unwrap();
        assert_eq!(
            state.last_focused.lock().unwrap().as_deref(),
            Some("graph-1"),
            "activation still moves capture routing to the owning window"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn graph_load_proposes_journal_renames_instead_of_performing_them() {
        let dir = scratch("propose-journal-rename");
        std::fs::create_dir_all(dir.join("logseq")).unwrap();
        std::fs::write(
            dir.join("logseq").join("config.edn"),
            "{:preferred-format \"Org\"\n :journal/page-title-format \"EEEE, dd-MM-yyyy\"}\n",
        )
        .unwrap();
        let title_named = dir.join("journals").join("Thursday, 25-06-2026.org");
        std::fs::write(&title_named, "* original title-named journal\n").unwrap();

        let loaded =
            open_graph_for_load(dir.to_str().unwrap(), None, Default::default(), None).unwrap();
        let expected_session = tine_owner::session_id(Path::new(&loaded.meta.root));
        assert_eq!(loaded.meta.session_id, expected_session);
        let root_key = Path::new(&loaded.meta.root).to_path_buf();

        assert_eq!(
            std::fs::read_to_string(&title_named).unwrap(),
            "* original title-named journal\n",
            "opening a graph must not rename journal files"
        );
        assert!(!dir.join("journals").join("2026_06_25.org").exists());
        assert_eq!(
            tine_ops::journals::journal_filename_migrations(&loaded.store).unwrap(),
            vec![tine_ops::journals::JournalFilenameMigration {
                from: "Thursday, 25-06-2026.org".into(),
                to: "2026_06_25.org".into(),
            }],
            "the rename is proposed instead"
        );
        let slot = GraphSlot::new(loaded.store, root_key);
        assert_eq!(graph_meta(&slot).session_id, expected_session);
        drop(slot);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Master e6f9b6e1ceae: journal files are renamed only when the user applies
    /// the Settings proposal, after a snapshot. A second caller (graph open, a
    /// journal-format change) renames the user's files unasked. Exemplar:
    /// `commands.rs::apply_journal_filename_migrations`.
    #[test]
    fn only_the_applied_proposal_renames_journal_files() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        // A test-only module (declared `#[cfg(test)] mod x;` in a crate root)
        // runs no command: `host_off_refusal_tests.rs` calls the writer only to
        // show an off host refuses it.
        let test_only = |dir: &str, stem: &str| {
            ["lib.rs", "main.rs"].iter().any(|crate_root| {
                std::fs::read_to_string(root.join(dir).join(crate_root))
                    .unwrap_or_default()
                    .contains(&format!("#[cfg(test)]\nmod {stem};"))
            })
        };
        let mut callers = Vec::new();
        for dir in [
            "src-tauri/src",
            "crates/tine-graph-features/src",
            "crates/tine-pagehost/src",
            "crates/tine-interface/src",
            "crates/tine-ops/src",
            "crates/tine-render/src",
        ] {
            for entry in std::fs::read_dir(root.join(dir)).unwrap() {
                let path = entry.unwrap().path();
                let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
                if test_only(dir, &stem) {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                // A call, not the definition or this census's own string literals.
                let calls = text.lines().filter(|line| {
                    line.contains("migrate_journal_filenames(")
                        && !line.contains("fn migrate_journal_filenames(")
                        && !line.contains('"')
                });
                if calls.count() > 0 {
                    callers.push(path.file_name().unwrap().to_string_lossy().into_owned());
                }
            }
        }
        assert_eq!(
            callers,
            ["commands.rs"],
            "only apply_journal_filename_migrations may rename journal files (master e6f9b6e1ceae)"
        );
    }

    #[cfg(unix)]
    #[test]
    fn open_error_adapter_keeps_legacy_layout_text() {
        let dir = scratch("layout-error-text");
        let outside = scratch("layout-outside");
        std::fs::remove_dir(dir.join("pages")).unwrap();
        std::os::unix::fs::symlink(outside.join("pages"), dir.join("pages")).unwrap();
        let new = open_graph_for_load(dir.to_str().unwrap(), None, Default::default(), None)
            .err()
            .unwrap();
        assert_eq!(
            new,
            "unsafe graph layout: pages directory escapes graph root: \"pages\""
        );
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(outside);
    }

    /// ADR 0070, item 4 (2026-10-02): the launch checkpoint lives in Tauri's
    /// app-data dir on all five shipped targets. The `dirs` crate the first
    /// revision used has no Android arm (it resolves `$HOME/.local/share`,
    /// outside the app sandbox), so Android and iOS kept no checkpoint.
    /// GH #713 (ADR 0058, `window.create_failed`): a graph window gets a WebView2
    /// environment of its own, a workspace popup shares its opener's. The
    /// diagnostics `window` token reports that difference, so pin it.
    #[test]
    fn graph_windows_build_their_own_webview_environment_and_popups_share_one() {
        let source = include_str!("graph.rs");
        let production = &source[..source.find("#[cfg(test)]\nmod tests").unwrap()];
        let start = production
            .find("pub(crate) fn open_graph_window_blocking")
            .unwrap();
        let body = &production[start..];
        let body = &body[..body.find("\n}\n").unwrap()];
        assert!(body.contains("record_window_create_failed(\n                    \"graph\""));
        for shared in ["window_features", "with_environment", ".environment("] {
            assert!(!body.contains(shared), "graph window names {shared}");
        }
        let popups = include_str!("workspace_windows.rs");
        assert!(popups.contains(".window_features(features)"));
        assert!(popups.contains("record_window_create_failed(\n                    \"workspace\""));
    }

    #[test]
    fn launch_checkpoints_live_in_tauri_app_data_on_every_platform() {
        let app_data = Path::new("/app-data");
        let path = launch_checkpoint_path(app_data, Path::new("/graphs/notes"));
        assert!(path.starts_with(app_data.join("launch-checkpoints")));
        assert_eq!(path.extension().unwrap(), "bin");
        let source = include_str!("graph.rs");
        let production = &source[..source.find("#[cfg(test)]\nmod tests").unwrap()];
        let start = production
            .find("pub(crate) fn checkpoint_app_data")
            .expect("the checkpoint dir comes from checkpoint_app_data (Tauri app_data_dir)");
        let body = &production[start..];
        let body = &body[..body.find("\n}\n").unwrap()];
        assert!(
            body.contains("app.path().app_data_dir()"),
            "the checkpoint dir is Tauri's app_data_dir, as concord_ledger::attach uses"
        );
        assert!(
            !body.contains("cfg(target_os") && !body.contains("dirs::"),
            "no platform branch: one rule names Linux, Windows, macOS, iOS and Android"
        );
        assert!(
            !production
                .contains("current_app_data_dir().map(|dir| dir.join(\"launch-checkpoints\")"),
            "the dirs-based checkpoint dir is gone"
        );
    }

    /// ADR 0070, item 5 (2026-10-02): removing a graph deletes its
    /// checkpoint, best-effort.
    #[test]
    fn forgetting_a_graph_deletes_its_checkpoint_best_effort() {
        let app_data = scratch("forget-checkpoint");
        let root = "/graphs/notes";
        let path = launch_checkpoint_path(&app_data, Path::new(root));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"TINECKPT").unwrap();
        let other = launch_checkpoint_path(&app_data, Path::new("/graphs/other"));
        std::fs::write(&other, b"TINECKPT").unwrap();
        forget_launch_checkpoint(Some(&app_data), root);
        assert!(!path.exists(), "the removed graph's checkpoint is deleted");
        assert!(other.exists(), "another graph's checkpoint is kept");
        // Already gone, or no app-data dir: nothing to do, nothing fails.
        forget_launch_checkpoint(Some(&app_data), root);
        forget_launch_checkpoint(None, root);
        let settings = include_str!("settings.rs");
        let command = &settings[settings
            .find("pub(crate) async fn forget_known_graph")
            .expect("the removal command")..];
        let command = &command[..command.find("\n}\n").unwrap()];
        assert!(
            command.contains("forget_launch_checkpoint("),
            "forget_known_graph deletes the graph's launch checkpoint"
        );
        let _ = std::fs::remove_dir_all(app_data);
    }
}

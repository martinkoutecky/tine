use crate::state::{slot_for_context, GraphContext};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::Manager;
use tine_files::regular_file::read_app_text;
use tine_owner::register::{self, Folder, GraphKey};

static NATIVE_FRAME_ACTIVE: OnceLock<bool> = OnceLock::new();

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub(crate) struct KnownGraph {
    pub(crate) path: String,
    pub(crate) name: String,
}

/// UI reply only: device settings continue serializing KnownGraph unchanged.
#[derive(serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct DisplayKnownGraph {
    pub(crate) path: String,
    name: String,
    display_path: String,
}

impl From<KnownGraph> for DisplayKnownGraph {
    fn from(graph: KnownGraph) -> Self {
        Self {
            display_path: tine_base::graph_paths::display_graph_path(&graph.path),
            path: graph.path,
            name: graph.name,
        }
    }
}

// --- local app settings (outside the graph): currently just the backup keep
// count. A tiny JSON file in the OS app-data dir. ---
pub(crate) fn settings_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join(SETTINGS_FILE))
}

const SETTINGS_FILE: &str = "tine-settings.json";

/// A fixed settings-file entry generated from the shared table.
pub(crate) struct FilePref<T, K = &'static str> {
    key: K,
    default: T,
}

impl<T: Copy> FilePref<T> {
    pub(crate) const fn key(&self) -> &'static str {
        self.key
    }

    pub(crate) const fn default(&self) -> T {
        self.default
    }
}

include!(concat!(env!("OUT_DIR"), "/file_preferences.rs"));

/// The settings file under `app_data`, for a process without a Tauri handle.
pub(crate) fn settings_path_in(app_data: &std::path::Path) -> PathBuf {
    app_data.join(SETTINGS_FILE)
}

/// The one decoder of device-settings text. A leading UTF-8 byte-order mark
/// (Windows tools add one) is not content, and a blank file is a fresh start
/// (`None`); anything else must be JSON. The readers' size bound is on the file
/// as stored, so the mark's three bytes count toward it.
pub(crate) fn decode_settings(text: &str) -> serde_json::Result<Option<serde_json::Value>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Ok(None);
    }
    serde_json::from_str(text).map(Some)
}

/// The device-settings file at `path`: `None` when it is missing or blank, an
/// error when it exists but cannot be read, decoded, or is not a JSON object.
pub(crate) fn read_settings_at(
    path: &std::path::Path,
) -> std::io::Result<Option<serde_json::Value>> {
    match read_app_text(path) {
        Ok(text) => {
            let invalid = |error| std::io::Error::new(std::io::ErrorKind::InvalidData, error);
            match decode_settings(&text).map_err(|error| invalid(error.to_string()))? {
                Some(json) if !json.is_object() => Err(invalid("not a JSON object".into())),
                json => Ok(json),
            }
        }
        // A link whose target is absent is an entry that exists.
        Err(error)
            if error.kind() == std::io::ErrorKind::NotFound
                && std::fs::symlink_metadata(path)
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn app_bool_at(path: &std::path::Path, key: &str, default: bool) -> bool {
    read_settings_value_at(path)
        .and_then(|value| value.get(key).and_then(serde_json::Value::as_bool))
        .unwrap_or(default)
}

/// Freeze the native-frame preference before Tauri constructs any windows.
/// Tao does not support changing Linux decorations on an existing window, so
/// every window created by this process must use the same startup value.
pub(crate) fn init_native_frame_active() -> bool {
    let pref = file_prefs::NATIVE_WINDOW_FRAME;
    *NATIVE_FRAME_ACTIVE.get_or_init(|| {
        crate::app_identity::current_app_data_dir()
            .map(|dir| app_bool_at(&settings_path_in(&dir), pref.key(), pref.default()))
            .unwrap_or(pref.default())
    })
}

pub(crate) fn native_frame_active() -> bool {
    init_native_frame_active()
}
/// Serializes ALL device-settings (tine-settings.json) writers; every `set_*` below
/// goes through `update_settings`, which routes to the device settings atomic_update
/// (audit M1): the JSON is read-modify-written under this lock + atomically (temp +
/// fsync + rename), so a crash can't truncate it, a concurrent `set_*` can't clobber
/// another's key, and a transient read error aborts instead of resetting all prefs.
static SETTINGS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The one door for device-settings writes. A settings file that exists but does
/// not parse as a JSON object (an external edit, a sync tool's mangled copy) is
/// REFUSED, never rebuilt from `{}`: writing the default view back would erase
/// every known graph, plugin state, asset approval and cached registry (I-9), and
/// a non-object root would panic the `json[key] = ..` mutators. The file is left
/// byte-for-byte untouched and the error names it, so the user can repair or
/// remove it. A missing or blank file is a fresh start. Unknown keys (a newer
/// Tine) are carried through because `mutate` edits the parsed object in place.
/// In-scope scenario for the refusal: an external editor or a sync tool left
/// invalid bytes in this device-local file.
pub(crate) fn update_settings_strict_at(
    path: &std::path::Path,
    mutate: impl Fn(&mut serde_json::Value) -> Result<(), String>,
) -> Result<(), String> {
    tine_files::atomic_file::atomic_update(path, &SETTINGS_LOCK, |content| {
        let mut json = decode_settings(content)
            .map_err(|error| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!(
                        "device settings file {} is not valid JSON ({error}); \
                         it was left untouched, repair or remove it",
                        path.display()
                    ),
                )
            })?
            .unwrap_or_else(|| serde_json::json!({}));
        if !json.is_object() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "device settings file {} does not hold a JSON object; \
                     it was left untouched, repair or remove it",
                    path.display()
                ),
            ));
        }
        mutate(&mut json)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        serde_json::to_string_pretty(&json)
            .map(|mut text| {
                text.push('\n');
                text
            })
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
    })
    .map_err(|error| error.to_string())
}

/// Merge one or more keys into the device-settings JSON, durably (see
/// [`update_settings_strict_at`] for the refusal rule).
pub(crate) fn update_settings_at(
    path: &std::path::Path,
    mutate: impl Fn(&mut serde_json::Value),
) -> Result<(), String> {
    update_settings_strict_at(path, |json| {
        mutate(json);
        Ok(())
    })
}

pub(crate) fn update_settings(
    app: &tauri::AppHandle,
    mutate: impl Fn(&mut serde_json::Value),
) -> Result<(), String> {
    let p = settings_path(app).ok_or("no app-data dir")?;
    update_settings_at(&p, mutate)
}

/// The device-settings JSON at `path`, if it can be read and parsed.
pub(crate) fn read_settings_value_at(path: &std::path::Path) -> Option<serde_json::Value> {
    read_settings_at(path).ok().flatten()
}

static APP_DATA: OnceLock<PathBuf> = OnceLock::new();

/// Record the app-data directory once at launch, so code without a Tauri
/// handle (the git writers, ADR 0078) can read device settings. Unit tests
/// never call it, so they never read the developer's settings.
pub(crate) fn note_app_data(dir: &std::path::Path) {
    let _ = APP_DATA.set(dir.to_path_buf());
}

/// "Your name", read from the settings file at the moment of use (no copy
/// to go stale): one line, single spaces, trimmed, as the frontend stores it.
/// Empty when unset, unreadable, or before launch recorded the app data.
pub(crate) fn your_name() -> String {
    let pref = file_prefs::COMMENT_AUTHOR_NAME;
    APP_DATA
        .get()
        .and_then(|dir| read_settings_value_at(&settings_path_in(dir)))
        .and_then(|value| value.get(pref.key())?.as_str().map(str::to_owned))
        .map(|name| name.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_else(|| pref.default().to_owned())
}

/// The device settings that say which graph is which. Settings that cannot be read are
/// an error, never empty ones: a graph would lose its name, or be taken for abandoned.
pub(crate) fn read_register(app: &tauri::AppHandle) -> Result<serde_json::Value, String> {
    let path = settings_path(app).ok_or("no app-data dir")?;
    let read = read_settings_at(&path).map_err(|error| error.to_string())?;
    Ok(read.unwrap_or_default())
}

/// The device-settings JSON, if it can be read and parsed.
pub(crate) fn read_settings_value(app: &tauri::AppHandle) -> Option<serde_json::Value> {
    settings_path(app).and_then(|path| read_settings_value_at(&path))
}

fn graph_display_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or(path)
        .to_string()
}

fn parse_known_graphs(json: &serde_json::Value) -> Vec<KnownGraph> {
    let graphs = json["known_graphs"].as_array().into_iter().flatten();
    graphs
        .filter_map(|graph| serde::Deserialize::deserialize(graph).ok())
        .collect()
}

fn remember_graph_json(json: &mut serde_json::Value, path: &str) {
    forget_graph_json(json, path);
    let graph = serde_json::json!({ "path": path, "name": graph_display_name(path) });
    match json["known_graphs"].as_array_mut() {
        Some(graphs) => graphs.insert(0, graph),
        None => json["known_graphs"] = serde_json::json!([graph]),
    }
    json["last_graph_path"] = serde_json::Value::String(path.to_string());
}

fn forget_graph_json(json: &mut serde_json::Value, path: &str) {
    if let Some(graphs) = json["known_graphs"].as_array_mut() {
        graphs.retain(|graph| graph["path"] != path);
    }
}

fn external_assets_approvals(
    json: &serde_json::Value,
) -> serde_json::Map<String, serde_json::Value> {
    json.get("external_assets_approvals")
        .and_then(serde_json::Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// The trust grant is deliberately device-local and keyed by BOTH the
/// graph and canonical external target. It never enters graph content, and
/// a retargeted symlink/junction therefore cannot inherit the old grant.
pub(crate) fn approved_external_assets(
    app: &tauri::AppHandle,
    graph_root: &std::path::Path,
) -> Option<PathBuf> {
    let json = read_settings_value(app)?;
    let (key, _) = Folder::read(graph_root).graph(&json);
    approved_external_assets_in(&json, &key)
}

/// `approved_external_assets` of the graph `key` in the device settings `json`.
pub(crate) fn approved_external_assets_in(
    json: &serde_json::Value,
    key: &GraphKey,
) -> Option<PathBuf> {
    let approved = external_assets_approvals(json);
    approved.get(key.as_str())?.as_str().map(PathBuf::from)
}

pub(crate) fn remember_external_assets_approval(
    app: &tauri::AppHandle,
    graph_root: &std::path::Path,
    assets_root: &std::path::Path,
) -> Result<(), String> {
    let folder = Folder::read(graph_root);
    let assets = assets_root.display().to_string();
    update_settings(app, |json| {
        let (graph, _) = folder.graph(json);
        remember_external_assets_approval_json(json, &graph, &assets)
    })
}

fn remember_external_assets_approval_json(
    json: &mut serde_json::Value,
    graph: &GraphKey,
    assets: &str,
) {
    let mut approvals = external_assets_approvals(json);
    approvals.insert(graph.as_str().to_owned(), assets.into());
    json["external_assets_approvals"] = serde_json::Value::Object(approvals);
}

/// The graph in the folder `from` is in `folder` from now on, and is the last one used.
/// `json` itself says which graph that is, never a key read from settings before.
pub(crate) fn arrive(json: &mut serde_json::Value, from: &Folder, folder: &Folder) {
    let (key, _) = from.graph(json);
    if let Some(left) = register::arrive(json, &key, folder) {
        forget_graph_json(json, &left);
    }
    remember_graph_json(json, &folder.place);
}

/// The id of the graph `key`, open in `store`; made, and written down, if it has none.
pub(crate) fn identify(
    store: &tine_store::Store,
    root: &std::path::Path,
    key: &GraphKey,
) -> Result<String, String> {
    tine_engine::link_identity::ensure_link_identity(store, || identified(root, key))
}

/// The graph `key` got its id: its entry learns it now, so that a folder
/// renamed before the next open is still known.
pub(crate) fn identified(root: &std::path::Path, key: &GraphKey) {
    let written = APP_DATA.get().map(|data| identified_at(data, root, key));
    if let Some(Err(error)) = written {
        crate::debug::diag_private("graph-id-not-recorded", error);
    }
}

fn identified_at(
    data: &std::path::Path,
    root: &std::path::Path,
    key: &GraphKey,
) -> Result<(), String> {
    let folder = Folder::read(root);
    update_settings_at(&settings_path_in(data), |json| {
        // The graph can have moved away from this folder meanwhile.
        if folder.graph(json).0 == *key {
            register::arrive(json, key, &folder);
        }
    })
}

/// Write down that the graph found in `opened` is open there: the folder as it was when
/// the open asked whose it is, since an open can give it an id.
pub(crate) fn remember_graph(app: &tauri::AppHandle, opened: &Folder) -> Result<(), String> {
    let now = Folder::read(std::path::Path::new(&opened.place));
    update_settings(app, |json| arrive(json, opened, &now))
}

#[tine_interface::command]
pub(crate) fn list_known_graphs(app: tauri::AppHandle) -> Vec<DisplayKnownGraph> {
    settings_path(&app)
        .and_then(|p| read_settings_value_at(&p))
        .map(|json| {
            parse_known_graphs(&json)
                .into_iter()
                .map(DisplayKnownGraph::from)
                .collect()
        })
        .unwrap_or_default()
}

#[tine_interface::command]
pub(crate) async fn forget_known_graph(path: String, app: tauri::AppHandle) -> Result<(), String> {
    crate::state::off_ui(move || {
        let folder = Folder::read(std::path::Path::new(&path));
        let (graph, _) = folder.graph(&read_register(&app)?);
        update_settings(&app, |json| forget_graph_json(json, &path))?;
        crate::spotlight::forget(&app, &path);
        // Best-effort, after the removal itself; never fails it (ADR 0070).
        let app_data = crate::graph::checkpoint_app_data(&app);
        crate::graph::forget_launch_checkpoint(app_data.as_deref(), &graph);
        Ok(())
    })
    .await
}

/// Reveal a remembered graph root in the desktop file manager. Only paths
/// already in the known-graph list are accepted; absent paths and mobile
/// platforms return an error. Cost: O(known graphs) plus one OS handoff.
/// The file-manager handoff waits for `dbus-send`'s reply, so it runs on the
/// blocking pool, off the UI thread (GH #623, I-21).
#[tine_interface::command]
pub(crate) async fn reveal_known_graph(path: String, app: tauri::AppHandle) -> Result<(), String> {
    if !list_known_graphs(app)
        .iter()
        .any(|known| known.path == path)
    {
        return Err("that graph is not in the known-graph list".into());
    }
    #[cfg(desktop)]
    {
        tauri::async_runtime::spawn_blocking(move || {
            crate::platform::reveal_page_source(std::path::Path::new(&path))
        })
        .await
        .map_err(|error| error.to_string())?
    }
    #[cfg(not(desktop))]
    {
        Err("showing a graph folder is available on desktop only".into())
    }
}

pub(crate) fn last_graph_path(app: &tauri::AppHandle) -> Option<String> {
    settings_path(app)
        .and_then(|p| read_settings_value_at(&p))
        .and_then(|json| {
            json.get("last_graph_path")
                .and_then(|value| value.as_str())
                .map(str::to_string)
        })
}

/// Only an unchosen device can learn from a successful presentation.
/// Recheck inside the atomic update, including on an external edit retry.
#[cfg(desktop)]
pub(crate) fn capture_opened(app: &tauri::AppHandle) {
    static FIRST: std::sync::Once = std::sync::Once::new();
    FIRST.call_once(|| {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let pref = file_prefs::KEEP_CAPTURE_READY;
            if device_string(&app, pref).is_empty() {
                if let Err(error) = update_settings(&app, learn_capture) {
                    crate::debug::diag_private("capture-setting", error);
                }
            }
        });
    });
}

fn learn_capture(json: &mut serde_json::Value) {
    let key = file_prefs::KEEP_CAPTURE_READY.key();
    if json.get(key).is_none() {
        json[key] = "on".into();
    }
}

/// Quick-capture Enter behaviour (app-level, in tine-settings.json): true → a
/// plain Enter files the capture; false (default) → Enter makes a new block and
/// Cmd/Ctrl+Enter files.
#[tine_interface::command]
pub(crate) fn get_capture_enter_files(app: tauri::AppHandle) -> bool {
    device_bool(&app, file_prefs::CAPTURE_ENTER_FILES)
}

#[tine_interface::command]
pub(crate) async fn set_capture_enter_files(
    value: bool,
    app: tauri::AppHandle,
) -> Result<(), String> {
    crate::state::off_ui(move || {
        update_settings(&app, |json| {
            json[file_prefs::CAPTURE_ENTER_FILES.key()] = serde_json::Value::Bool(value);
        })
    })
    .await
}

/// Legacy `[[`/`#` autocomplete preference (app-level, in tine-settings.json):
/// true → Enter links the first match; false (default, OG) → Enter creates a new
/// page/tag unless an exact match exists. Read-only: it is the migration source
/// for the three-mode `linkAutocompletePolicy` string key, which is the only writer.
#[tine_interface::command]
pub(crate) fn get_link_first_match(app: tauri::AppHandle) -> bool {
    device_bool(&app, file_prefs::LINK_FIRST_MATCH)
}

/// Smooth-scrolling preference (app-level, in tine-settings.json). Experimental,
/// default false. Read at startup by the frontend to (re-)install Lenis. Device-
/// local because it's a feel preference, not graph data.
#[tine_interface::command]
pub(crate) fn get_smooth_scroll(app: tauri::AppHandle) -> bool {
    device_bool(&app, file_prefs::SMOOTH_SCROLL)
}

#[tine_interface::command]
pub(crate) async fn set_smooth_scroll(value: bool, app: tauri::AppHandle) -> Result<(), String> {
    crate::state::off_ui(move || {
        update_settings(&app, |json| {
            json[file_prefs::SMOOTH_SCROLL.key()] = serde_json::Value::Bool(value);
        })
    })
    .await
}

/// Device-local boolean preference, O(settings bytes). The query crossing key
/// is graph-scoped: it reads/writes the current bound graph's master-compatible
/// notices record instead of tine-settings.json. Other keys are device-wide.
#[tine_interface::command]
pub(crate) fn get_app_bool(
    key: String,
    default: bool,
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> bool {
    if key != file_prefs::QUERYCROSSINGNOTICEDISMISSED.key() {
        return device_bool(&app, FilePref { key: &key, default });
    }
    slot_for_context(&state)
        .ok()
        .zip(app.path().app_data_dir().ok())
        .is_some_and(|(slot, dir)| master_crossing_notice_dismissed(&dir, &slot.key))
}

pub(crate) fn device_bool(app: &tauri::AppHandle, pref: FilePref<bool, &str>) -> bool {
    settings_path(app)
        .map(|path| app_bool_at(&path, pref.key, pref.default))
        .unwrap_or(pref.default)
}

fn notices_path(dir: &std::path::Path, graph: &GraphKey) -> PathBuf {
    let name = format!("{}-notices.json", graph.id());
    dir.join("sessions").join(name)
}

fn parse_notices(text: &str) -> serde_json::Value {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .filter(|json| {
            json.is_object()
                && json.get("dismissed").is_none_or(|keys| {
                    keys.as_array()
                        .is_some_and(|keys| keys.iter().all(|key| key.is_string()))
                })
        })
        .unwrap_or_else(|| serde_json::json!({"dismissed": []}))
}

fn load_notices_at(path: &std::path::Path) -> serde_json::Value {
    match read_app_text(path) {
        Ok(text) => parse_notices(&text),
        Err(error) => {
            // Recovery over refusal for disposable notices, as on master.
            if error.kind() != std::io::ErrorKind::NotFound {
                crate::debug::diag_private("notice-read-failed", error.to_string());
            }
            serde_json::json!({"dismissed": []})
        }
    }
}

fn master_crossing_notice_dismissed(dir: &std::path::Path, graph: &GraphKey) -> bool {
    notice_dismissed(dir, graph, "query-crossing")
}

/// Whether the graph's notices record lists `notice` as dismissed.
pub(crate) fn notice_dismissed(dir: &std::path::Path, graph: &GraphKey, notice: &str) -> bool {
    load_notices_at(&notices_path(dir, graph))["dismissed"]
        .as_array()
        .is_some_and(|keys| keys.iter().any(|key| key.as_str() == Some(notice)))
}

static NOTICES_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// One device-private, atomic read/modify/write; unknown notices/fields survive.
/// Like master, malformed notice JSON costs one extra notice and is repaired by
/// the next dismissal. I/O errors refuse the write and are reported to the user.
pub(crate) fn set_notice_at(
    dir: &std::path::Path,
    graph: &GraphKey,
    notice: &str,
    value: bool,
) -> Result<(), String> {
    let path = notices_path(dir, graph);
    tine_files::atomic_file::atomic_update(&path, &NOTICES_LOCK, |text| {
        let mut json = parse_notices(text);
        let mut keys = json["dismissed"].as_array().cloned().unwrap_or_default();
        keys.retain(|key| key.as_str().is_some_and(|key| key != notice));
        if value {
            keys.push(serde_json::json!(notice));
        }
        json["dismissed"] = serde_json::json!(keys);
        serde_json::to_string(&json).map_err(std::io::Error::other)
    })
    .map_err(|error| error.to_string())
}

fn set_crossing_notice_at(
    dir: &std::path::Path,
    graph: &GraphKey,
    value: bool,
) -> Result<(), String> {
    set_notice_at(dir, graph, "query-crossing", value)
}

#[tine_interface::command]
pub(crate) async fn set_app_bool(
    key: String,
    value: bool,
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<(), String> {
    if key == file_prefs::QUERYCROSSINGNOTICEDISMISSED.key() {
        let slot = slot_for_context(&state)?;
        let dir = app
            .path()
            .app_data_dir()
            .map_err(|error| error.to_string())?;
        return crate::state::off_ui(move || set_crossing_notice_at(&dir, &slot.key, value)).await;
    }
    crate::state::off_ui(move || {
        update_settings(&app, |json| {
            json[&key] = serde_json::Value::Bool(value);
        })
    })
    .await
}

/// Generic device-local STRING preference (tine-settings.json) — the string twin of
/// `get_app_bool`. Used for the asset-filename format template (a personal naming
/// preference, read once at startup and applied in the frontend tokenizer).
#[tine_interface::command]
pub(crate) fn get_app_string(key: String, default: String, app: tauri::AppHandle) -> String {
    device_string(&app, FilePref { key: &key, default })
}

pub(crate) fn device_string(
    app: &tauri::AppHandle,
    pref: FilePref<impl Into<String>, &str>,
) -> String {
    settings_path(app)
        .and_then(|p| read_settings_value_at(&p))
        .and_then(|v| v.get(pref.key).and_then(|x| x.as_str().map(str::to_owned)))
        .unwrap_or_else(|| pref.default.into())
}

#[tine_interface::command]
pub(crate) async fn set_app_string(
    key: String,
    value: Option<String>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    crate::state::off_ui(move || {
        update_settings(&app, |json| match &value {
            Some(value) => json[&key] = serde_json::Value::String(value.clone()),
            None => {
                json.as_object_mut().expect("settings object").remove(&key);
            }
        })
    })
    .await
}

/// Path to the persisted UI session (open tabs / active tab / zoom). This is
/// app-level window state, not graph content, so it lives next to the settings
/// file in the app-data dir. The backend owns atomic structured persistence and
/// makes it independent of a particular WebView's localStorage namespace.
fn legacy_session_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("tine-session.json"))
}

/// One of the graph's files under `sessions`: its session, or its workspaces.
fn session_path(app: &tauri::AppHandle, graph: &GraphKey, suffix: &str) -> Option<PathBuf> {
    let sessions = app.path().app_data_dir().ok()?.join("sessions");
    Some(sessions.join(format!("{}{suffix}", graph.id())))
}

fn blank_session_json() -> serde_json::Value {
    serde_json::json!({
        "tabs": [{
            "history": [{ "kind": "journals" }],
            "pos": 0,
            "pinned": false
        }],
        "activeIndex": 0
    })
}

fn migrated_workspaces_json(session: Option<&str>) -> String {
    let blob = session
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
        .unwrap_or_else(blank_session_json);
    serde_json::to_string(&serde_json::json!({
        "version": 1,
        "activeId": "default",
        "workspaces": [{ "id": "default", "name": "", "blob": blob }]
    }))
    .expect("workspace migration JSON is serializable")
}

fn validate_workspaces_json(data: &str) -> Result<(), String> {
    let value: serde_json::Value = serde_json::from_str(data).map_err(|e| e.to_string())?;
    if value.get("version").and_then(serde_json::Value::as_u64) != Some(1) {
        return Err("workspace registry version must be 1".into());
    }
    let active = value
        .get("activeId")
        .and_then(serde_json::Value::as_str)
        .filter(|id| !id.is_empty())
        .ok_or("workspace registry requires an activeId")?;
    let entries = value
        .get("workspaces")
        .and_then(serde_json::Value::as_array)
        .filter(|entries| !entries.is_empty())
        .ok_or("workspace registry requires at least one workspace")?;
    if !entries.iter().any(|entry| {
        entry.get("id").and_then(serde_json::Value::as_str) == Some(active)
            && entry
                .get("name")
                .and_then(serde_json::Value::as_str)
                .is_some()
            && entry.get("blob").is_some_and(serde_json::Value::is_object)
    }) {
        return Err("active workspace is missing or invalid".into());
    }
    Ok(())
}

static WORKSPACES_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Publication is visible after rename even when the following directory sync fails.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub(crate) enum WorkspaceSaveOutcome {
    Durable,
    PublishedUnsynced,
}

fn publish_json(
    path: &std::path::Path,
    data: &str,
    sync: impl FnOnce(&std::path::Path) -> std::io::Result<()>,
) -> Result<WorkspaceSaveOutcome, String> {
    use tine_files::atomic_file::{Mode, PreparedWrite, Source, TempTag};
    let parent = path.parent().ok_or("JSON file has no parent")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    PreparedWrite::prepare(
        path,
        Source::Bytes(data.as_bytes()),
        Mode::Default,
        TempTag::Replace,
    )
    .and_then(|write| write.publish(false))
    .map_err(|e| e.to_string())?;
    Ok(if sync(parent).is_ok() {
        WorkspaceSaveOutcome::Durable
    } else {
        WorkspaceSaveOutcome::PublishedUnsynced
    })
}

fn atomic_write_workspaces(
    path: &std::path::Path,
    data: &str,
) -> Result<WorkspaceSaveOutcome, String> {
    publish_json(
        path,
        data,
        tine_files::directory_durability::sync_directory_entry,
    )
}

fn load_workspaces_at(path: &std::path::Path, session: &std::path::Path) -> Result<String, String> {
    let _guard = WORKSPACES_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match read_app_text(path) {
        Ok(data) => {
            validate_workspaces_json(&data)?;
            Ok(data)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let legacy = read_optional_session(session).map_err(|error| error.to_string())?;
            let data = migrated_workspaces_json(legacy.as_deref());
            atomic_write_workspaces(path, &data)?;
            Ok(data)
        }
        Err(error) => Err(error.to_string()),
    }
}

fn save_workspaces_at(path: &std::path::Path, data: &str) -> Result<WorkspaceSaveOutcome, String> {
    validate_workspaces_json(data)?;
    let _guard = WORKSPACES_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    atomic_write_workspaces(path, data)
}

pub(crate) fn load_workspaces(
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<String, String> {
    let slot = slot_for_context(&state)?;
    let session = session_path(&app, &slot.key, ".json").ok_or("no app-data dir")?;
    let path = session_path(&app, &slot.key, "-workspaces.json").ok_or("no app-data dir")?;
    load_workspaces_at(&path, &session)
}

pub(crate) async fn save_workspaces(
    data: String,
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<WorkspaceSaveOutcome, String> {
    let slot = slot_for_context(&state)?;
    let path = session_path(&app, &slot.key, "-workspaces.json").ok_or("no app-data dir")?;
    crate::state::off_ui(move || save_workspaces_at(&path, &data)).await
}

// A missing session is fresh state; a disk/permission failure must not publish
// a blank workspace over state that still exists. Shared by restore and migration.
fn read_optional_session(path: &std::path::Path) -> std::io::Result<Option<String>> {
    match read_app_text(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn session_present(path: &std::path::Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}

static SESSION_MIGRATION_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[tine_interface::command]
pub(crate) fn load_session(
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<Option<String>, String> {
    let slot = slot_for_context(&state)?;
    let path = session_path(&app, &slot.key, ".json").ok_or("no app-data dir")?;
    if !session_present(&path)? {
        let _migration = SESSION_MIGRATION_LOCK.lock().unwrap();
        if !session_present(&path)? {
            if let Some(legacy) = legacy_session_path(&app) {
                if !session_present(&legacy)? {
                    return Ok(None);
                }
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                std::fs::rename(legacy, &path).map_err(|e| e.to_string())?;
            }
        }
    }
    read_optional_session(&path).map_err(|error| error.to_string())
}

/// Durably replace the bound graph's app-data session JSON with unvalidated
/// `data`: unique temp, file fsync, rename, then directory fsync. No bound graph
/// or any I/O failure returns an error. A post-rename directory-sync error is
/// also returned although the new file is already visible; its power-loss
/// durability is uncertain. O(data bytes) and two syncs, so the write runs on
/// the blocking pool and the command future awaits it: this command fires after
/// every navigation (debounced 150 ms) and the syncs took 2-3 s on a slow
/// Windows disk, which as a synchronous command froze the main thread (GH #623,
/// I-21). The durability contract is unchanged: the promise resolves only
/// after both syncs (or reports the failure).
#[tine_interface::command]
pub(crate) async fn save_session(
    data: String,
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<(), String> {
    let slot = slot_for_context(&state)?;
    let path = session_path(&app, &slot.key, ".json").ok_or("no app-data dir")?;
    // Taken before the first await, in invocation order.
    let ticket = SESSION_TICKET.fetch_add(1, Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        ordered_session_write(&path, ticket, || atomic_write_session(&path, &data))
    })
    .await
    .map_err(|error| error.to_string())?
}

static SESSION_TICKET: AtomicU64 = AtomicU64::new(1);
type SessionGate = Arc<Mutex<u64>>;
static SESSION_GATES: OnceLock<Mutex<HashMap<PathBuf, SessionGate>>> = OnceLock::new();

/// Run `write` for one session file one writer at a time, and never let an
/// older invocation overwrite a newer one that already published. The
/// synchronous command was ordered by the main thread; two blocking-pool jobs
/// are not, so an older save that lost the race to the lock reports success
/// without writing (the newer bytes it would have replaced are already on
/// disk, or the newer job reports its own failure).
fn ordered_session_write(
    path: &std::path::Path,
    ticket: u64,
    write: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let gate = SESSION_GATES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .entry(path.to_owned())
        .or_default()
        .clone();
    let mut newest = gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if ticket < *newest {
        return Ok(());
    }
    let outcome = write();
    // A published-but-unsynced outcome is an error here yet the file is the
    // newest bytes; an older ticket must still not replace it.
    *newest = ticket;
    outcome
}

fn atomic_write_session(path: &std::path::Path, data: &str) -> Result<(), String> {
    atomic_write_session_with_sync(
        path,
        data,
        tine_files::directory_durability::sync_directory_entry,
    )
}

fn atomic_write_session_with_sync(
    path: &std::path::Path,
    data: &str,
    sync: impl FnOnce(&std::path::Path) -> std::io::Result<()>,
) -> Result<(), String> {
    match publish_json(path, data, sync)? {
        WorkspaceSaveOutcome::Durable => Ok(()),
        WorkspaceSaveOutcome::PublishedUnsynced => {
            Err("session directory sync failed after publication".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The id comes while the graph is open (Git made or pulled it), and the folder
    /// is renamed before the next open.
    #[test]
    fn an_id_that_comes_after_the_open_is_known_at_the_next_one() {
        let dir = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(dir.path()).unwrap();
        let (old, new) = (base.join("a"), base.join("b"));
        std::fs::create_dir_all(old.join("logseq")).unwrap();
        let settings = || read_settings_value_at(&settings_path_in(&base)).unwrap();
        let folder = Folder::read(&old);
        let (key, _) = folder.graph(&serde_json::Value::Null);
        update_settings_at(&settings_path_in(&base), |json| {
            arrive(json, &folder, &folder)
        })
        .unwrap();
        let id = "11111111-1111-4111-8111-111111111111\n";
        std::fs::write(old.join("logseq/tine-graph-id"), id).unwrap();
        identified_at(&base, &old, &key).unwrap();
        std::fs::rename(&old, &new).unwrap();
        assert_eq!(
            Folder::read(&new).graph(&settings()),
            (key.clone(), Some(old.clone()))
        );

        // Once the graph is elsewhere, a late word from its old folder changes nothing.
        update_settings_at(&settings_path_in(&base), |json| {
            arrive(json, &Folder::read(&new), &Folder::read(&new));
        })
        .unwrap();
        let before = settings();
        std::fs::create_dir_all(old.join("logseq")).unwrap();
        std::fs::write(old.join("logseq/tine-graph-id"), id).unwrap();
        identified_at(&base, &old, &key).unwrap();
        assert_eq!(settings(), before);
    }

    /// GH #1042: a script saved the settings with a UTF-8 byte-order mark.
    /// Readers see the user's values, and a write keeps every other key.
    #[test]
    fn a_byte_order_mark_is_not_settings_content() {
        let temp = tempfile::tempdir().unwrap();
        let path = settings_path_in(temp.path());
        std::fs::write(
            &path,
            "\u{feff}{\"smooth_scroll\":true,\"comment_author_name\":\"Ann\",\"backup_keep\":3}\n",
        )
        .unwrap();
        assert_eq!(
            read_settings_value_at(&path).unwrap()["comment_author_name"],
            "Ann"
        );
        assert!(app_bool_at(&path, "smooth_scroll", false));
        update_settings_at(&path, |json| json["capture_enter_files"] = true.into()).unwrap();
        let written = read_settings_value_at(&path).unwrap();
        assert_eq!(written["smooth_scroll"], true);
        assert_eq!(written["backup_keep"], 3);
        assert_eq!(written["capture_enter_files"], true);
    }

    #[test]
    fn an_older_session_save_never_replaces_a_newer_one() {
        let path = std::path::Path::new("/ordered/session-a");
        let written = std::cell::RefCell::new(Vec::new());
        let save = |ticket: u64, bytes: &'static str| {
            ordered_session_write(path, ticket, || {
                written.borrow_mut().push(bytes);
                Ok(())
            })
        };
        save(10, "newer").unwrap();
        save(9, "older").unwrap();
        save(11, "newest").unwrap();
        assert_eq!(*written.borrow(), ["newer", "newest"]);
        // Another file has its own order.
        ordered_session_write(std::path::Path::new("/ordered/session-b"), 1, || {
            written.borrow_mut().push("other");
            Ok(())
        })
        .unwrap();
        assert_eq!(written.borrow().last(), Some(&"other"));
    }

    #[test]
    fn master_notice_read_is_graph_keyed_and_rollback_preserves_all_bytes() {
        let temp = tempfile::tempdir().unwrap();
        let root = &crate::state::first_key(std::path::Path::new("/one/graph"));
        let path = temp
            .path()
            .join("sessions/graph-48ae07d7fc3ef989-notices.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let master_bytes = br#"{ "dismissed": ["query-crossing", "future-notice"], "future": 1 }"#;
        std::fs::write(&path, master_bytes).unwrap();
        assert!(master_crossing_notice_dismissed(temp.path(), root));
        assert!(!master_crossing_notice_dismissed(
            temp.path(),
            &crate::state::first_key(std::path::Path::new("/two/graph"))
        ));
        assert_eq!(std::fs::read(&path).unwrap(), master_bytes);
        let rollback: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(rollback["dismissed"][0], "query-crossing");
        std::fs::write(&path, b"{torn").unwrap();
        assert!(!master_crossing_notice_dismissed(temp.path(), root));
        assert_eq!(std::fs::read(&path).unwrap(), b"{torn");
    }

    #[test]
    fn a_second_notice_is_independent_of_the_crossing_notice() {
        let temp = tempfile::tempdir().unwrap();
        let graph = &crate::state::first_key(std::path::Path::new("/one/graph"));
        let other = &crate::state::first_key(std::path::Path::new("/two/graph"));
        set_crossing_notice_at(temp.path(), graph, true).unwrap();
        assert!(!notice_dismissed(
            temp.path(),
            graph,
            "windows-defender-hint"
        ));
        set_notice_at(temp.path(), graph, "windows-defender-hint", true).unwrap();
        assert!(notice_dismissed(
            temp.path(),
            graph,
            "windows-defender-hint"
        ));
        // Dismissing one notice never un-dismisses or hides the other, and
        // the dismissal is keyed by graph.
        assert!(master_crossing_notice_dismissed(temp.path(), graph));
        assert!(!notice_dismissed(
            temp.path(),
            other,
            "windows-defender-hint"
        ));
        set_notice_at(temp.path(), graph, "windows-defender-hint", false).unwrap();
        assert!(!notice_dismissed(
            temp.path(),
            graph,
            "windows-defender-hint"
        ));
        assert!(master_crossing_notice_dismissed(temp.path(), graph));
    }

    #[test]
    fn graph_notice_dismissals_roundtrip_without_touching_graph_or_device_settings() {
        let temp = tempfile::tempdir().unwrap();
        let graph = temp.path().join("graph");
        std::fs::create_dir(&graph).unwrap();
        let page = graph.join("page.md");
        std::fs::write(&page, b"- unchanged\r\n").unwrap();
        let settings = temp.path().join("tine-settings.json");
        std::fs::write(&settings, br#"{"queryCrossingNoticeDismissed":true}"#).unwrap();
        let other = crate::state::first_key(&temp.path().join("other"));
        let graph = crate::state::first_key(&graph);
        let path = notices_path(temp.path(), &graph);
        set_crossing_notice_at(temp.path(), &graph, true).unwrap();
        assert!(master_crossing_notice_dismissed(temp.path(), &graph));
        assert!(!master_crossing_notice_dismissed(temp.path(), &other));
        // Master consumes this exact payload and filename on rollback.
        assert_eq!(
            load_notices_at(&path),
            serde_json::json!({"dismissed":["query-crossing"]})
        );
        std::fs::write(&path, br#"{"dismissed":["future-notice"],"future":1}"#).unwrap();
        set_crossing_notice_at(temp.path(), &graph, true).unwrap();
        assert_eq!(
            load_notices_at(&path)["dismissed"],
            serde_json::json!(["future-notice", "query-crossing"])
        );
        assert_eq!(load_notices_at(&path)["future"], 1);
        set_crossing_notice_at(temp.path(), &graph, false).unwrap();
        assert!(!master_crossing_notice_dismissed(temp.path(), &graph));
        assert_eq!(
            load_notices_at(&path)["dismissed"],
            serde_json::json!(["future-notice"])
        );
        std::fs::write(&path, b"{torn").unwrap();
        set_crossing_notice_at(temp.path(), &graph, true).unwrap();
        assert!(master_crossing_notice_dismissed(temp.path(), &graph));
        assert_eq!(std::fs::read(page).unwrap(), b"- unchanged\r\n");
        assert_eq!(
            std::fs::read(settings).unwrap(),
            br#"{"queryCrossingNoticeDismissed":true}"#
        );
    }

    #[test]
    fn session_save_syncs_published_file_and_directory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sessions").join("session.json");
        atomic_write_session_with_sync(&path, "new tabs", |parent| {
            assert_eq!(parent, path.parent().unwrap());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "new tabs");
            Ok(())
        })
        .unwrap();
        let error = atomic_write_session_with_sync(&path, "newer tabs", |_| {
            Err(std::io::Error::other("directory sync failed"))
        })
        .unwrap_err();
        assert!(error.contains("directory sync failed"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "newer tabs");
    }

    #[test]
    fn workspace_sync_failure_after_rename_reports_publication_and_allows_next_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workspaces.json");
        let first =
            r#"{"version":1,"activeId":"a","workspaces":[{"id":"a","name":"First","blob":{}}]}"#;
        let outcome = publish_json(&path, first, |_| {
            Err(std::io::Error::other("injected directory sync I/O failure"))
        })
        .unwrap();
        assert_eq!(outcome, WorkspaceSaveOutcome::PublishedUnsynced);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), first);
        let second = r#"{"version":1,"activeId":"a","workspaces":[{"id":"a","name":"First","blob":{}},{"id":"b","name":"Second","blob":{}}]}"#;
        assert_eq!(
            save_workspaces_at(&path, second).unwrap(),
            WorkspaceSaveOutcome::Durable
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), second);
    }

    #[test]
    fn known_graphs_are_deduplicated_mru_and_removable() {
        let mut json = serde_json::json!({});
        remember_graph_json(&mut json, "/graphs/alpha");
        remember_graph_json(&mut json, "/other/beta");
        remember_graph_json(&mut json, "/graphs/alpha");
        assert_eq!(
            parse_known_graphs(&json),
            vec![
                KnownGraph {
                    path: "/graphs/alpha".into(),
                    name: "alpha".into()
                },
                KnownGraph {
                    path: "/other/beta".into(),
                    name: "beta".into()
                },
            ]
        );
        assert_eq!(json["last_graph_path"], "/graphs/alpha");
        forget_graph_json(&mut json, "/graphs/alpha");
        assert_eq!(parse_known_graphs(&json).len(), 1);
        assert_eq!(json["last_graph_path"], "/graphs/alpha");
    }

    #[test]
    fn stored_verbatim_graph_identity_is_preserved_in_display_replies() {
        let root = r"\\?\C:\notes";
        let mut json = serde_json::json!({});
        remember_graph_json(&mut json, root);
        let graph = parse_known_graphs(&json).remove(0);
        let reply = DisplayKnownGraph::from(graph);
        assert_eq!(reply.path, root);
        assert_eq!(reply.display_path, r"C:\notes");
        assert_eq!(json["last_graph_path"], root);
        assert_eq!(json["known_graphs"][0]["path"], root);
        assert!(json["known_graphs"][0].get("display_path").is_none());
        forget_graph_json(&mut json, root);
        assert!(parse_known_graphs(&json).is_empty());
    }

    #[test]
    fn session_ids_separate_same_named_graphs() {
        let id = |root| crate::state::first_key(std::path::Path::new(root)).id();
        assert_ne!(id("/one/graph"), id("/two/graph"));
    }

    #[test]
    fn workspace_migration_preserves_the_session_and_is_idempotent() {
        let temp = tempfile::tempdir().unwrap();
        let session = temp.path().join("graph.json");
        let registry = temp.path().join("graph-workspaces.json");
        let prior = r#"{"tabs":[{"history":[{"kind":"page","name":"Prior","pageKind":"page"}],"pos":0,"pinned":true}],"activeIndex":0}"#;
        std::fs::write(&session, prior).unwrap();

        let first = load_workspaces_at(&registry, &session).unwrap();
        let first_value: serde_json::Value = serde_json::from_str(&first).unwrap();
        assert_eq!(first_value["activeId"], "default");
        assert_eq!(first_value["workspaces"][0]["name"], "");
        assert_eq!(
            first_value["workspaces"][0]["blob"],
            serde_json::from_str::<serde_json::Value>(prior).unwrap()
        );
        assert_eq!(std::fs::read_to_string(&session).unwrap(), prior);

        let bytes = std::fs::read(&registry).unwrap();
        let modified = std::fs::metadata(&registry).unwrap().modified().unwrap();
        let second = load_workspaces_at(&registry, &session).unwrap();
        assert_eq!(second, first);
        assert_eq!(std::fs::read(&registry).unwrap(), bytes);
        assert_eq!(
            std::fs::metadata(&registry).unwrap().modified().unwrap(),
            modified
        );
        assert_eq!(std::fs::read_to_string(&session).unwrap(), prior);
    }

    #[test]
    fn workspace_registry_full_cycle_keeps_graph_page_bytes_and_mtime_identical() {
        let temp = tempfile::tempdir().unwrap();
        let graph = temp.path().join("tine-test");
        let pages = graph.join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        let page = pages.join("byte-identical.md");
        std::fs::write(&page, "- original graph bytes\n").unwrap();
        let before_bytes = std::fs::read(&page).unwrap();
        let before_modified = std::fs::metadata(&page).unwrap().modified().unwrap();

        let registry = temp
            .path()
            .join("app-data/sessions/tine-test-workspaces.json");
        let states = [
            serde_json::json!({"version":1,"activeId":"one","workspaces":[{"id":"one","name":"One","blob":blank_session_json()}]}),
            serde_json::json!({"version":1,"activeId":"two","workspaces":[{"id":"one","name":"One","blob":blank_session_json()},{"id":"two","name":"Two","blob":blank_session_json()}]}),
            serde_json::json!({"version":1,"activeId":"one","workspaces":[{"id":"one","name":"Renamed","blob":blank_session_json()},{"id":"two","name":"Two","blob":blank_session_json()}]}),
            serde_json::json!({"version":1,"activeId":"one","workspaces":[{"id":"one","name":"Renamed","blob":blank_session_json()}]}),
        ];
        for state in states {
            save_workspaces_at(&registry, &state.to_string()).unwrap();
            assert_eq!(std::fs::read(&page).unwrap(), before_bytes);
            assert_eq!(
                std::fs::metadata(&page).unwrap().modified().unwrap(),
                before_modified
            );
        }
    }

    #[test]
    fn external_asset_approvals_are_device_local_and_target_specific() {
        let mut json = serde_json::json!({ "unrelated": true });
        let [a, b] = ["/graphs/a", "/graphs/b"].map(|p| crate::state::first_key(p.as_ref()));
        remember_external_assets_approval_json(&mut json, &a, "/media/one");
        remember_external_assets_approval_json(&mut json, &b, "/media/two");
        remember_external_assets_approval_json(&mut json, &a, "/media/retargeted");

        let approvals = external_assets_approvals(&json);
        assert_eq!(approvals["/graphs/a"], "/media/retargeted");
        assert_eq!(approvals["/graphs/b"], "/media/two");
        assert_eq!(json["unrelated"], true);
    }

    #[test]
    fn capture_learns_only_an_absent_choice() {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_path_in(dir.path());
        update_settings_at(&path, learn_capture).unwrap();
        let key = file_prefs::KEEP_CAPTURE_READY.key();
        assert_eq!(read_settings_value_at(&path).unwrap()[key], "on");
        update_settings_at(&path, |j| j[key] = "off".into()).unwrap();
        update_settings_at(&path, learn_capture).unwrap();
        assert_eq!(read_settings_value_at(&path).unwrap()[key], "off");
    }

    #[test]
    fn update_settings_refuses_an_unparseable_file_and_leaves_it_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tine-settings.json");
        let broken = r#"{"known_graphs":[{"path":"/g","name":"g"}],"plugin_states":{"p":"#;
        std::fs::write(&path, broken).unwrap();
        let error = update_settings_at(&path, |json| {
            remember_graph_json(json, "/graphs/new");
        })
        .unwrap_err();
        assert!(error.contains("tine-settings.json"), "{error}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
    }

    #[test]
    fn an_oversize_session_is_an_error_not_a_blank_workspace() {
        // I-22: the session read is bounded; a damaged huge file is reported
        // like any unreadable session, never loaded whole and never "missing".
        let dir = tempfile::tempdir().unwrap();
        let session = dir.path().join("session.json");
        std::fs::File::create(&session)
            .unwrap()
            .set_len(33 * 1024 * 1024)
            .unwrap();
        let error = read_optional_session(&session).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert!(read_optional_session(&dir.path().join("none"))
            .unwrap()
            .is_none());
    }

    #[test]
    fn update_settings_refuses_a_non_object_root_without_panicking() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tine-settings.json");
        for root in ["[1,2]", "42", "\"text\"", "null"] {
            std::fs::write(&path, root).unwrap();
            let outcome = std::panic::catch_unwind(|| {
                update_settings_at(&path, |json| {
                    json["capture_enter_files"] = serde_json::Value::Bool(true);
                })
            });
            let result = outcome.expect("a non-object root must never panic the writer");
            assert!(result.is_err(), "{root}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), root);
        }
    }

    #[test]
    fn update_settings_carries_unknown_keys_and_starts_fresh_when_absent_or_blank() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("tine-settings.json");
        update_settings_at(&path, |json| json["a"] = serde_json::json!(1)).unwrap();
        assert_eq!(read_json(&path)["a"], 1);
        std::fs::write(&path, r#"{"future_key":{"nested":[1,2]},"a":1}"#).unwrap();
        update_settings_at(&path, |json| json["b"] = serde_json::json!(2)).unwrap();
        let after = read_json(&path);
        assert_eq!(after["future_key"], serde_json::json!({"nested":[1,2]}));
        assert_eq!(
            (after["a"].clone(), after["b"].clone()),
            (1.into(), 2.into())
        );
        std::fs::write(&path, "  \n").unwrap();
        update_settings_at(&path, |json| json["c"] = serde_json::json!(3)).unwrap();
        assert_eq!(read_json(&path)["c"], 3);
    }

    fn read_json(path: &std::path::Path) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn app_bool_reader_preserves_defaults_for_missing_or_invalid_settings() {
        let root = std::env::temp_dir().join(format!(
            "tine-settings-bool-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("settings.json");

        assert!(app_bool_at(&path, "frame", true));
        std::fs::write(&path, "not json").unwrap();
        assert!(!app_bool_at(&path, "frame", false));
        std::fs::write(&path, r#"{"frame":true,"other":false}"#).unwrap();
        assert!(app_bool_at(&path, "frame", false));
        assert!(app_bool_at(&path, "missing", true));

        let _ = std::fs::remove_dir_all(root);
    }
}

/// Apply one change to the favorites config.edn lists and return that list
/// ([`tine_ops::config::FavoritesChange::apply`]).
#[tine_interface::command]
pub(crate) async fn change_favorites(
    change: tine_ops::config::FavoritesChange,
    state: GraphContext<'_>,
) -> Result<Vec<String>, String> {
    let slot = slot_for_context(&state)?;
    crate::state::off_ui(move || {
        tine_ops::config::FavoritesChange::apply(&change, &slot.store).map_err(|e| e.to_string())
    })
    .await
}

/// Persist or clear the graph home page through the guarded config transaction.
/// Cost follows config.edn bytes; malformed map and I/O errors are returned.
#[tine_interface::command]
pub(crate) async fn set_default_home(
    name: Option<String>,
    state: GraphContext<'_>,
) -> Result<(), String> {
    let slot = slot_for_context(&state)?;
    crate::state::off_ui(move || {
        tine_ops::config::set_default_home_page(&slot.store, name.as_deref())
            .map_err(|error| error.to_string())
    })
    .await
}

#[cfg(test)]
mod fail_read_tests {
    use super::*;
    #[test]
    fn fail_read_legacy_session_refuses_blank_workspace_publication() {
        let temp = tempfile::tempdir().unwrap();
        let session = temp.path().join("session.json");
        assert!(read_optional_session(&session).unwrap().is_none());
        std::fs::create_dir(&session).unwrap();
        assert!(read_optional_session(&session).is_err());
        let registry = temp.path().join("workspaces.json");
        assert!(load_workspaces_at(&registry, &session).is_err());
        assert!(
            !registry.exists(),
            "I-2: read failure cannot publish an empty registry"
        );
    }
}

//! Typed text that is in no page yet: a capture or custom CSS that waits for its
//! button. It waits here, in the app folder, never in the graph.
//!
//! Layout: `<app data>/kept-text/<graph id>/<name>.json`, one file per stretch of
//! typing. The graph id is the register's lasting name
//! ([`GraphKey::id`]), so the texts follow a graph that moves; `device` holds
//! those of no graph (Quick Capture, the CSS for every graph). The file's name is
//! the text's only name, so a copy under another name is a text of its own.
//!
//! **Which state of a text.** Every change of the text or of its place gets a new
//! `rev` from the window that made it. Only [`write`] and [`remove`] decide whether
//! a file still holds what a window has seen, and they compare that and nothing else.
//!
//! What an entry belongs to (`place`) is the window's to read; this store never
//! looks inside. It works without a page host, so a stuck disk step of the graph
//! does not hold it.
//!
//! **Failure.** Writes are atomic: a write cut short leaves the older text. A file
//! of another version is listed with its text and no place, and never written
//! again. One whose text cannot be read is named in every listing and never touched.
//!
//! **Cost.** A write or a removal reads and replaces one small file. A listing
//! reads the graph's own waiting texts.

#![deny(unused_must_use)]

use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Manager;
use tine_files::atomic_file::{atomic_write_private, TempTag};
use tine_files::directory_durability::sync_private_directory;
use tine_files::file_lock::lock_exclusive_until;
use tine_files::regular_file::read_bounded;
use tine_owner::register::GraphKey;

use crate::settings;
use crate::share_inbox::{older_than, STALE_TMP};

const FOLDER: &str = "kept-text";
const DEVICE: &str = "device";
const VERSION: u32 = 1;
const FROM_SETTINGS: &str = "css-from-settings-";
/// More than anybody types. A larger text is refused, and so counts as unsaved.
const MAX_BYTES: u64 = 32 * 1024 * 1024;

/// One text that waits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct KeptText {
    /// The name of its file.
    id: String,
    /// This state of it: another one after every change of `text` or `place`.
    rev: String,
    /// What it belongs to, in the window's own words; null when another version of
    /// Tine wrote the file.
    #[cfg_attr(test, ts(type = "unknown"))]
    place: serde_json::Value,
    text: String,
    /// When it was typed, in ms since 1970.
    #[cfg_attr(test, ts(type = "number"))]
    at: i64,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    rev: String,
    place: serde_json::Value,
    text: String,
    at: i64,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct KeptTexts {
    texts: Vec<KeptText>,
    /// The files that are there and whose text cannot be read.
    unreadable: Vec<String>,
}

/// `step`, a comparison and the write or removal it allows, without another step of any
/// window or process in between.
fn in_turn<T>(folder: &Path, step: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let store = folder.parent().expect("a folder of the store");
    let lock = store.with_extension("lock");
    let deadline = Instant::now() + Duration::from_secs(5);
    let held = lock_exclusive_until(&lock, deadline).map_err(|error| shown(&lock, error))?;
    let _held = held.ok_or_else(|| shown(&lock, "held by another Tine"))?;
    step()
}

fn shown(path: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", path.display())
}

fn folder(data: &Path, graph: Option<&GraphKey>) -> PathBuf {
    let name = graph.map_or_else(|| DEVICE.to_owned(), GraphKey::id);
    data.join(FOLDER).join(name)
}

fn file(folder: &Path, id: &str) -> Result<PathBuf, String> {
    // Scenario: a plugin in the WebView naming a file elsewhere.
    let mut parts = Path::new(id).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(name)), None) if name == id && !TempTag::Private.is_temp(id) => {
            Ok(folder.join(id))
        }
        _ => Err(format!("not the name of a kept text: {id:?}")),
    }
}

fn digest(bytes: &[u8]) -> String {
    format!("{:.16}", format!("{:x}", Sha256::digest(bytes)))
}

/// The text in `path`; `None` when there is no such file.
fn read(path: &Path) -> Result<Option<KeptText>, String> {
    let bytes = match read_bounded(path, MAX_BYTES) {
        Ok(bytes) => bytes.ok_or_else(|| shown(path, "too large"))?,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(shown(path, error)),
    };
    parse(path, &bytes).map(Some)
}

/// The text in the file `path`, which holds `bytes`.
fn parse(path: &Path, bytes: &[u8]) -> Result<KeptText, String> {
    let name = path.file_name().and_then(|name| name.to_str());
    let id = name
        .ok_or_else(|| shown(path, "not a Unicode name"))?
        .into();
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|error| shown(path, error))?;
    let text = value["text"].as_str();
    let text = text.ok_or_else(|| shown(path, "holds no text"))?.to_owned();
    let at = value["at"].as_i64().unwrap_or(0);
    if value["version"] == VERSION {
        if let Ok(Stored { rev, place, .. }) = serde_json::from_value(value) {
            return Ok(KeptText {
                id,
                rev,
                place,
                text,
                at,
            });
        }
    }
    Ok(KeptText {
        id,
        // Whatever that version calls its states, other bytes are another one.
        rev: digest(bytes),
        place: serde_json::Value::Null,
        text,
        at,
    })
}

fn make(folder: &Path) -> Result<(), String> {
    if folder.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(folder).map_err(|error| shown(folder, error))?;
    for new in folder.ancestors().skip(1).take(2) {
        sync_private_directory(new).map_err(|error| shown(new, error))?;
    }
    Ok(())
}

fn put(path: &Path, kept: &KeptText) -> Result<(), String> {
    let stored = Stored {
        version: VERSION,
        rev: kept.rev.clone(),
        place: kept.place.clone(),
        text: kept.text.clone(),
        at: kept.at,
    };
    let bytes = serde_json::to_vec(&stored).map_err(|error| shown(path, error))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(shown(path, "too large"));
    }
    make(path.parent().expect("a file in the store's folder"))?;
    atomic_write_private(path, &bytes).map_err(|error| shown(path, error))
}

/// What [`write`] did. Whoever asked has to look: a text that is not here is still only theirs.
#[must_use]
#[derive(Debug, PartialEq)]
enum Written {
    Kept,
    /// The file holds another state, and nothing is written.
    Another,
}

/// Keep `kept`. `was`: the states that its window knows the file can hold, none for a
/// new text.
fn write(folder: &Path, kept: &KeptText, was: &[String]) -> Result<Written, String> {
    let path = file(folder, &kept.id)?;
    in_turn(folder, || {
        let other = match read(&path) {
            // This very state is a write that arrived, though it was answered with an error.
            Ok(Some(there)) => there.rev != kept.rev && !was.contains(&there.rev),
            Ok(None) => false,
            // What cannot be read any more is not written over either.
            Err(_) if !was.is_empty() => true,
            Err(error) => return Err(error),
        };
        if other {
            return Ok(Written::Another);
        }
        put(&path, kept).map(|()| Written::Kept)
    })
}

/// The text `id` was sent, saved or thrown away in one of the states `seen`. `false`:
/// the file holds another one by now, and it stays.
fn remove(folder: &Path, id: &str, seen: &[String]) -> Result<bool, String> {
    let path = file(folder, id)?;
    in_turn(folder, || {
        match read(&path)? {
            Some(there) if !seen.contains(&there.rev) => return Ok(false),
            Some(_) => std::fs::remove_file(&path).map_err(|error| shown(&path, error))?,
            None if !folder.is_dir() => return Ok(true),
            // Removed before, though perhaps not for good.
            None => {}
        }
        sync_private_directory(folder).map_err(|error| shown(folder, error))?;
        Ok(true)
    })
}

fn list(folder: &Path) -> Result<KeptTexts, String> {
    let mut found = KeptTexts::default();
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(found),
        Err(error) => return Err(shown(folder, error)),
    };
    for entry in entries {
        let path = entry.map_err(|error| shown(folder, error))?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if TempTag::Private.is_temp(&name) {
            if older_than(&path, STALE_TMP) {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        }
        match read(&path) {
            Ok(kept) => found.texts.extend(kept),
            Err(error) => {
                crate::debug::diag_private("kept-text-unreadable", &error);
                found.unreadable.push(path.display().to_string());
            }
        }
    }
    found
        .texts
        .sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
    Ok(found)
}

/// The draft of custom CSS that a Tine before this store left in the settings. It
/// leaves them only once it is here.
fn take_css_draft(data: &Path, graph: Option<&GraphKey>) -> Result<(), String> {
    #[derive(Deserialize)]
    struct Draft {
        text: String,
        saved: String,
        revision: Option<String>,
    }
    let key = graph.map_or_else(
        || "css_draft_global_v1".to_owned(),
        |graph| format!("css_draft_graph_v1:{}", graph.as_str()),
    );
    let settings_file = settings::settings_path_in(data);
    let settings =
        settings::read_settings_at(&settings_file).map_err(|error| shown(&settings_file, error))?;
    let Some(left) = settings.as_ref().and_then(|json| json[&key].as_str()) else {
        return Ok(());
    };
    if !left.is_empty() {
        let draft: Draft = serde_json::from_str(left)
            .map_err(|error| shown(&settings_file, format!("{key}: {error}")))?;
        // By its content: an older Tine, used again, can leave another one.
        let rev = digest(left.as_bytes());
        let place = serde_json::json!({ "kind": "css", "global": graph.is_none(), "saved": draft.saved, "revision": draft.revision });
        let text = draft.text;
        let kept = KeptText {
            id: format!("{FROM_SETTINGS}{rev}.json"),
            rev,
            place,
            text,
            at: 0,
        };
        if write(&folder(data, graph), &kept, &[])? == Written::Another {
            // This draft was here before and is edited since. It gets its place when that one ends.
            return Ok(());
        }
    }
    settings::update_settings_at(&settings_file, |json| {
        if json[&key] == left {
            json.as_object_mut().map(|json| json.remove(&key));
        }
    })
}

/// [`remove`], also for a draft that is still in the settings: it would come back.
fn drop_text(
    data: &Path,
    graph: Option<&GraphKey>,
    id: &str,
    seen: &[String],
) -> Result<bool, String> {
    if id.starts_with(FROM_SETTINGS) {
        take_css_draft(data, graph)?;
    }
    remove(&folder(data, graph), id, seen)
}

fn list_all(data: &Path, graph: Option<&GraphKey>) -> Result<KeptTexts, String> {
    let left = take_css_draft(data, graph);
    let mut found = list(&folder(data, graph))?;
    found.unreadable.extend(left.err());
    Ok(found)
}

/// The names of the graphs in `data` that texts wait for.
pub(crate) fn graphs_in(data: &Path) -> Vec<String> {
    let graphs = std::fs::read_dir(data.join(FOLDER)).into_iter().flatten();
    let waits = |graph: &std::fs::DirEntry| {
        std::fs::read_dir(graph.path()).is_ok_and(|mut texts| texts.next().is_some())
    };
    let graphs = graphs.flatten().filter(waits);
    graphs
        .filter_map(|graph| graph.file_name().into_string().ok())
        .collect()
}

/// One file that waits for a graph, read once: `text` is what `bytes` hold.
pub(crate) struct KeptFile {
    pub(crate) file: PathBuf,
    pub(crate) bytes: Vec<u8>,
    /// Its place, text and time; `None`: Tine cannot read it.
    pub(crate) text: Option<(serde_json::Value, String, i64)>,
}

/// Every file of the graph named `id`, for a graph that is not open: nothing changes.
pub(crate) fn files_of(data: &Path, id: &str) -> Result<Vec<KeptFile>, String> {
    let folder = data.join(FOLDER).join(id);
    let entries = match std::fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(vec![]),
        Err(error) => return Err(shown(&folder, error)),
    };
    let mut found = vec![];
    for entry in entries {
        let file = entry.map_err(|error| shown(&folder, error))?.path();
        let bytes = std::fs::read(&file).unwrap_or_default();
        let kept = parse(&file, &bytes).ok();
        let text = kept.map(|kept| (kept.place, kept.text, kept.at));
        found.push(KeptFile { file, bytes, text });
    }
    found.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(found)
}

/// Remove the files of the graph named `id` that `shown` says were shown, as they are now.
pub(crate) fn drop_files_of(
    data: &Path,
    id: &str,
    shown_file: impl Fn(&KeptFile) -> bool,
) -> Result<(), String> {
    let folder = data.join(FOLDER).join(id);
    if !folder.is_dir() {
        return Ok(());
    }
    in_turn(&folder, || {
        for kept in files_of(data, id)?
            .into_iter()
            .filter(|kept| shown_file(kept))
        {
            std::fs::remove_file(&kept.file).map_err(|error| shown(&kept.file, error))?;
        }
        sync_private_directory(&folder).map_err(|error| shown(&folder, error))
    })
}

/// Give the texts of the graph named `id` to `graph`. None replaces another: one that
/// cannot move, as when its name is taken, stays and is offered again.
pub(crate) fn hand_texts_to(data: &Path, id: &str, graph: &GraphKey) -> Result<(), String> {
    let (old, new) = (data.join(FOLDER).join(id), folder(data, Some(graph)));
    if !old.is_dir() {
        return Ok(());
    }
    in_turn(&new, || {
        make(&new)?;
        for text in std::fs::read_dir(&old).map_err(|error| shown(&old, error))? {
            let text = text.map_err(|error| shown(&old, error))?;
            let to = new.join(text.file_name());
            if let Err(error) = tine_files::no_replace::move_file_noreplace(&text.path(), &to) {
                crate::debug::diag_private("kept-text-not-moved", &shown(&text.path(), error));
            }
        }
        sync_private_directory(&new).map_err(|error| shown(&new, error))?;
        match std::fs::remove_dir(&old) {
            Err(error) if error.kind() != ErrorKind::DirectoryNotEmpty => Err(shown(&old, error)),
            _ => Ok(()),
        }
    })
}

/// Whether the app folder `data` holds a kept text. An error says yes.
pub(crate) fn any_in(data: &Path) -> bool {
    let holds = |folder: PathBuf| match std::fs::read_dir(folder) {
        Ok(mut entries) => entries.next().is_some(),
        Err(error) => error.kind() != ErrorKind::NotFound,
    };
    match std::fs::read_dir(data.join(FOLDER)) {
        Ok(mut graphs) => graphs.any(|graph| graph.map_or(true, |graph| holds(graph.path()))),
        Err(error) => error.kind() != ErrorKind::NotFound,
    }
}

/// The app folder, and the graph that has the key `graph` (none: a text of the device).
/// The text names its graph itself, so one written while the window changes graphs
/// stays with its own.
fn asked_for(
    app: &tauri::AppHandle,
    graph: Option<&str>,
) -> Result<(PathBuf, Option<GraphKey>), String> {
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let Some(named) = graph else {
        return Ok((data, None));
    };
    let state = app.state::<crate::state::AppState>();
    let open = state.graphs.read().unwrap().entries();
    let mut open = open.into_iter().map(|(_, slot)| slot.key.clone());
    if let Some(key) = open.find(|key| key.as_str() == named) {
        return Ok((data, Some(key)));
    }
    let settings = settings::read_register(app)?;
    let known = GraphKey::whose(&settings, &[], |key| key.as_str() == named);
    // Scenario: a plugin in the WebView naming a graph that never was.
    let (_, known) = known.ok_or_else(|| format!("{named} is not a known graph"))?;
    Ok((data, Some(known.key())))
}

#[tine_interface::command]
pub(crate) async fn kept_texts(
    graph: Option<String>,
    app: tauri::AppHandle,
) -> Result<KeptTexts, String> {
    crate::state::off_ui(move || {
        let (data, graph) = asked_for(&app, graph.as_deref())?;
        list_all(&data, graph.as_ref())
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn keep_text(
    graph: Option<String>,
    kept: KeptText,
    was: Vec<String>,
    app: tauri::AppHandle,
) -> Result<bool, String> {
    crate::state::off_ui(move || {
        let (data, graph) = asked_for(&app, graph.as_deref())?;
        write(&folder(&data, graph.as_ref()), &kept, &was).map(|done| done == Written::Kept)
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn drop_kept_text(
    graph: Option<String>,
    id: String,
    seen: Vec<String>,
    app: tauri::AppHandle,
) -> Result<bool, String> {
    crate::state::off_ui(move || {
        let (data, graph) = asked_for(&app, graph.as_deref())?;
        drop_text(&data, graph.as_ref(), &id, &seen)
    })
    .await
}

#[cfg(test)]
#[path = "kept_text_tests.rs"]
mod tests;

//! Moving the open graph to another folder: out of the storage Android deletes
//! with the app.
//!
//! The page host is stopped with everything saved, the folder is copied into a
//! hidden sibling of the target and read back, and only then takes the target's
//! name. One settings write then makes the copy the graph; the device state kept
//! by graph root follows it and the window opens it. The old folder is never
//! written, and removed only by [`delete_old_graph_copy`].
//!
//! A kill leaves a record of the move in the settings, read when either folder
//! opens next ([`resume`]): before the settings write the old folder is still
//! the graph and the partial copy is removed; after it the new one is, and the
//! device state finishes following.

use crate::graph::LoadGraphResult;
use crate::state::{AppState, GraphContext, GraphSlot, PageHostSlot};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::{fs, fs::File};
use tauri::Manager;
use tine_files::atomic_file::{Mode, PreparedWrite, Source, TempTag};

/// The key of the move records in the device settings.
const RECORDS: &str = "graph_moves";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Stage {
    /// The old folder is the graph; the copy may be partial.
    Copying,
    /// The new folder is the graph; its device state may not all have followed.
    Following,
    /// Done. The old folder waits for the user's word.
    Moved,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    from: PathBuf,
    to: PathBuf,
    stage: Stage,
}

/// Why the graph was not moved. The old folder is unchanged and still open.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "reason", rename_all = "kebab-case")]
pub(crate) enum MoveRefusal {
    /// Pages whose text could not be saved (none: more was still being typed).
    Unsaved {
        pages: Vec<String>,
    },
    /// Something already has the graph's name in the chosen folder.
    Occupied {
        path: String,
    },
    /// A link or special file, which a plain copy would lose.
    NotAFile {
        path: String,
    },
    /// The target keeps this name and one that differs in letter case as one.
    SameName {
        path: String,
    },
    DiskFull,
    /// The complete copy stays at `path`, but Tine could not switch to it.
    NotOpened {
        path: String,
        error: String,
    },
    Failed {
        error: String,
    },
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(crate) enum MoveGraphReply {
    Moved {
        graph: LoadGraphResult,
    },
    /// `reloaded`: the old graph's page host restarted, and the window must
    /// bind to it again.
    Refused {
        refusal: MoveRefusal,
        reloaded: bool,
    },
}

fn failed(path: &Path, error: io::Error) -> MoveRefusal {
    match error.kind() {
        io::ErrorKind::StorageFull => MoveRefusal::DiskFull,
        _ => MoveRefusal::Failed {
            error: format!("{}: {error}", path.display()),
        },
    }
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

/// A test stops the move here as a kill would: by a panic no step catches.
fn step(_name: &str) {
    #[cfg(test)]
    tests::KILL_AT.with(|at| assert_ne!(at.get(), Some(_name), "killed"));
}

/// Everything under `root` by relative path: a file's length, or `None` for a
/// folder, each folder before what it holds. One listing per folder and one
/// `lstat` per entry.
fn census(root: &Path) -> Result<BTreeMap<PathBuf, Option<u64>>, MoveRefusal> {
    let mut found = BTreeMap::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        let dir = root.join(&folder);
        for entry in fs::read_dir(&dir).map_err(|error| failed(&dir, error))? {
            let entry = entry.map_err(|error| failed(&dir, error))?;
            let relative = folder.join(entry.file_name());
            let meta = fs::symlink_metadata(entry.path()).map_err(|e| failed(&entry.path(), e))?;
            if meta.is_dir() {
                folders.push(relative.clone());
                found.insert(relative, None);
            } else if meta.is_file() {
                found.insert(relative, Some(meta.len()));
            } else {
                return Err(MoveRefusal::NotAFile {
                    path: shown(&relative),
                });
            }
        }
    }
    Ok(found)
}

fn copy_file(from: &Path, to: &Path) -> io::Result<()> {
    let source = File::open(from)?;
    PreparedWrite::prepare(
        to,
        Source::File(&source, u64::MAX),
        Mode::Default,
        TempTag::New,
    )?
    .publish(true)?;
    // The page's "last edited" date. A file system that refuses it loses no text.
    if let Ok(modified) = source.metadata().and_then(|meta| meta.modified()) {
        let _ = File::options()
            .write(true)
            .open(to)
            .and_then(|file| file.set_modified(modified));
    }
    Ok(())
}

fn same_bytes(a: &Path, b: &Path) -> io::Result<bool> {
    let open = |path| File::open(path).map(|file| io::BufReader::with_capacity(1 << 16, file));
    let (mut a, mut b) = (open(a)?, open(b)?);
    loop {
        let (x, y) = (a.fill_buf()?, b.fill_buf()?);
        let n = x.len().min(y.len());
        if n == 0 {
            return Ok(x.len() == y.len());
        }
        if x[..n] != y[..n] {
            return Ok(false);
        }
        a.consume(n);
        b.consume(n);
    }
}

/// Copy the folder `from` to the new folder `to` and read it back: afterwards
/// both hold the same names and bytes, and `from` did not change meanwhile.
/// Per file one copy, one fsync, one rename and one comparison; per folder one
/// directory sync. Files are streamed, so memory follows the number of names.
fn copy_verified(from: &Path, to: &Path) -> Result<(), MoveRefusal> {
    let entries = census(from)?;
    fs::create_dir(to).map_err(|error| failed(to, error))?;
    for (relative, file) in &entries {
        let (source, target) = (from.join(relative), to.join(relative));
        match file {
            Some(_) => copy_file(&source, &target),
            None => fs::create_dir(&target),
        }
        .map_err(|error| match error.kind() {
            // The folder is new, so only another of the graph's names can be there.
            io::ErrorKind::AlreadyExists => MoveRefusal::SameName {
                path: shown(relative),
            },
            _ => failed(relative, error),
        })?;
        step("a file is copied");
    }
    let folders = entries.iter().filter(|(_, file)| file.is_none());
    for folder in folders
        .map(|(relative, _)| to.join(relative))
        .chain([to.to_path_buf()])
    {
        tine_files::directory_durability::sync_directory_entry(&folder)
            .map_err(|error| failed(&folder, error))?;
    }
    if census(from)? != entries || census(to)? != entries {
        return Err(changed(from));
    }
    for relative in entries
        .iter()
        .filter(|(_, file)| file.is_some())
        .map(|(path, _)| path)
    {
        match same_bytes(&from.join(relative), &to.join(relative)) {
            Ok(true) => {}
            Ok(false) => return Err(changed(relative)),
            Err(error) => return Err(failed(relative, error)),
        }
    }
    Ok(())
}

fn changed(path: &Path) -> MoveRefusal {
    MoveRefusal::Failed {
        error: format!("{}: the copy differs from the original", path.display()),
    }
}

/// The hidden folder a copy is built in, beside its target.
fn staging(to: &Path) -> PathBuf {
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    to.with_file_name(format!(".{name}.tine-moving"))
}

fn remove_folder(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn records(data: &Path) -> Vec<Record> {
    crate::settings::read_settings_value_at(&crate::settings::settings_path_in(data))
        .and_then(|json| serde_json::from_value(json.get(RECORDS)?.clone()).ok())
        .unwrap_or_default()
}

/// Replace the record of the move out of `from` (`None`: forget it), with
/// `also` in the same settings write.
fn record(
    data: &Path,
    from: &Path,
    next: Option<Record>,
    also: impl Fn(&mut serde_json::Value),
) -> Result<(), String> {
    crate::settings::update_settings_at(&crate::settings::settings_path_in(data), |json| {
        let mut all: Vec<Record> = json
            .get(RECORDS)
            .and_then(|all| serde_json::from_value(all.clone()).ok())
            .unwrap_or_default();
        all.retain(|record| record.from != from);
        all.extend(next.clone());
        json[RECORDS] = serde_json::json!(all);
        also(json);
    })
}

/// Build the verified copy and make it the graph. An error leaves the old folder
/// the graph, and no copy unless the refusal names it.
fn relocate(data: &Path, from: &Path, to: &Path) -> Result<(), MoveRefusal> {
    let copy = staging(to);
    let at = |stage| Record {
        from: from.to_path_buf(),
        to: to.to_path_buf(),
        stage,
    };
    let settings = |error| MoveRefusal::Failed { error };
    record(data, from, Some(at(Stage::Copying)), |_| {}).map_err(settings)?;
    let copied = remove_folder(&copy)
        .map_err(|error| failed(&copy, error))
        .and_then(|()| copy_verified(from, &copy))
        .and_then(|()| {
            step("the copy is complete");
            tine_files::no_replace::publish_directory_entry(&copy, to).map_err(|error| match error
                .kind()
            {
                io::ErrorKind::AlreadyExists => MoveRefusal::Occupied { path: shown(to) },
                _ => failed(to, error),
            })
        });
    if let Err(refusal) = copied {
        if remove_folder(&copy).is_ok() {
            let _ = record(data, from, None, |_| {});
        }
        return Err(refusal);
    }
    step("the copy has its name");
    record(data, from, Some(at(Stage::Following)), |json| {
        crate::root_identity::follow_in_settings(json, from, to)
    })
    .map_err(|error| MoveRefusal::NotOpened {
        path: shown(to),
        error,
    })?;
    step("the settings name the copy");
    follow(data, at(Stage::Moved));
    Ok(())
}

/// Bring the device state kept by graph root along, then note the move as done.
/// Each part is retried at the next open until the note is written.
fn follow(data: &Path, done: Record) {
    crate::root_identity::relocate_namespaces(data, &done.from, &done.to);
    step("the device state followed");
    if let Err(error) = record(data, &done.from.clone(), Some(done), |_| {}) {
        crate::debug::diag_private("graph-move-record", error);
    }
}

/// Finish what a killed move of the graph at `root` left. Called before its
/// page host starts. One settings read when there was no move.
pub(crate) fn resume(data: &Path, root: &Path) {
    for found in records(data) {
        if found.stage == Stage::Following && found.to == root {
            follow(
                data,
                Record {
                    stage: Stage::Moved,
                    ..found
                },
            );
        } else if found.stage == Stage::Copying
            && found.from == root
            && remove_folder(&staging(&found.to)).is_ok()
        {
            let _ = record(data, root, None, |_| {});
        } else if found.stage == Stage::Moved && found.from == root {
            // Opened by itself again, the old folder is a graph with its own
            // edits, no longer a copy to offer for deletion.
            let _ = record(data, root, None, |_| {});
        }
    }
}

/// Move the graph open in `slot` into `parent`, under its present folder name,
/// and open it there with `load`. The caller holds `graph_load`. The page host
/// is out of its slot meanwhile, so page writers are refused (its lock is not
/// held: `load` takes the registry, which comes first in the lock order).
/// Refused, the old graph's host runs again; `true` when it was restarted.
fn move_open_graph<T>(
    data: &Path,
    slot: &GraphSlot,
    consumed_last_id: u64,
    parent: &Path,
    load: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, (MoveRefusal, bool)> {
    let from = slot.root_key.as_path();
    let to = destination(from, parent).map_err(|refusal| (refusal, false))?;
    let relaunch = {
        let mut host = slot.host.write().unwrap_or_else(|e| e.into_inner());
        match std::mem::take(&mut *host) {
            PageHostSlot::Running(running) => {
                match crate::backup::restore::stop_saved(running, consumed_last_id) {
                    Ok(relaunch) => relaunch,
                    Err((running, pages)) => {
                        *host = PageHostSlot::Running(*running);
                        return Err((MoveRefusal::Unsaved { pages }, false));
                    }
                }
            }
            other => {
                *host = other;
                let error = crate::state::NO_PAGE_HOST.to_string();
                return Err((MoveRefusal::Failed { error }, false));
            }
        }
    };
    let moved = crate::git_settings::around(
        from,
        || "Move the graph folder".to_owned(),
        || {
            relocate(data, from, &to)?;
            crate::git_settings::set_leaving(from, None);
            Ok(())
        },
    )
    .and_then(|()| {
        load(&to).map_err(|error| {
            // Nothing was typed since the settings changed: all of it goes back.
            crate::root_identity::relocate_namespaces(data, &to, from);
            let _ = record(data, from, None, |_| {});
            let json =
                crate::settings::read_settings_value_at(&crate::settings::settings_path_in(data));
            crate::git_settings::set_leaving(from, json.as_ref());
            MoveRefusal::NotOpened {
                path: shown(&to),
                error,
            }
        })
    });
    moved.map_err(|refusal| {
        match relaunch() {
            Ok(host) => {
                host.window_reloaded();
                *slot.host.write().unwrap_or_else(|e| e.into_inner()) = PageHostSlot::Running(host);
            }
            Err(error) => crate::debug::diag_private("page-host-relaunch-failed", error),
        }
        (refusal, true)
    })
}

/// Where the graph at `from` goes in `parent`: a name nothing has yet.
fn destination(from: &Path, parent: &Path) -> Result<PathBuf, MoveRefusal> {
    let parent = parent
        .canonicalize()
        .map_err(|error| failed(parent, error))?;
    let to = parent.join(from.file_name().unwrap_or_default());
    if parent.starts_with(from) || fs::symlink_metadata(&to).is_ok() {
        return Err(MoveRefusal::Occupied { path: shown(&to) });
    }
    Ok(to)
}

/// Move the window's open graph into the folder `parent` and open it there.
/// `consumed_last_id` is the last page-host answer the window consumed. Cost:
/// the graph's bytes read three times and written once, then a graph open.
#[tine_interface::command]
pub(crate) async fn move_graph(
    parent: String,
    consumed_last_id: u64,
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<MoveGraphReply, String> {
    let slot = crate::state::slot_for_context(&state)?;
    let window = state.window.label().to_owned();
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    crate::state::off_ui(move || {
        let state = app.state::<AppState>();
        let _load = state.graph_load.lock().unwrap();
        let load =
            |root: &Path| crate::graph::load_graph_locked(shown(root), None, &app, &window, &state);
        let moved = move_open_graph(&data, &slot, consumed_last_id, Path::new(&parent), load);
        Ok(match moved {
            Ok(graph) => MoveGraphReply::Moved { graph },
            Err((refusal, reloaded)) => MoveGraphReply::Refused { refusal, reloaded },
        })
    })
    .await
}

/// Where the open graph is, as far as an uninstall is concerned.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct GraphHome {
    /// In Tine's private directory: erased with Tine, and no other app can read it.
    in_app_storage: bool,
    /// In a shared folder Android deletes with the app it belongs to.
    removed_with_app: bool,
    /// The folder the graph was moved out of, until it is deleted.
    old_copy: Option<String>,
}

fn graph_home_at(data: &Path, root: &Path, android: bool) -> GraphHome {
    GraphHome {
        in_app_storage: android && crate::android_folder_picker::in_app_storage(data, root),
        removed_with_app: android && crate::android_folder_picker::removed_with_app(&shown(root)),
        old_copy: old_copy(data, root).map(|path| shown(&path)),
    }
}

fn old_copy(data: &Path, root: &Path) -> Option<PathBuf> {
    records(data)
        .into_iter()
        .find(|found| found.to == root && found.stage == Stage::Moved && found.from.is_dir())
        .map(|found| found.from)
}

#[tine_interface::command]
pub(crate) async fn graph_home(
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<GraphHome, String> {
    let slot = crate::state::slot_for_context(&state)?;
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    crate::state::off_ui(move || {
        let android = cfg!(target_os = "android");
        Ok(graph_home_at(&data, &slot.root_key, android))
    })
    .await
}

/// Delete the folder the open graph was moved out of, on the user's word. Only
/// a move that finished, so whose copy was read back, names one. A kill part-way
/// leaves the record, so the rest can be deleted again.
#[tine_interface::command]
pub(crate) async fn delete_old_graph_copy(
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<(), String> {
    let slot = crate::state::slot_for_context(&state)?;
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    crate::state::off_ui(move || {
        let state = app.state::<AppState>();
        let _load = state.graph_load.lock().unwrap();
        delete_old_copy(&data, &slot)
    })
    .await
}

fn delete_old_copy(data: &Path, slot: &GraphSlot) -> Result<(), String> {
    slot.store
        .check_graph_root()
        .map_err(|e| format!("{e:?}"))?;
    let Some(old) = old_copy(data, &slot.root_key) else {
        return Ok(());
    };
    remove_folder(&old).map_err(|error| format!("{}: {error}", old.display()))?;
    record(data, &old, None, |_| {})
}

#[cfg(test)]
#[path = "graph_move_tests.rs"]
mod tests;

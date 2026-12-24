//! Moving the open graph to another folder: out of the storage Android deletes
//! with the app.
//!
//! The page host is stopped with everything saved, the folder is copied into a
//! hidden sibling of the target and read back, and only then takes the target's
//! name. One settings write then makes the copy the graph; the device state kept
//! by graph root follows it and the window opens it. The old folder is never
//! written, and removed only by [`delete_old_graph_copy`].
//!
//! The record of the move in the settings is the one answer to what a path
//! means after it: whether a kill left the old or the new folder the graph
//! ([`resume`], when either opens next), where a graph named by its old path is
//! now ([`now_at`]), and which places its backups may name ([`places`]). A path
//! alone never proves what is there: the old folder is deleted only while every
//! file in it is one that was copied, and only for a folder that still holds
//! the copy ([`Copied`]).
//!
//! One settings write decides which folder is the graph, and a page host runs
//! only on the folder it names. Only the user's press deletes the old folder;
//! no open finishes a deletion that was cut short.

use crate::graph::LoadGraphResult;
use crate::state::{AppState, GraphContext, GraphSlot, PageHostSlot};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::io::{self, BufRead, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{fs, fs::File};

use sha2::{Digest, Sha256};
use tauri::Manager;
use tine_files::atomic_file::{Mode, PreparedWrite, Source, TempTag};

/// The key of the move records in the device settings.
const RECORDS: &str = "graph_moves";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Stage {
    /// The old folder is the graph; `copy`, a folder this move made, may be partial.
    Copying { copy: PathBuf },
    /// The new folder is the graph; its device state may not all have followed.
    Following(Copied),
    /// Done. The old folder waits for the user's word.
    Moved(Copied),
    /// The user said so: the old folder is, or is about to be, `aside`, out of
    /// the reach of other apps. Nothing in it is deleted yet, so it goes back.
    Deleting { aside: PathBuf, copied: Copied },
    /// Done, and the old folder is no longer at `from`.
    Deleted,
    /// `from` is an old folder that was set aside, and files in it are deleted.
    /// `marks`: of everything it held ([`mark`]).
    Left { copied: Copied, marks: String },
    /// Done, and later the old folder was opened again: a graph of its own since,
    /// though backups made before the move still name it.
    Reopened,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    from: PathBuf,
    to: PathBuf,
    stage: Stage,
}

/// What a move copied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Copied {
    /// Of every name and every file's bytes ([`TreeDigest`]).
    sha256: String,
    /// The [`DATED`] oldest files of the copy, each with its length and date
    /// there (since 1970).
    dated: Vec<(PathBuf, u64, Duration)>,
}

/// Old files are the ones least likely to be edited in the new folder.
const DATED: usize = 16;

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
    /// Nothing is lost, but the old folder is not open either: it could not be
    /// opened again, or the settings still name the copy and cannot be written.
    /// Nothing may be typed until Tine starts again.
    Halted {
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
    tests::at_step(_name);
}

/// Everything under a folder by relative path: a file's length and date, or
/// `None` for a folder, each folder before what it holds.
type Census = BTreeMap<PathBuf, Option<(u64, SystemTime)>>;

/// One listing per folder and one `lstat` per entry.
fn census(root: &Path) -> Result<Census, MoveRefusal> {
    let mut found = BTreeMap::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        let dir = root.join(&folder);
        for entry in fs::read_dir(&dir).map_err(|error| failed(&dir, error))? {
            let entry = entry.map_err(|error| failed(&dir, error))?;
            let relative = folder.join(entry.file_name());
            let at = entry.path();
            let meta = fs::symlink_metadata(&at).map_err(|error| failed(&at, error))?;
            if meta.is_dir() {
                folders.push(relative.clone());
                found.insert(relative, None);
            } else if meta.is_file() {
                let date = meta.modified().map_err(|error| failed(&at, error))?;
                found.insert(relative, Some((meta.len(), date)));
            } else {
                return Err(MoveRefusal::NotAFile {
                    path: shown(&relative),
                });
            }
        }
    }
    Ok(found)
}

/// One digest of a folder: every name, and every file's own digest, in the order
/// of a [`Census`].
#[derive(Default)]
struct TreeDigest(Sha256);

impl TreeDigest {
    fn add(&mut self, relative: &Path, file: Option<&str>) {
        self.0.update(relative.as_os_str().as_encoded_bytes());
        self.0.update(b"\0");
        self.0.update(file.unwrap_or("folder"));
        self.0.update(b"\0");
    }

    fn finish(self) -> String {
        format!("{:x}", self.0.finalize())
    }
}

/// How long one mark is in [`Stage::Left`].
const MARK: usize = 16;

/// One name and its file's bytes, short: it tells a changed file from the one
/// that was there.
fn mark(relative: &Path, file: Option<&str>) -> String {
    let mut digest = TreeDigest::default();
    digest.add(relative, file);
    let mut mark = digest.finish();
    mark.truncate(MARK);
    mark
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

/// The digest of two files with the same bytes; `None` when they differ.
fn same_bytes(a: impl Read, b: impl Read) -> io::Result<Option<String>> {
    let mut a = io::BufReader::with_capacity(1 << 16, a);
    let mut b = io::BufReader::with_capacity(1 << 16, b);
    let mut digest = Sha256::new();
    loop {
        let (x, y) = (a.fill_buf()?, b.fill_buf()?);
        let n = x.len().min(y.len());
        if n == 0 {
            return Ok((x.len() == y.len()).then(|| format!("{:x}", digest.finalize())));
        }
        if x[..n] != y[..n] {
            return Ok(None);
        }
        digest.update(&x[..n]);
        a.consume(n);
        b.consume(n);
    }
}

/// Copy the folder `from` to the new folder `to` and read it back: both held the
/// same names and bytes, and `from` had not changed at the end. Another app
/// may still write there later; deleting it checks for that.
/// Per file one copy, one fsync, one rename and one comparison; per folder one
/// directory sync. Files are streamed, so memory follows the number of names.
fn copy_verified(from: &Path, to: &Path) -> Result<Copied, MoveRefusal> {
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
    let mut digest = TreeDigest::default();
    for (relative, file) in &entries {
        let same = match file {
            Some(_) => {
                let same = File::open(from.join(relative))
                    .and_then(|old| same_bytes(old, File::open(to.join(relative))?))
                    .map_err(|error| failed(relative, error))?;
                Some(same.ok_or_else(|| changed(relative))?)
            }
            None => None,
        };
        digest.add(relative, same.as_deref());
    }
    let copy = census(to)?;
    let sizes = |all: &Census| -> Vec<_> {
        let sizes = all
            .iter()
            .map(|(path, file)| (path.clone(), file.map(|f| f.0)));
        sizes.collect()
    };
    if census(from)? != entries || sizes(&copy) != sizes(&entries) {
        return Err(changed(from));
    }
    let mut dated: Vec<_> = copy
        .into_iter()
        .filter_map(|(path, file)| {
            let (len, date) = file?;
            path.to_str()?;
            Some((path, len, date.duration_since(SystemTime::UNIX_EPOCH).ok()?))
        })
        .collect();
    dated.sort_by_key(|(_, _, date)| *date);
    dated.truncate(DATED);
    Ok(Copied {
        sha256: digest.finish(),
        dated,
    })
}

fn changed(path: &Path) -> MoveRefusal {
    MoveRefusal::Failed {
        error: format!("{}: the copy differs from the original", path.display()),
    }
}

/// Whether the folder `to` is still the one a move copied into: some file of the
/// copy is there untouched, by length and date. Another graph put at the same
/// path has none, not even where Tine writes the same new file into every graph.
/// Usually one `stat`, at most [`DATED`].
fn holds_copy(to: &Path, copied: &Copied) -> bool {
    copied.dated.iter().any(|(path, len, date)| {
        let meta = fs::metadata(to.join(path));
        meta.is_ok_and(|meta| {
            meta.len() == *len && meta.modified().ok() == Some(SystemTime::UNIX_EPOCH + *date)
        })
    })
}

/// A hidden name beside `path` that nobody else can have given. It says who made
/// the folder, not what others put there later.
fn own_folder(path: &Path) -> PathBuf {
    let id = uuid::Uuid::new_v4().simple();
    path.with_file_name(format!(".tine-moving-{id}"))
}

/// `lstat`, or `None` where nothing is.
fn entry_at(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Clear away the half-made copy `copy` of the folder `from`: each file that the
/// old folder has at the same place with the same bytes, or with more after them
/// (the copy was cut off), and the folders this empties. Anything else is not
/// Tine's and stays, with the folders it lies in. An error, as when `from` cannot
/// be read: not finished, and nothing was removed unless a removal failed.
/// Cost: the bytes of the copy read once, and as many of `from`.
fn clear_copy(from: &Path, copy: &Path) -> io::Result<()> {
    if !entry_at(copy)?.is_some_and(|meta| meta.is_dir()) {
        return Ok(());
    }
    let mut ours = Census::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        let olds = fs::read_dir(from.join(&folder))?
            .map(|old| Ok(old?.path()))
            .collect::<io::Result<Vec<_>>>()?;
        for entry in fs::read_dir(copy.join(&folder))? {
            let name = entry?.file_name();
            let relative = folder.join(&name);
            let (at, old) = (copy.join(&relative), from.join(&relative));
            let meta = fs::symlink_metadata(&at)?;
            let there = entry_at(&old)?;
            if meta.is_dir() {
                if there.is_some_and(|old| old.is_dir()) {
                    folders.push(relative.clone());
                    ours.insert(relative, None);
                }
            } else if meta.is_file() {
                // A file cut off while it was written still has its other name.
                let sources = match there {
                    Some(_) => vec![&old],
                    None => olds
                        .iter()
                        .filter(|old| TempTag::New.is_temp_of(&name, old))
                        .collect(),
                };
                for old in sources {
                    if entry_at(old)?.is_some_and(|old| old.is_file())
                        && same_bytes(File::open(old)?.take(meta.len()), File::open(&at)?)?
                            .is_some()
                    {
                        ours.insert(relative, Some((meta.len(), meta.modified()?)));
                        break;
                    }
                }
            }
        }
    }
    for (relative, file) in ours.iter().rev() {
        let at = copy.join(relative);
        match file {
            Some(listed) => drop(remove_unchanged(&at, *listed)?),
            None => remove_if_empty(&at)?,
        }
    }
    remove_if_empty(copy)
}

fn remove_if_empty(folder: &Path) -> io::Result<()> {
    match fs::remove_dir(folder) {
        Err(error) if error.kind() != io::ErrorKind::DirectoryNotEmpty => Err(error),
        _ => Ok(()),
    }
}

/// Remove a file unless it changed since it was `listed`; whether it went.
fn remove_unchanged(at: &Path, listed: (u64, SystemTime)) -> io::Result<bool> {
    let meta = fs::symlink_metadata(at)?;
    let same = meta.is_file() && (meta.len(), meta.modified()?) == listed;
    if same {
        fs::remove_file(at)?;
    }
    Ok(same)
}

fn records(data: &Path) -> Vec<Record> {
    crate::settings::read_settings_value_at(&crate::settings::settings_path_in(data))
        .and_then(|json| serde_json::from_value(json.get(RECORDS)?.clone()).ok())
        .unwrap_or_default()
}

/// Replace the record of the last move out of `from` by `next` (none: forget
/// it), with `also` in the same settings write. A folder that was reopened keeps
/// its earlier record beside a new move's. `also` run twice changes nothing.
fn record(
    data: &Path,
    from: &Path,
    next: &[Record],
    also: impl Fn(&mut serde_json::Value),
) -> Result<(), String> {
    let path = crate::settings::settings_path_in(data);
    let edit = |json: &mut serde_json::Value| {
        let mut all: Vec<Record> = json
            .get(RECORDS)
            .and_then(|all| serde_json::from_value(all.clone()).ok())
            .unwrap_or_default();
        all.retain(|record| {
            !next.contains(record) && (record.from != from || record.stage == Stage::Reopened)
        });
        all.extend_from_slice(next);
        json[RECORDS] = serde_json::json!(all);
        also(json);
    };
    let written = crate::settings::update_settings_at(&path, edit);
    #[cfg(test)]
    let written = written.and_then(|()| match tests::REPORT_ERROR.get() {
        true => Err("reported".into()),
        false => Ok(()),
    });
    written.or_else(|error| {
        // The write can fail after the new settings are in place, and what the
        // settings say is what the next launch opens.
        let found = crate::settings::read_settings_value_at(&path);
        let mut wanted = found.clone();
        wanted.iter_mut().for_each(edit);
        match found.is_some() && found == wanted {
            true => Ok(()),
            false => Err(error),
        }
    })
}

/// Where the graph that was at `root` is now: `root` itself unless it was moved
/// and not opened there again. For what outside the graph names it by its path
/// and is used later: a running recording, a waiting shared item. One settings
/// read.
pub(crate) fn now_at(data: &Path, root: &Path) -> PathBuf {
    let all = records(data);
    let mut at = root;
    // A graph can be moved back, so follow no more moves than there were.
    for _ in &all {
        let left = all.iter().find(|record| {
            record.from == at
                && matches!(
                    record.stage,
                    Stage::Following(_) | Stage::Moved(_) | Stage::Deleting { .. } | Stage::Deleted
                )
        });
        match left {
            Some(record) => at = &record.to,
            None => break,
        }
    }
    at.to_path_buf()
}

/// `root` and every folder the graph there was moved out of: the places its
/// device state, backups included, came from. One settings read.
pub(crate) fn places(data: &Path, root: &Path) -> Vec<PathBuf> {
    let all = records(data);
    let mut places = vec![root.to_path_buf()];
    let mut next = 0;
    while next < places.len() {
        for record in &all {
            if record.to == places[next]
                && !matches!(record.stage, Stage::Copying { .. })
                && !places.contains(&record.from)
            {
                places.push(record.from.clone());
            }
        }
        next += 1;
    }
    places
}

/// Build the verified copy and make it the graph. An error leaves the old folder
/// the graph, and nothing of the copy unless the refusal names it.
pub(crate) fn relocate(data: &Path, from: &Path, to: &Path) -> Result<(), MoveRefusal> {
    let copy = own_folder(to);
    let at = |stage| Record {
        from: from.to_path_buf(),
        to: to.to_path_buf(),
        stage,
    };
    let settings = |error| MoveRefusal::Failed { error };
    let copying = at(Stage::Copying { copy: copy.clone() });
    record(data, from, &[copying], |_| {}).map_err(settings)?;
    let verified = copy_verified(from, &copy).and_then(|copied| {
        step("the copy is complete");
        match tine_files::no_replace::publish_directory_entry(&copy, to) {
            Ok(()) => Ok(copied),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                Err(MoveRefusal::Occupied { path: shown(to) })
            }
            Err(error) => Err(failed(to, error)),
        }
    });
    let copied = match verified {
        Ok(copied) => copied,
        Err(refusal) => {
            if clear_copy(from, &copy).is_ok() {
                let _ = record(data, from, &[], |_| {});
            }
            return Err(refusal);
        }
    };
    step("the copy has its name");
    record(
        data,
        from,
        &[at(Stage::Following(copied.clone()))],
        |json| crate::root_identity::follow_in_settings(json, from, to),
    )
    .map_err(|error| MoveRefusal::NotOpened {
        path: shown(to),
        error,
    })?;
    step("the settings name the copy");
    follow(data, at(Stage::Moved(copied)));
    Ok(())
}

/// Undo a move whose settings name the new folder: the old one is the graph
/// again, with its device state. An error: the next launch still opens the new
/// folder, which keeps the device state.
fn give_back(data: &Path, from: &Path, to: &Path) -> Result<(), String> {
    crate::root_identity::rename_namespaces(data, to, from);
    let given = record(data, from, &[], |json| {
        crate::root_identity::follow_in_settings(json, to, from)
    });
    if given.is_err() {
        crate::root_identity::rename_namespaces(data, from, to);
    }
    given
}

/// Bring the device state kept by graph root along, then note the move as done.
/// Each part is retried at the next open until the note is written.
fn follow(data: &Path, done: Record) {
    crate::root_identity::rename_namespaces(data, &done.from, &done.to);
    step("the device state followed");
    if let Err(error) = record(data, &done.from.clone(), &[done], |_| {}) {
        crate::debug::diag_private("graph-move-record", error);
    }
}

/// The graph at `root` is about to open, before its page host starts: finish
/// what a killed move into it left. A move out of it is over whatever its stage:
/// the folder is a graph with its own edits again, not a copy to offer for
/// deletion. An error, for the user, refuses the open: the settings cannot say
/// so, and edits made here would not be in the folder the next launch opens; or
/// the folder is what is left of a deleted one. One settings read when there was
/// no move.
pub(crate) fn resume(data: &Path, root: &Path) -> Result<(), String> {
    let unwritten = |error| {
        format!(
            "This graph was moved to another folder, and Tine could not save that this folder is \
             used again. Free some space on this device, then try again. ({error})"
        )
    };
    for found in records(data) {
        let into = found.to == root;
        if !into && found.from != root {
            continue;
        }
        let found = settle_deletion(data, found);
        match &found.stage {
            Stage::Following(copied) if into => {
                let stage = Stage::Moved(copied.clone());
                follow(data, Record { stage, ..found });
            }
            Stage::Following(_) => give_back(data, &found.from, &found.to).map_err(unwritten)?,
            Stage::Copying { copy } if !into => {
                if clear_copy(root, copy).is_ok() {
                    let _ = record(data, root, &[], |_| {});
                }
            }
            Stage::Moved(_) | Stage::Deleted if !into => {
                let stage = Stage::Reopened;
                record(data, root, &[Record { stage, ..found }], |_| {}).map_err(unwritten)?;
            }
            Stage::Left { .. } if !into => {
                return Err(format!(
                    "Files are missing in {}: it is what is left of the old copy of a moved \
                     graph, whose deletion was interrupted.",
                    root.display()
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Move the graph open in `slot` into `parent`, under its present folder name,
/// and open it there with `load`. The caller holds `graph_load`. The page host
/// is out of its slot meanwhile, so page writers are refused (its lock is not
/// held: `load` takes the registry, which comes first in the lock order).
/// Refused, the old graph's host runs again; `true` when it was restarted. After
/// [`MoveRefusal::Halted`] no host runs.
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
            // If it cannot, the next launch opens the copy, so nothing may be
            // saved in the old folder.
            if let Err(error) = give_back(data, from, &to) {
                return MoveRefusal::Halted { error };
            }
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
        if matches!(refusal, MoveRefusal::Halted { .. }) {
            return (refusal, false);
        }
        match relaunch() {
            Ok(host) => {
                host.window_reloaded();
                *slot.host.write().unwrap_or_else(|e| e.into_inner()) = PageHostSlot::Running(host);
                (refusal, true)
            }
            Err(error) => (MoveRefusal::Halted { error }, false),
        }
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
            Err((refusal, reloaded)) => {
                if matches!(refusal, MoveRefusal::Halted { .. }) {
                    // An open of the old folder must go through `resume`.
                    crate::state::release_window_graph(&state.graphs, &window);
                }
                MoveGraphReply::Refused { refusal, reloaded }
            }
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
    /// What is left of an old copy whose deletion was cut short.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    left: Option<String>,
}

fn graph_home_at(data: &Path, root: &Path, android: bool) -> GraphHome {
    let (left, whole): (Vec<_>, Vec<_>) = old_folders(data, root)
        .into_iter()
        .partition(|found| matches!(found.stage, Stage::Left { .. }));
    let first = |found: Vec<Record>| found.first().map(|found| shown(&found.from));
    GraphHome {
        in_app_storage: android && crate::android_folder_picker::in_app_storage(data, root),
        removed_with_app: android && crate::android_folder_picker::removed_with_app(&shown(root)),
        old_copy: first(whole),
        left: first(left),
    }
}

/// The folders the graph at `root` left behind and the user can delete: the one
/// it was moved out of, while `root` holds the copy, and what is left of any.
fn old_folders(data: &Path, root: &Path) -> Vec<Record> {
    let places = places(data, root);
    let mut found = records(data);
    found.retain(|found| {
        let ours = match &found.stage {
            Stage::Moved(copied) => found.to == root && holds_copy(root, copied),
            Stage::Left { .. } => places.contains(&found.to),
            _ => false,
        };
        ours && fs::symlink_metadata(&found.from).is_ok_and(|meta| meta.is_dir())
    });
    found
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

/// Delete `path`, the folder the open graph was moved out of or what is left of
/// it, on the user's word. `false`: something in it was added or changed since it
/// was copied, and nothing was deleted. Cost: that folder's bytes read once.
#[tine_interface::command]
pub(crate) async fn delete_old_graph_copy(
    path: String,
    app: tauri::AppHandle,
    state: GraphContext<'_>,
) -> Result<bool, String> {
    let slot = crate::state::slot_for_context(&state)?;
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    crate::state::off_ui(move || {
        let state = app.state::<AppState>();
        let _load = state.graph_load.lock().unwrap();
        delete_old_copy(&data, &slot, &path)
    })
    .await
}

fn delete_old_copy(data: &Path, slot: &GraphSlot, path: &str) -> Result<bool, String> {
    slot.store
        .check_graph_root()
        .map_err(|e| format!("{e:?}"))?;
    let found = old_folders(data, &slot.root_key)
        .into_iter()
        .find(|found| shown(&found.from) == path)
        .ok_or_else(|| format!("{path} is not the old copy of the open graph"))?;
    let old = found.from.as_path();
    let entries = match census(old) {
        Ok(entries) => entries,
        Err(MoveRefusal::NotAFile { .. }) => return Ok(false),
        Err(refusal) => return Err(format!("{refusal:?}")),
    };
    let (mut digest, mut marks) = (TreeDigest::default(), String::new());
    for (relative, file) in &entries {
        let at = old.join(relative);
        let bytes = file
            .map(|_| crate::backup::hash_snapshot_file(&at))
            .transpose();
        let bytes = bytes.map_err(|error| format!("{}: {error}", at.display()))?;
        digest.add(relative, bytes.as_deref());
        marks.push_str(&mark(relative, bytes.as_deref()));
    }
    step("the old folder was read");
    let copied = match found.stage {
        Stage::Moved(copied) if digest.finish() == copied.sha256 => copied,
        Stage::Left {
            copied,
            marks: held,
        } if holds_copy(&slot.root_key, &copied) => {
            let held: HashSet<&[u8]> = held.as_bytes().chunks(MARK).collect();
            if !marks
                .as_bytes()
                .chunks(MARK)
                .all(|mark| held.contains(mark))
            {
                return Ok(false);
            }
            return delete_read(data, old, &entries);
        }
        _ => return Ok(false),
    };
    // From here no other app finds the folder, so what is still as it was read
    // stays so until it is gone.
    let aside = own_folder(old);
    let at = |from: &Path, stage| Record {
        from: from.to_path_buf(),
        to: found.to.clone(),
        stage,
    };
    let deleting = at(
        old,
        Stage::Deleting {
            aside: aside.clone(),
            copied: copied.clone(),
        },
    );
    record(data, old, &[deleting.clone()], |_| {})?;
    let set_aside = tine_files::no_replace::publish_directory_entry(old, &aside);
    step("the old folder is set aside");
    let begun = match set_aside {
        Err(error) => Err(format!("{}: {error}", old.display())),
        Ok(()) if census(&aside).is_ok_and(|now| now == entries) => {
            let left = at(&aside, Stage::Left { copied, marks });
            record(data, old, &[at(old, Stage::Deleted), left], |_| {}).map(|()| true)
        }
        Ok(()) => Ok(false),
    };
    if begun != Ok(true) {
        settle_deletion(data, deleting);
        return begun;
    }
    step("the old folder may go");
    delete_read(data, &aside, &entries)
}

/// Delete the old folder `folder`, whose `entries` were just read and proved.
fn delete_read(data: &Path, folder: &Path, entries: &Census) -> Result<bool, String> {
    remove_entries(folder, entries).map_err(|error| format!("{}: {error}", folder.display()))?;
    let _ = record(data, folder, &[], |_| {});
    Ok(true)
}

/// Delete exactly `entries` and then `folder`; stop at a file that changed since
/// it was listed and at a folder that holds anything else.
fn remove_entries(folder: &Path, entries: &Census) -> io::Result<()> {
    for (relative, file) in entries.iter().rev() {
        let at = folder.join(relative);
        if let Some(listed) = file {
            if !remove_unchanged(&at, *listed)? {
                return Err(io::Error::other("a file was changed meanwhile"));
            }
        } else {
            fs::remove_dir(&at)?;
        }
        step("a file is deleted");
    }
    fs::remove_dir(folder)
}

/// An old folder that was set aside, and nothing in it deleted yet, goes back
/// under its name. If something else has that name, the old copy is where it is
/// now. Answers the record of the move as it then is.
fn settle_deletion(data: &Path, found: Record) -> Record {
    let Stage::Deleting { aside, copied } = &found.stage else {
        return found;
    };
    let at = |from: &Path, stage| Record {
        from: from.to_path_buf(),
        to: found.to.clone(),
        stage,
    };
    let old = Stage::Moved(copied.clone());
    let back = tine_files::no_replace::publish_directory_entry(aside, &found.from).is_ok();
    let settled = if back || (!aside.exists() && found.from.is_dir()) {
        vec![at(&found.from, old)]
    } else if aside.is_dir() {
        vec![at(&found.from, Stage::Deleted), at(aside, old)]
    } else {
        return found;
    };
    let _ = record(data, &found.from, &settled, |_| {});
    settled[0].clone()
}

#[cfg(test)]
#[path = "graph_move_tests.rs"]
mod tests;

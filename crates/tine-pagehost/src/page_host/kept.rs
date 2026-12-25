//! Texts the user typed that no page holds: put here to be offered, and gone
//! once the user placed them or threw them away. It has a lock of its own, so
//! it answers while the page host's disk step is stuck.
//!
//! A typed text is always taken ([`Kept::take`]). While its folder cannot be
//! written it is held in this process, listed as such, and written there
//! under the same id later. Until then it is no reason to let a recovery
//! record go ([`Kept::put`], [`Kept::put_all`]).
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::{fs, io};

use serde::{Deserialize, Serialize};
use tine_files::directory_durability as durability;

/// One kept text. It belongs to one stretch of typing, named by `id`: only
/// text typed on from it replaces it, so two texts typed in one place are two.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptText {
    pub id: String,
    /// The page (its file's path in the graph) it was typed on: a label.
    pub page: String,
    pub text: Vec<u8>,
    /// Only this running Tine has it: its folder could not be written.
    pub memory: bool,
}

/// The kept texts, and the names of the files that could not be read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeptList {
    pub texts: Vec<KeptText>,
    pub unreadable: Vec<String>,
}

/// A kept text as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct KeptEntry {
    pub(super) id: String,
    pub(super) page: String,
    pub(super) text: String,
    /// Only this running Tine has it: it is gone once Tine ends.
    #[serde(default)]
    pub(super) memory: bool,
}

/// The answer of `page_kept`, and the part of one the user throws away.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct KeptTexts {
    pub(super) texts: Vec<KeptEntry>,
    /// Files of kept texts that could not be read.
    pub(super) unreadable: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Body {
    page: String,
    text: Vec<u8>,
}

#[derive(Clone)]
pub struct Kept {
    dir: PathBuf,
}

/// Whoever changes an entry, on disk or in memory, holds it: a file lock may
/// not tell the threads of this process apart.
static TURN: Mutex<()> = Mutex::new(());

/// The typed texts that are not on disk yet, by folder and stretch. It
/// belongs to the graph for as long as this Tine runs: a window that reloads
/// and a host that starts again find it. Locked for a look only.
static HELD: Mutex<BTreeMap<PathBuf, BTreeMap<String, Body>>> = Mutex::new(BTreeMap::new());

fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

const NAME: &str = ".kept";
/// `<app data>/kept/<graph id>/`.
const FOLDER: &str = "kept";
/// Held by whoever changes an entry, also another Tine process.
const LOCK: &str = "lock";

fn held_texts() -> MutexGuard<'static, BTreeMap<PathBuf, BTreeMap<String, Body>>> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Kept {
    /// The kept texts beside the draft directory `<app data>/drafts-v2/<graph>`.
    pub(super) fn beside(drafts: &Path) -> Self {
        let graph = drafts.file_name().unwrap_or_default();
        let app = (drafts.parent().and_then(Path::parent)).unwrap_or(drafts);
        Self {
            dir: app.join(FOLDER).join(graph),
        }
    }

    /// The name of a new stretch of typing.
    pub fn stretch() -> String {
        uuid::Uuid::new_v4().simple().to_string()
    }

    /// Keep `text` as the newest of stretch `id`. Durable once it returns.
    pub fn put(&self, id: &str, page: &str, text: &[u8]) -> io::Result<()> {
        let _turn = turn();
        self.store(&[(id.into(), page.into(), text)])
    }

    /// Keep each `(page, text)` that is not on disk already, a stretch of its
    /// own. One look at the folder and one sync of it, however many; also
    /// when all are there: the Tine that wrote them may have died before its
    /// sync.
    pub(super) fn put_all(&self, mut texts: Vec<(String, &[u8])>) -> io::Result<()> {
        let _turn = turn();
        let there: BTreeSet<_> = (self.on_disk().texts.into_iter())
            .map(|kept| (kept.page, kept.text))
            .collect();
        texts.retain(|(page, text)| !there.contains(&(page.clone(), text.to_vec())));
        let new = |(page, text): (String, _)| (self.stretch_of(&page, text), page, text);
        self.store(&texts.into_iter().map(new).collect::<Vec<_>>())
    }

    /// Take a text the user typed on `page`, as the newest of stretch `from`
    /// or as one of its own. It has a holder from here on: the folder, or
    /// else this process until the folder can be written ([`Self::write`]).
    pub(super) fn take(&self, from: Option<&str>, page: &str, text: &[u8]) -> String {
        let _turn = turn();
        let id = from.map_or_else(|| self.stretch_of(page, text), str::to_owned);
        let body = Body {
            page: page.into(),
            text: text.to_vec(),
        };
        self.held(|held| held.insert(id.clone(), body));
        self.write_held();
        id
    }

    /// Whether a text waits for the folder.
    pub(super) fn waits(&self) -> bool {
        held_texts().contains_key(&self.dir)
    }

    /// Write what waits, under the ids it has. Not while another change of
    /// the entries runs: that one can be stuck on the disk.
    pub(super) fn write(&self) {
        match TURN.try_lock() {
            Err(std::sync::TryLockError::WouldBlock) => {}
            _turn => self.write_held(),
        }
    }

    fn write_held(&self) {
        for (id, body) in self.held(|held| held.clone()) {
            // What fails stays held.
            let _ = self.store(&[(id, body.page, &body.text)]);
        }
    }

    fn held<R>(&self, look: impl FnOnce(&mut BTreeMap<String, Body>) -> R) -> R {
        let mut all = held_texts();
        let held = all.entry(self.dir.clone()).or_default();
        let result = look(held);
        if held.is_empty() {
            all.remove(&self.dir);
        }
        result
    }

    /// The stretch this process holds the same text of `page` under, or a new
    /// one: a text is held once.
    fn stretch_of(&self, page: &str, text: &[u8]) -> String {
        let same = |(id, body): (&String, &Body)| {
            (body.page == page && body.text == text).then(|| id.clone())
        };
        self.held(|held| held.iter().find_map(same))
            .unwrap_or_else(Self::stretch)
    }

    /// In this process's turn. What is stored is held no more.
    fn store(&self, texts: &[(String, String, &[u8])]) -> io::Result<()> {
        durability::create_dir_all_with_sync(&self.dir, durability::sync_private_directory)?;
        self.alone(|| {
            for (id, page, text) in texts {
                let body = super::drafts::seal_kept(&Body {
                    page: page.clone(),
                    text: text.to_vec(),
                });
                super::production::temp(&self.entry(id)?, &body)?.publish(false)?;
            }
            // A folder that is there may have been made by a Tine that died
            // before it synced the one above.
            for dir in self.dir.ancestors().take(3) {
                durability::sync_private_directory(dir)?;
            }
            Ok(())
        })?;
        self.held(|held| held.retain(|id, _| !texts.iter().any(|(stored, ..)| stored == id)));
        Ok(())
    }

    /// Every entry once: what this process holds is newer than what the
    /// folder has under its id.
    pub fn list(&self) -> KeptList {
        // First: what is written in between is then in one of the two.
        let held = self.held(|held| held.clone());
        let mut list = self.on_disk();
        list.texts.retain(|kept| !held.contains_key(&kept.id));
        list.texts
            .extend(held.into_iter().map(|(id, body)| KeptText {
                id,
                page: body.page,
                text: body.text,
                memory: true,
            }));
        list.texts
            .sort_by(|a, b| (&a.page, &a.id).cmp(&(&b.page, &b.id)));
        list
    }

    fn on_disk(&self) -> KeptList {
        let mut list = KeptList::default();
        let Ok(entries) = entries(&self.dir) else {
            list.unreadable.push(self.dir.display().to_string());
            return list;
        };
        for entry in entries.into_iter().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(id) = name.strip_suffix(NAME) else {
                continue;
            };
            match read(&entry.path()) {
                Ok(Body { page, text }) => list.texts.push(KeptText {
                    id: id.into(),
                    page,
                    text,
                    memory: false,
                }),
                // Thrown away meanwhile.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(_) => list.unreadable.push(entry.path().display().to_string()),
            }
        }
        list
    }

    /// Remove entry `id`, which the user saw as `shown`, wherever it is: in
    /// this process, and the text it was typed on from in the folder. False,
    /// with nothing removed, when it holds another text by now.
    pub fn remove(&self, id: &str, shown: &str) -> io::Result<bool> {
        let path = self.entry(id)?;
        let _turn = turn();
        let other = |text: &[u8]| String::from_utf8_lossy(text) != shown;
        let held = self.held(|held| held.get(id).cloned());
        if held.as_ref().is_some_and(|body| other(&body.text)) {
            return Ok(false);
        }
        // A file in the folder's place: the folder has no entry.
        let there = path.try_exists();
        if !(matches!(&there, Err(error) if error.kind() == io::ErrorKind::NotADirectory)) && there?
        {
            let removed = self.alone(|| {
                match read(&path) {
                    Ok(body) if held.is_none() && other(&body.text) => return Ok(false),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) if held.is_none() => return Err(error),
                    _ => fs::remove_file(&path)?,
                }
                durability::sync_private_directory(&self.dir)?;
                Ok(true)
            })?;
            if !removed {
                return Ok(false);
            }
        }
        self.held(|held| held.remove(id));
        Ok(true)
    }

    /// An id comes back from the window: only a name this store gave.
    fn entry(&self, id: &str) -> io::Result<PathBuf> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(self.dir.join(format!("{id}{NAME}")))
    }

    /// The folder's own lock: another Tine process may change it too.
    fn alone<T>(&self, change: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
        let mut open = fs::OpenOptions::new();
        let file = (open.create(true).truncate(false).write(true)).open(self.dir.join(LOCK))?;
        match file.lock() {
            // A folder without file locks: this process's turn is all there is.
            Err(error) if error.kind() != io::ErrorKind::Unsupported => return Err(error),
            _ => {}
        }
        change()
    }
}

/// The graphs with kept texts under app data `data`, by graph id.
pub fn kept_graphs(data: &Path) -> io::Result<Vec<String>> {
    let mut graphs = vec![];
    for graph in entries(&data.join(FOLDER))? {
        let graph = graph?;
        let texts = entries(&graph.path())?;
        if (texts.into_iter()).any(|entry| entry.map_or(true, |entry| is_text(&entry))) {
            graphs.push(graph.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(graphs)
}

/// The kept texts follow their graph from id `old` to `new`, beside what is
/// there: no two texts share a name. A text that could not go stays. What
/// this process still holds goes first: it needs no folder.
pub fn move_kept(data: &Path, old: &str, new: &str) -> io::Result<()> {
    let _turn = turn();
    let at = |graph| Kept {
        dir: data.join(FOLDER).join(graph),
    };
    let (old, new) = (at(old), at(new));
    let held = old.held(std::mem::take);
    new.held(|there| there.extend(held));
    let (old, new) = (old.dir, new.dir);
    let texts = entries(&old)?.into_iter().collect::<io::Result<Vec<_>>>()?;
    let texts: Vec<_> = texts.into_iter().filter(is_text).collect();
    if texts.is_empty() {
        return Ok(());
    }
    durability::create_dir_all_with_sync(&new, durability::sync_private_directory)?;
    for text in texts {
        tine_files::no_replace::move_file_noreplace(&text.path(), &new.join(text.file_name()))?;
    }
    durability::sync_private_directory(&new)
}

fn is_text(entry: &fs::DirEntry) -> bool {
    entry.file_name().to_string_lossy().ends_with(NAME)
}

fn entries(dir: &Path) -> io::Result<Vec<io::Result<fs::DirEntry>>> {
    match fs::read_dir(dir) {
        Ok(entries) => Ok(entries.collect()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(vec![]),
        Err(error) => Err(error),
    }
}

fn read(path: &Path) -> io::Result<Body> {
    let damaged = |()| io::Error::from(io::ErrorKind::InvalidData);
    super::drafts::open_kept(&fs::read(path)?).map_err(damaged)
}

//! Which graph a thing that Tine keeps outside the graph belongs to.
//!
//! The device settings hold a list `graphs`: per graph its [`GraphKey`], the
//! folder it is in, its `logseq/tine-graph-id`, and the file system's number of
//! that folder. The key is the path the graph had when its entry was made, so
//! what an earlier Tine kept is found under its old name. It never changes and is
//! never looked up on the disk; every name of a store is made from it.
//!
//! **Which graph is in a folder** ([`Folder::graph`]): the one whose id and folder
//! number are both this folder's, when that folder left the graph's place on the same
//! disk; else the one at this place, unless both its id and its number are known to be
//! others; else a new one. What is missing or cannot be told never speaks against a graph.
//!
//! **Failure.** Without a list a graph has the key made from its path, so one that was
//! never moved finds everything. An entry that is not understood is left as it is.
//!
//! **Cost.** [`Folder::read`] is one small file and one metadata probe; a folder that
//! was renamed also probes the place it left. Nothing here reads or writes the
//! settings file, or writes into the graph.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tine_base::graph_paths::ios_container_parts;
use tine_files::root_binding::folder_number;
use tine_store::Store;

/// The name of a graph on this device. Only this module makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphKey(String);

impl GraphKey {
    /// The key as text, for a setting or a record that belongs to the graph.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether a record that states the folder `named` is this graph's. On iOS an
    /// earlier Tine stated the app's container of that day.
    pub fn is_stated_by(&self, named: &str) -> bool {
        named == self.0 || is_container_rebase(named, &self.0)
    }

    /// A file name: the key's last folder, readable, and the `hash` that tells it.
    fn name(&self, kept: fn(char) -> bool, hash: &str) -> String {
        let path = Path::new(self.0.split("//").next().unwrap_or_default());
        let name = path.file_name().and_then(|name| name.to_str());
        let label = name.unwrap_or("graph").replace(|c| !kept(c), "_");
        format!("{label}-{hash}")
    }

    /// The name of its session, unsaved texts, seen record and launch checkpoint.
    pub fn id(&self) -> String {
        let hash = crate::graph_hash(Path::new(&self.0));
        self.name(|c| c.is_ascii_alphanumeric(), &format!("{hash:016x}"))
    }

    /// The name of its backups and of its conflict ledger.
    pub fn backups(&self) -> String {
        let digest = format!("{:x}", Sha256::digest(self.0.as_bytes()));
        self.name(|c| c.is_alphanumeric() || c == '-', &digest[..32])
    }

    /// Whose a thing is that is kept under a name; `names` says whether a key makes that name.
    /// It is the graph with that key; else the graph now in the folder of that name, a known one
    /// or one of `folders`. With it, the key that made the name.
    pub fn whose(
        settings: &Value,
        folders: &[&str],
        names: impl Fn(&GraphKey) -> bool,
    ) -> Option<(Self, Entry)> {
        let keys = written(settings).map(|entry| entry.key);
        let paths = known(settings).chain(folders.iter().copied());
        let mut all = keys.chain(paths.map(str::to_owned)).map(Self);
        let under = all.find(|key| names(key))?;
        let found = written(settings).find(|entry| entry.key == under.0);
        let found = found.or_else(|| written(settings).find(|entry| entry.place == under.0));
        let graph = found.unwrap_or_else(|| Entry::new(&under.0));
        Some((under, graph))
    }
}

/// One graph on this device.
#[derive(Default, Serialize, Deserialize)]
pub struct Entry {
    key: String,
    /// Empty once another graph is there and nobody opened this one elsewhere.
    place: String,
    pub id: Option<String>,
    folder: Option<String>,
    /// What a newer Tine wrote here.
    #[serde(flatten)]
    more: serde_json::Map<String, Value>,
}

impl Entry {
    fn new(key: &str) -> Self {
        let mut new = Self::default();
        (new.key, new.place) = (key.into(), key.into());
        new
    }

    pub fn key(&self) -> GraphKey {
        GraphKey(self.key.clone())
    }

    /// Where it is. `None`: another graph is there now, and this one can be anywhere.
    pub fn place(&self) -> Option<&Path> {
        Some(Path::new(&self.place)).filter(|_| !self.place.is_empty())
    }

    /// The folder to call it by: where it is, or its first one.
    pub fn called(&self) -> String {
        let moved = !self.place.is_empty();
        if moved { &self.place } else { &self.key }.clone()
    }

    /// Its place as the system spells it now: on iOS in the app's container of today, by
    /// the rule of [`is_container_rebase`]. `None`: that cannot be told.
    fn place_now(&self) -> Option<PathBuf> {
        let place = self.place()?;
        match ios_container_parts(place).filter(|_| on_ios()) {
            Some((_, _, below)) => Some(documents()?.join(below.iter().collect::<PathBuf>())),
            None => Some(place.to_owned()),
        }
    }

    /// Whether the disk says that its folder is not at its place any more. No other
    /// error says so, and neither does an unknown place. A link there leads elsewhere.
    fn is_gone(&self) -> bool {
        self.place_now().is_some_and(|place| {
            std::fs::metadata(&place).map_or_else(
                |error| error.kind() == std::io::ErrorKind::NotFound,
                |_| Store::canonical_root(&place).is_ok_and(|real| real != place),
            )
        })
    }

    /// Whether it is not here: its folder is gone, or nobody knows where it is.
    pub fn is_missing(&self) -> bool {
        self.place().is_none() || self.is_gone()
    }

    /// Whether what is kept for it may be offered in the folder `at`: its own, or any once
    /// its own is gone. While nobody knows where it is, only one with its id.
    pub fn is_offered(&self, at: &Folder) -> bool {
        match self.place() {
            Some(place) => place == Path::new(&at.place) || self.is_gone(),
            None => self.id.is_some() && self.id == at.id,
        }
    }

    /// Whether the user took it off the list of graphs. Nothing else says that a graph
    /// is not wanted any more.
    pub fn is_given_up(&self, settings: &Value) -> bool {
        let other = |graph: &Value| graph["path"].as_str().is_some_and(|at| at != self.place);
        let listed = settings["known_graphs"].as_array();
        !self.place.is_empty() && listed.is_some_and(|all| all.iter().all(other))
    }

    /// Its folder was renamed, and is `at` now. A rename stays on its disk: that of its
    /// last place, or of the nearest folder above that there still is.
    fn went_to(&self, at: &Folder) -> bool {
        let same = self.id.is_some() && self.id == at.id && self.folder == at.number.1;
        let left =
            || self.is_gone() || folder_number(Path::new(&self.place)).unzip().1 != self.folder;
        let last = self.called();
        let near = || Path::new(&last).ancestors().find_map(folder_number);
        let moved = same && self.folder.is_some() && self.place != at.place && left();
        moved && near().unzip().0 == at.number.0
    }

    /// Nothing that is known says that the folder at its place is another graph's.
    fn can_be(&self, at: &Folder) -> bool {
        let may = |a: &Option<String>, b: &_| a.is_none() || Option::is_none(b) || a == b;
        may(&self.id, &at.id) || may(&self.folder, &at.number.1)
    }
}

/// What a folder says about its graph.
pub struct Folder {
    pub place: String,
    /// `None`: there is no id, or it cannot be read.
    pub id: Option<String>,
    /// Its disk now, and its lasting number there ([`folder_number`]).
    number: (Option<u64>, Option<String>),
}

impl Folder {
    /// The canonical folder `root`.
    pub fn read(root: &Path) -> Self {
        let id = Store::read_link_identity_at(root).ok().flatten();
        let number = folder_number(root).unzip();
        let place = root.to_string_lossy().into_owned();
        Self { place, id, number }
    }

    /// Whether the graph here has no id and may get one at an opening. Not under Git with a
    /// remote, or when Git cannot say: there a sync makes it, or Copy link, since two
    /// devices that each committed one would have to be merged by hand.
    pub fn may_get_id(&self) -> bool {
        let repo = crate::git_open::discover(Path::new(&self.place));
        let alone = repo.and_then(|repo| Ok(repo.remotes()?.is_empty()));
        self.id.is_none() && alone.unwrap_or_else(|e| e.code() == git2::ErrorCode::NotFound)
    }

    /// The graph in this folder, and the other place it was in when it moved outside
    /// Tine. A graph with no entry gets a key nobody has: its path, and where that is
    /// taken its own id, so that no write has to remember it.
    pub fn graph(&self, settings: &Value) -> (GraphKey, Option<PathBuf>) {
        let mut all: Vec<_> = written(settings).collect();
        // The graph known in this very place comes before one of an earlier container.
        all.sort_by_key(|entry| entry.place != self.place);
        let is_at = |place: &str| place == self.place || is_container_rebase(place, &self.place);
        let here = |entry: &&Entry| is_at(&entry.place) && entry.can_be(self);
        let renamed = all.iter().find(|entry| entry.went_to(self));
        if let Some(entry) = renamed.or_else(|| all.iter().find(here)) {
            let was = Some(&entry.place).filter(|was| !was.is_empty() && **was != self.place);
            return (entry.key(), was.map(PathBuf::from));
        }
        // On iOS the names were made from the path in the app's earlier container.
        let earlier = known(settings).find(|path| is_container_rebase(path, &self.place));
        let mut key = earlier.unwrap_or(&self.place).to_owned();
        // The number tells copies apart, which have one id.
        let mut own = self.id.iter().chain(&self.number.1);
        while all.iter().any(|entry| entry.key == key) {
            key = format!("{key}//{}", own.next().map_or("", String::as_str));
        }
        (GraphKey(key), None)
    }

    /// The graph `key` is in this folder, and no other graph is. Answers the place it
    /// left. A part of the one settings write of an open or a move. A graph that was here before
    /// keeps its id: nobody knows where it is. The graphs that only an earlier Tine's list
    /// names get their entry, so that one taken off that list is still known.
    pub fn arrive(&self, settings: &mut Value, key: &GraphKey) -> Option<String> {
        let mut entries: Vec<_> = written(settings).collect();
        let before = entries.len();
        for path in known(settings) {
            if !entries.iter().any(|at| at.key == path || at.place == path) {
                entries.push(Entry::new(path));
            }
        }
        if entries.iter().all(|entry| entry.key != key.0) {
            entries.push(Entry::new(&key.0));
        }
        if settings["graphs"].is_null() {
            settings["graphs"] = json!([]);
        }
        let all = settings["graphs"].as_array_mut()?;
        all.extend(entries.drain(before..).map(|entry| json!(entry)));
        let mut left = self.place.clone();
        for written in all {
            let Ok(mut entry) = Entry::deserialize(&*written) else {
                continue;
            };
            if entry.key == key.0 {
                std::mem::swap(&mut entry.place, &mut left);
                entry.folder = self.number.1.clone().or(entry.folder);
                entry.id = self.id.clone().or(entry.id);
            } else if entry.place == self.place {
                entry.place.clear();
            }
            *written = json!(entry);
        }
        Some(left).filter(|left| *left != self.place)
    }
}

/// Whether both paths are one folder of this app's documents, before and after
/// iOS gave the app another container. Only there has the app one container at a time:
/// on any other system these are two folders.
fn is_container_rebase(old: &str, new: &str) -> bool {
    let parts = |path| ios_container_parts(Path::new(path));
    match (parts(old), parts(new)) {
        _ if !on_ios() => false,
        (Some((a, id, rel)), Some((b, next, other))) => a == b && id != next && rel == other,
        _ => false,
    }
}

#[cfg(not(test))]
fn on_ios() -> bool {
    cfg!(target_os = "ios")
}
/// The app's documents in its container of today, on iOS.
#[cfg(not(test))]
fn documents() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    std::fs::canonicalize(Path::new(&home).join("Documents")).ok()
}
#[cfg(test)]
use tests::{documents, on_ios};

/// Every folder that a graph is known to be in.
pub(crate) fn places(settings: &Value) -> impl Iterator<Item = String> + '_ {
    let places = written(settings).map(|entry| entry.place);
    let all = places.chain(known(settings).map(str::to_owned));
    all.filter(|place| !place.is_empty())
}

fn known(settings: &Value) -> impl Iterator<Item = &str> {
    let graphs = settings["known_graphs"].as_array().into_iter().flatten();
    graphs.filter_map(|graph| graph["path"].as_str())
}

fn written(settings: &Value) -> impl Iterator<Item = Entry> + '_ {
    let all = settings["graphs"].as_array().into_iter().flatten();
    all.filter_map(|entry| Entry::deserialize(entry).ok())
}

#[cfg(test)]
#[path = "register_tests.rs"]
pub(crate) mod tests;

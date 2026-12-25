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
//! was renamed also probes the place it left. No function here reads or writes the
//! settings file; [`Folder::identify`] alone writes, into the graph.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tine_base::graph_paths::ios_container_parts;
use tine_engine::link_identity::ensure_link_identity;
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

    /// Whether the disk says that its folder is not at its place any more. No other
    /// error says so, and neither does an unknown place. A link there leads elsewhere.
    pub fn is_gone(&self) -> bool {
        let place = Path::new(&self.place);
        match std::fs::metadata(place) {
            Err(error) => self.place().is_some() && error.kind() == std::io::ErrorKind::NotFound,
            Ok(_) => Store::canonical_root(place).is_ok_and(|real| real != place),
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

    /// Give the graph here, open in `store`, an id if it has none. Not under Git with a
    /// remote, or when Git cannot say: there a sync makes it, or Copy link, since two
    /// devices that each committed one would have to be merged by hand.
    pub fn identify(&self, store: &Store) -> Result<(), String> {
        let repo = crate::git_open::discover(Path::new(&self.place));
        let alone = repo.and_then(|repo| Ok(repo.remotes()?.is_empty()));
        let alone = alone.unwrap_or_else(|error| error.code() == git2::ErrorCode::NotFound);
        let made = (self.id.is_none() && alone).then(|| ensure_link_identity(store));
        made.transpose().map(drop)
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
}

/// Whether both paths are one folder of this app's documents, before and after
/// iOS gave the app another container.
fn is_container_rebase(old: &str, new: &str) -> bool {
    let parts = |path| ios_container_parts(Path::new(path));
    match (parts(old), parts(new)) {
        (Some((a, id, rel)), Some((b, next, other))) => a == b && id != next && rel == other,
        _ => false,
    }
}

fn known(settings: &Value) -> impl Iterator<Item = &str> {
    let graphs = settings["known_graphs"].as_array().into_iter().flatten();
    graphs.filter_map(|graph| graph["path"].as_str())
}

fn written(settings: &Value) -> impl Iterator<Item = Entry> + '_ {
    let all = settings["graphs"].as_array().into_iter().flatten();
    all.filter_map(|entry| Entry::deserialize(entry).ok())
}

/// The graph `key` is in this folder, and no other graph is. Answers the place it
/// left. A part of the one settings write of an open, a move, or the user's word
/// that the new graph here is the known graph `key`.
pub fn arrive(settings: &mut Value, key: &GraphKey, at: &Folder) -> Option<String> {
    let new = written(settings).all(|entry| entry.key != key.0);
    if settings["graphs"].is_null() {
        settings["graphs"] = json!([]);
    }
    let all = settings["graphs"].as_array_mut()?;
    all.extend(new.then(|| json!(Entry::new(&key.0))));
    let mut left = at.place.clone();
    for written in all {
        let Ok(mut entry) = Entry::deserialize(&*written) else {
            continue;
        };
        if entry.key == key.0 {
            std::mem::swap(&mut entry.place, &mut left);
            entry.folder = at.number.1.clone().or(entry.folder);
            entry.id = at.id.clone().or(entry.id);
        } else if entry.place == at.place {
            entry.place.clear();
            // The new graph was this one all along, and is not offered to it.
            entry.id.take_if(|_| entry.folder == at.number.1);
        }
        *written = json!(entry);
    }
    Some(left).filter(|left| *left != at.place)
}

/// Every graph these device settings know. After those with an entry come the keys
/// that the known graphs would have with none.
pub fn entries(settings: &Value) -> impl Iterator<Item = Entry> + '_ {
    written(settings).chain(known(settings).map(Entry::new))
}

/// Whose a store is that the graph in the folder `here` does not use: the graph whose key
/// `names` it; with no entry, whoever is in the folder that named it (one known, `here`,
/// or `from`, which the store itself states). `None`: it is not to be offered `here`,
/// because that graph may be alive elsewhere, or nobody can say which one it was.
pub fn offered(
    settings: &Value,
    [here, from]: [&str; 2],
    names: impl Fn(&GraphKey) -> bool,
) -> Option<Entry> {
    let mut all = entries(settings).chain([here, from].map(Entry::new));
    let owner = all.find(|entry| names(&entry.key()))?;
    (owner.place == here || owner.is_gone()).then_some(owner)
}

#[cfg(test)]
#[path = "register_tests.rs"]
pub(crate) mod tests;

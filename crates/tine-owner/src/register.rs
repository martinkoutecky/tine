//! Which graph a thing that Tine keeps outside the graph belongs to.
//!
//! The device settings hold a list `graphs`: per graph its [`GraphKey`], the
//! folder it is in, its `logseq/tine-graph-id`, and the file system's number of
//! that folder. The key is the path the graph had when its entry was made, so
//! what an earlier Tine kept is found under its old name. It never changes and is
//! never looked up on the disk; every name of a store is made from it.
//!
//! **A folder is a known graph** when two of place, id and folder number agree
//! ([`Folder::graph`]). What cannot be told (an unreadable id, a file system without lasting
//! numbers) does not speak against the graph at its own place.
//!
//! **Failure.** Settings that are missing or damaged answer with the keys made
//! from the paths, so a graph that was never moved finds everything.
//!
//! **Cost.** [`Folder::read`] is one small file and one metadata probe; a folder
//! new to Tine with a known id also probes the places of the graphs with that id.
//! No function here reads or writes the settings file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tine_base::graph_paths::is_container_rebase;
use tine_files::root_binding::folder_number;
use tine_store::{link_identity::LinkProbe, Store};

/// The name of a graph on this device. Only this module makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphKey(String);

impl GraphKey {
    /// The key as text, for a setting or a record that belongs to the graph.
    pub fn as_str(&self) -> &str {
        &self.0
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
        let (key, place) = (key.to_owned(), key.to_owned());
        Self {
            key,
            place,
            ..Self::default()
        }
    }

    pub fn key(&self) -> GraphKey {
        GraphKey(self.key.clone())
    }

    /// The folder to call it by: where it is, or its first one.
    pub fn called(&self) -> String {
        let moved = !self.place.is_empty();
        if moved { &self.place } else { &self.key }.clone()
    }

    /// Whether nothing is at its place any more. A link there leads to another place.
    pub fn is_gone(&self) -> bool {
        let place = Path::new(&self.place);
        Store::canonical_root(place).map_or(true, |real| real != place)
    }

    fn is_at(&self, place: &str) -> bool {
        self.place == place || is_container_rebase(&self.place, place)
    }

    fn is_in(&self, at: &Folder) -> bool {
        // `None`: cannot be told.
        let id = at.id.as_ref().ok().map(|id| id.is_some() && *id == self.id);
        let folder = self.folder.as_ref().zip(at.number.as_ref());
        let folder = folder.map(|(known, now)| known == now);
        if self.is_at(&at.place) {
            return id != Some(false) || folder != Some(false);
        }
        let left = || self.is_gone() || folder_number(Path::new(&self.place)) != self.folder;
        id == Some(true) && folder == Some(true) && left()
    }
}

/// What a folder says about its graph.
pub struct Folder {
    pub place: String,
    /// An error: there is an id, but it cannot be read.
    pub id: Result<Option<String>, String>,
    number: Option<String>,
}

impl Folder {
    /// The canonical folder `root`.
    pub fn read(root: &Path) -> Self {
        let id = Store::read_link_identity_at(root, LinkProbe::Identity).identity;
        let (place, number) = (root.to_string_lossy().into_owned(), folder_number(root));
        Self { place, id, number }
    }

    /// The graph in this folder, and the other place it was in when it moved outside
    /// Tine. A graph with no entry gets the first key nobody has.
    pub fn graph(&self, settings: &Value) -> (GraphKey, Option<PathBuf>) {
        let mut all = written(settings);
        // The graph known in this very place comes first.
        all.sort_by_key(|entry| !entry.is_at(&self.place));
        if let Some(entry) = all.iter().find(|entry| entry.is_in(self)) {
            let was = (entry.place != self.place).then(|| entry.place.clone().into());
            return (entry.key(), was);
        }
        // On iOS the names were made from the path in the app's earlier container.
        let earlier = known(settings).find(|path| is_container_rebase(path, &self.place));
        let key = earlier.unwrap_or(&self.place);
        // No entry ever goes, so the next number is free.
        let of = |entry: &&Entry| entry.key.split("//").next() == Some(key);
        let key = match all.iter().filter(of).count() {
            0 => key.to_owned(),
            n => format!("{key}//{}", n + 1),
        };
        (GraphKey(key), None)
    }
}

fn known(settings: &Value) -> impl Iterator<Item = &str> {
    let graphs = settings["known_graphs"].as_array().into_iter().flatten();
    graphs.filter_map(|graph| graph["path"].as_str())
}

fn written(settings: &Value) -> Vec<Entry> {
    serde_json::from_value(settings["graphs"].clone()).unwrap_or_default()
}

/// The graph `key` is in this folder, and no other graph is. Answers the place it
/// left. A part of the one settings write of an open, a move, or the user's word
/// that the new graph here is the known graph `key`.
pub fn arrive(settings: &mut Value, key: &GraphKey, at: &Folder) -> Option<String> {
    let mut all = written(settings);
    if all.iter().all(|entry| entry.key != key.0) {
        all.push(Entry::new(&key.0));
    }
    let mut left = at.place.clone();
    for entry in &mut all {
        if entry.key == key.0 {
            std::mem::swap(&mut entry.place, &mut left);
            entry.folder = at.number.clone().or(entry.folder.take());
            entry.id = at.id.clone().unwrap_or(entry.id.take());
        } else if entry.place == at.place {
            entry.place.clear();
            // The new graph was this one all along, and is not offered to it.
            entry.id.take_if(|id| at.id == Ok(Some(id.clone())));
        }
    }
    settings["graphs"] = serde_json::json!(all);
    Some(left).filter(|left| *left != at.place)
}

/// Every graph these device settings know. After those with an entry come the keys
/// that the known graphs, and a graph in the folder `at`, would have with none.
pub fn entries<'a>(settings: &'a Value, at: Option<&'a str>) -> impl Iterator<Item = Entry> + 'a {
    let unwritten = known(settings).chain(at).map(Entry::new);
    written(settings).into_iter().chain(unwritten)
}

#[cfg(test)]
#[path = "register_tests.rs"]
pub(crate) mod tests;

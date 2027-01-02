//! Arrangements that have a name (chapter 10, "Workspaces"; design/17, H5): what is kept of each, asleep or not. Which window
//! has one, and when one is put away, `Arrangements` decides.
use crate::arrangement::{Arrangement, Kept};
use page::name_key;
use serde::{Deserialize, Serialize};
use store::outside::Own;
use ts_rs::TS;

/// Where they lie in the drawer.
const FILE: &str = "workspaces";
/// What could not be read is laid there, and not written over.
const UNREAD: &str = "workspaces-unread";
/// So many pages are remembered as the last visited.
const RECENT: usize = 30;

/// Names of pages that have changed together: the old ones and the new.
pub(crate) type Renamed = [(String, String)];

/// For the list one chooses from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct Workspace {
    #[ts(type = "number")]
    pub key: u64,
    pub name: String,
    /// In a window, this one or another.
    pub is_open: bool,
}

/// All of this graph, the one used last first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct Workspaces {
    /// That of this window.
    #[ts(type = "number | null")]
    pub here: Option<u64>,
    pub all: Vec<Workspace>,
}

/// What a window wants with them. `first`: what its arrangement is called from then on if it has no name.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, TS)]
pub enum WorkspaceWish {
    /// What is open here has this name from now on.
    Name(String),
    /// Another one, with nothing in it yet. Answered by `ToWindow::Woken`.
    New { name: String, first: String },
    /// Answered by `ToWindow::Woken`; if it is in another window, that one comes to the front.
    Go {
        #[ts(type = "number")]
        to: u64,
        first: String,
    },
    Rename {
        #[ts(type = "number")]
        key: u64,
        name: String,
    },
    /// A window that has it keeps what is open there, without a name.
    Delete(#[ts(type = "number")] u64),
}

/// The window has this one now.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct Woken {
    #[ts(type = "number")]
    pub key: u64,
    /// The one it had before; `None`: that is not kept.
    #[ts(type = "number | null")]
    pub left: Option<u64>,
    /// `None`: it is new.
    pub arrangement: Option<Arrangement>,
    /// It was put away before this start of Tine.
    pub is_from_before: bool,
    /// What it has missed, one after the other; …
    #[ts(as = "Vec<Vec<(page::PageName, page::PageName)>>")]
    pub renamed: Vec<Vec<(String, String)>>,
    /// … up to this one of this run (`News::Renamed`).
    pub renames: u64,
    #[ts(as = "Vec<page::PageName>")]
    pub recent: Vec<String>,
}

/// The pages visited last, the latest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Recent {
    pub(crate) pages: Vec<String>,
    /// Those of them that had a file when that was looked at last: if one has none any more, it was deleted.
    #[serde(default)]
    filed: Vec<String>,
}

impl Recent {
    pub(crate) fn of(pages: Vec<String>) -> Self {
        Recent { pages, filed: vec![] }
    }
    pub(crate) fn visited(&mut self, page: String) {
        self.pages.retain(|other| *other != page);
        self.pages.insert(0, page);
        self.pages.truncate(RECENT);
    }
    pub(crate) fn deleted(&mut self, page: &str) {
        self.pages.retain(|other| other != page);
        self.filed.retain(|other| other != page);
    }
    /// All at once: of `A -> B` and `B -> C` each name follows one.
    pub(crate) fn renamed(&mut self, renamed: &Renamed) {
        for names in [&mut self.pages, &mut self.filed] {
            for name in names.iter_mut() {
                if let Some((_, new)) = renamed.iter().find(|(old, _)| old == name) {
                    name.clone_from(new);
                }
            }
            let mut seen = Vec::new();
            names.retain(|name| !seen.contains(name) && (seen.push(name.clone()), true).1);
        }
    }
    /// `has_file`: `None`, it is not known yet.
    pub(crate) fn notes_files(&mut self, has_file: &dyn Fn(&str) -> Option<bool>) {
        let now = self.pages.iter().filter(|page| has_file(page) == Some(true) || self.filed.contains(page));
        self.filed = now.cloned().collect();
    }
    pub(crate) fn without_deleted(&mut self, has_file: &dyn Fn(&str) -> Option<bool>) {
        let gone: Vec<_> = self.filed.iter().filter(|page| has_file(page) == Some(false)).cloned().collect();
        gone.iter().for_each(|page| self.deleted(page));
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub(crate) key: u64,
    pub(crate) name: String,
    /// As it was when it was put away last, and so the next three: while a window has it, they stand there.
    pub(crate) recent: Recent,
    /// An `Arrangement` as it was written: none is read before one goes there, and what a later Tine has written stays. `None`:
    /// there was none yet.
    layout: Option<String>,
    /// What it has missed.
    renamed: Vec<Vec<(String, String)>>,
    /// It was put away since the start: the stamps of its blocks hold.
    #[serde(skip)]
    is_of_now: bool,
}

/// An arrangement that was put away, to be used again.
pub(crate) struct Lay {
    pub(crate) arrangement: Option<Arrangement>,
    pub(crate) is_from_before: bool,
    pub(crate) renamed: Vec<Vec<(String, String)>>,
    pub(crate) recent: Recent,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Names {
    /// The key that was given last.
    last: u64,
    /// The one used last first.
    all: Vec<Entry>,
    /// What there was could not be read and was laid aside; till somebody has been told.
    #[serde(skip)]
    is_unread: bool,
}

impl Names {
    pub(crate) fn read(own: &Own) -> Self {
        let Some(bytes) = own.remembered(FILE) else { return Names::default() };
        serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            let _ = own.remember(UNREAD, &bytes);
            Names { is_unread: true, ..Names::default() }
        })
    }
    /// Once.
    pub(crate) fn tells_unread(&mut self) -> bool {
        std::mem::take(&mut self.is_unread)
    }
    pub(crate) fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("it is JSON")
    }
    /// Answers whether that could be done.
    pub(crate) fn write(own: &Own, bytes: &[u8]) -> bool {
        own.remember(FILE, bytes).is_ok()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.all.iter()
    }
    pub(crate) fn all(&mut self) -> impl Iterator<Item = &mut Entry> {
        self.all.iter_mut()
    }
    pub(crate) fn get(&mut self, key: u64) -> Option<&mut Entry> {
        self.all.iter_mut().find(|one| one.key == key)
    }
    pub(crate) fn begin(&mut self, name: &str, recent: Recent) -> u64 {
        self.last += 1;
        let (key, name) = (self.last, self.free(name, None));
        self.all.insert(0, Entry { key, name, recent, layout: None, renamed: vec![], is_of_now: true });
        key
    }
    pub(crate) fn rename(&mut self, key: u64, name: &str) {
        let name = self.free(name, Some(key));
        if let Some(one) = self.get(key) {
            one.name = name;
        }
    }
    pub(crate) fn delete(&mut self, key: u64) {
        self.all.retain(|one| one.key != key);
    }
    /// The name, or the next one that no other has: "Default 2". The window has asked before; this is for two windows at once.
    fn free(&self, name: &str, of: Option<u64>) -> String {
        let name = name.trim();
        let is_free = |name: &str| !self.all.iter().any(|o| Some(o.key) != of && name_key(&o.name) == name_key(name));
        let others = (2..).map(|n| format!("{name} {n}"));
        std::iter::once(name.to_owned()).chain(others).find(|name| is_free(name)).expect("there are more numbers")
    }

    /// Nothing else that is kept for it says how it was left.
    pub(crate) fn lay(&mut self, key: u64, arrangement: &Arrangement, missed: Vec<Vec<(String, String)>>, now: bool) {
        if let Some(one) = self.get(key) {
            one.layout = Some(serde_json::to_string(arrangement).expect("it is JSON"));
            (one.renamed, one.is_of_now) = (missed, now);
        }
    }
    /// It is the one used last now. `None`: there is none of this key, or this Tine can't read it; then nothing has changed.
    pub(crate) fn wake(&mut self, key: u64) -> Option<Lay> {
        let at = self.all.iter().position(|one| one.key == key)?;
        let one = &self.all[at];
        let arrangement = match &one.layout {
            Some(text) => Some(Kept::read(text, !one.is_of_now)?),
            None => None,
        };
        let (is_from_before, renamed, recent) = (!one.is_of_now, one.renamed.clone(), one.recent.clone());
        let one = self.all.remove(at);
        self.all.insert(0, one);
        Some(Lay { arrangement, is_from_before, renamed, recent })
    }
    /// Those that a window has follow there; what is kept of them here follows too, in case that is lost.
    pub(crate) fn renamed(&mut self, renamed: &Renamed) {
        for one in &mut self.all {
            one.recent.renamed(renamed);
            one.renamed.push(renamed.to_vec());
        }
    }
}

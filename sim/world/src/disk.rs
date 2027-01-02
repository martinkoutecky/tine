//! The drives: what stands in files and folders now, and what of it would be left after a loss of power.
//! One tree of names from `/`; a volume is a folder with settings of its own. Nothing here knows of programs or of
//! chance: who asks, and what is chosen, comes from `run.rs`.

use crate::calls::{Kind, Listed, Make, Open, Rename, Stat};
use crate::errno::*;
use crate::settings::{Accents, Fold, Longest, NamesLost, Numbers, Settings};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Error, Result};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use unicode_normalization::UnicodeNormalization;

/// A file, folder or link, by its place in `Disk::nodes`, which is never given to another.
pub type Node = usize;
pub const ROOT: Node = 0;
type Name = Arc<str>;

pub fn fail<T>(number: i32) -> Result<T> {
    Err(Error::from_raw_os_error(number))
}

pub struct Disk {
    nodes: Vec<Item>,
    volumes: Vec<Volume>,
    /// Files with content that was not flushed.
    unflushed: BTreeSet<Node>,
    /// The time of day, set before each call.
    pub now: SystemTime,
    /// The call comes from another machine: what it changes is on that machine's medium.
    pub from_afar: bool,
    /// What the call changed, by folder and name.
    pub changed: Vec<(Node, Name)>,
    /// Old content the call destroyed in a file that had a name, and what of that file was on the medium.
    pub destroyed: Vec<(Vec<u8>, Vec<u8>)>,
}

struct Volume {
    root: Node,
    settings: Settings,
    /// Changes of names that are not on the medium, oldest first.
    waiting: Vec<Renaming>,
    used: u64,
    free_numbers: BTreeSet<u64>,
    next_number: u64,
    /// Pulled out.
    gone: bool,
}

struct Item {
    volume: usize,
    number: u64,
    is: Is,
    /// Where it is named now: folder and key.
    names: Vec<(Node, Name)>,
    modified: SystemTime,
    born: SystemTime,
    readable: bool,
    writable: bool,
    placeholder: Option<Placeholder>,
    /// How many hold it open.
    opened: u32,
}

/// A file of a cloud service whose content has not been fetched.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placeholder {
    Fails,
    ReadsEmpty,
}

enum Is {
    File(Content),
    Folder(Folder),
    Link(String),
}

#[derive(Default)]
struct Content {
    now: Vec<u8>,
    kept: Vec<u8>,
    /// What leads from `kept` to `now`.
    since: Vec<Change>,
    /// How many changes came before those, in the whole life of the file.
    settled: usize,
    /// A flush failed. The system forgets then that the content is not on the medium (Linux), so later flushes
    /// succeed and keep nothing, until the file is written anew from nothing.
    forgotten: bool,
}

#[derive(Clone)]
enum Change {
    Write(usize, Vec<u8>),
    Cut(usize),
}

/// Names by the key under which the drive takes two spellings for one.
#[derive(Default)]
struct Folder {
    now: BTreeMap<Name, Entry>,
    kept: BTreeMap<Name, Entry>,
}

#[derive(Clone)]
struct Entry {
    name: Name,
    node: Node,
}

/// One call's change of names. It is kept whole, unless the settings say otherwise.
struct Renaming {
    edits: Vec<Edit>,
    /// Kept only together with the first so many changes of that file, counted over its life.
    with: Option<(Node, usize)>,
}

#[derive(Clone)]
struct Edit {
    folder: Node,
    key: Name,
    entry: Option<Entry>,
}

/// What a path leads to: a name in a folder, taken or not.
struct Spot {
    folder: Node,
    name: Name,
    key: Name,
    node: Option<Node>,
}

impl Change {
    fn apply(&self, to: &mut Vec<u8>) {
        match self {
            Change::Cut(len) => to.resize(*len, 0),
            Change::Write(at, bytes) => {
                if to.len() < at + bytes.len() {
                    to.resize(at + bytes.len(), 0);
                }
                to[*at..at + bytes.len()].copy_from_slice(bytes);
            }
        }
    }
}

impl Content {
    fn keep(&mut self) {
        self.kept.clone_from(&self.now);
        self.settled += self.since.len();
        self.since.clear();
    }

    /// All that may stand on the medium after a loss of power: everything, nothing, everything but one change,
    /// everything up to one, the last of these by half, or the full length with zeros. The pieces are as small as the
    /// writes; a real drive tears at 4096 bytes, and the files here are miniatures.
    fn after_loss(&self) -> Vec<Vec<u8>> {
        let open = &self.since;
        let mut all = vec![self.now.clone()];
        let mut add = |content: Vec<u8>| {
            if !all.contains(&content) {
                all.push(content);
            }
        };
        add(self.kept.clone());
        let mut so_far = self.kept.clone();
        let mut zeros = self.kept.clone();
        for (i, change) in open.iter().enumerate() {
            // of very many writes, the first and the last few
            if (4..open.len().saturating_sub(4)).contains(&i) {
                change.apply(&mut so_far);
                continue;
            }
            if let Change::Write(at, bytes) = change {
                let mut half = so_far.clone();
                Change::Write(*at, bytes[..bytes.len() / 2].to_vec()).apply(&mut half);
                add(half);
            }
            let mut without = so_far.clone();
            open[i + 1..].iter().for_each(|c| c.apply(&mut without));
            add(without);
            change.apply(&mut so_far);
            add(so_far.clone());
        }
        for change in open {
            match change {
                Change::Write(at, bytes) => Change::Write(*at, vec![0; bytes.len()]).apply(&mut zeros),
                cut => cut.apply(&mut zeros),
            }
        }
        add(zeros);
        all
    }
}

impl Disk {
    pub fn new(now: SystemTime) -> Disk {
        let mut disk = Disk {
            nodes: Vec::new(),
            volumes: Vec::new(),
            unflushed: BTreeSet::new(),
            now,
            from_afar: false,
            changed: Vec::new(),
            destroyed: Vec::new(),
        };
        disk.new_volume(Settings::plain());
        disk
    }

    // Volumes

    fn new_volume(&mut self, settings: Settings) -> Node {
        let volume = self.volumes.len();
        let root = self.nodes.len();
        self.volumes.push(Volume {
            root,
            settings,
            waiting: Vec::new(),
            used: 0,
            free_numbers: BTreeSet::new(),
            next_number: 2,
            gone: false,
        });
        self.new_node(volume, Is::Folder(Folder::default()))
    }

    /// A new, empty drive at this path, which must be free, in a folder that exists. `/` only gets new settings.
    pub fn mount(&mut self, path: &str, settings: Settings) -> Result<()> {
        if path == "/" {
            self.volumes[0].settings = settings;
            return Ok(());
        }
        let spot = self.free_spot(path)?;
        let root = self.new_volume(settings);
        self.name_root(spot, root);
        Ok(())
    }

    /// Pulled out: the path is free, and open files on it fail. What was not flushed is lost as by a loss of power.
    /// Gives the volume, for `mount_again`.
    pub fn unmount(&mut self, path: &str, choose: &mut dyn FnMut(usize) -> usize) -> Result<usize> {
        let spot = self.find(path, false)?;
        let Some(volume) = spot.node.and_then(|n| self.volumes.iter().position(|v| v.root == n)) else {
            return fail(EINVAL);
        };
        self.lose_power(volume, choose);
        self.volumes[volume].gone = true;
        self.set_name(spot.folder, &spot.key, None);
        self.folder_mut(spot.folder).kept.remove(&spot.key);
        Ok(volume)
    }

    /// Files that were open before stay dead only as long as the volume is out.
    pub fn mount_again(&mut self, path: &str, volume: usize) -> Result<()> {
        let spot = self.free_spot(path)?;
        self.volumes[volume].gone = false;
        self.name_root(spot, self.volumes[volume].root);
        Ok(())
    }

    fn name_root(&mut self, spot: Spot, root: Node) {
        let entry = Entry { name: spot.name, node: root };
        self.set_name(spot.folder, &spot.key, Some(entry.clone()));
        self.folder_mut(spot.folder).kept.insert(spot.key, entry);
    }

    pub fn volumes(&self) -> std::ops::Range<usize> {
        0..self.volumes.len()
    }

    pub fn settings(&self, volume: usize) -> &Settings {
        &self.volumes[volume].settings
    }

    pub fn settings_mut(&mut self, volume: usize) -> &mut Settings {
        &mut self.volumes[volume].settings
    }

    pub fn volume_of(&self, node: Node) -> usize {
        self.nodes[node].volume
    }

    /// The volume a path lies on, as far as the path exists.
    pub fn volume_at(&self, path: &str) -> usize {
        let mut volume = 0;
        let mut node = ROOT;
        for part in path.split('/').filter(|p| !p.is_empty()) {
            let Is::Folder(folder) = &self.nodes[node].is else {
                break;
            };
            let Some(entry) = self.key(volume, part).ok().and_then(|(_, key)| folder.now.get(&key)) else {
                break;
            };
            node = entry.node;
            volume = self.nodes[node].volume;
        }
        volume
    }

    // Names

    fn new_node(&mut self, volume: usize, is: Is) -> Node {
        let v = &mut self.volumes[volume];
        let number = v.free_numbers.pop_first().unwrap_or_else(|| {
            v.next_number += 1;
            v.next_number - 1
        });
        let time = self.file_time(volume);
        self.nodes.push(Item {
            volume,
            number,
            is,
            names: Vec::new(),
            modified: time,
            born: time,
            readable: true,
            writable: true,
            placeholder: None,
            opened: 0,
        });
        self.nodes.len() - 1
    }

    fn file_time(&self, volume: usize) -> SystemTime {
        let since = self.now.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_nanos() as u64;
        let step = self.volumes[volume].settings.time_step.as_nanos() as u64;
        SystemTime::UNIX_EPOCH + Duration::from_nanos(since - since % step.max(1))
    }

    /// The name as the drive keeps it, and the key by which it finds it.
    fn key(&self, volume: usize, name: &str) -> Result<(Name, Name)> {
        let s = &self.volumes[volume].settings;
        let mut name = name;
        if s.windows_names {
            name = name.trim_end_matches(['.', ' ']);
            if name.is_empty() || name.contains([':', '<', '>', '"', '|', '?', '*', '\\']) {
                return fail(EINVAL);
            }
        }
        let long = match s.longest_name {
            Longest::Bytes(most) => name.len() > most,
            Longest::Utf16(most) => name.encode_utf16().count() > most,
        };
        if long {
            return fail(ENAMETOOLONG);
        }
        let kept: Name = match s.accents {
            Accents::Decomposed => name.nfd().collect::<String>().into(),
            _ => name.into(),
        };
        if s.fold == Fold::No && s.accents == Accents::Differ {
            return Ok((kept.clone(), kept));
        }
        let mut key = match s.fold {
            Fold::No => name.to_string(),
            Fold::Letters => name
                .chars()
                .map(|c| {
                    let mut up = c.to_uppercase();
                    if up.len() == 1 { up.next().unwrap() } else { c }
                })
                .collect(),
            Fold::Full => name.to_uppercase().to_lowercase(),
        };
        if s.accents != Accents::Differ {
            key = key.nfd().collect();
        }
        Ok((kept, key.into()))
    }

    fn folder(&self, node: Node) -> Result<&Folder> {
        match &self.nodes[node].is {
            Is::Folder(folder) => Ok(folder),
            _ if self.volumes[self.nodes[node].volume].settings.windows_names => fail(ENOENT),
            _ => fail(ENOTDIR),
        }
    }

    fn folder_mut(&mut self, node: Node) -> &mut Folder {
        match &mut self.nodes[node].is {
            Is::Folder(folder) => folder,
            _ => unreachable!("only folders have names in them"),
        }
    }

    /// Follows a path from `/`, through links on the way, and in the last place if `follow`.
    fn find(&self, path: &str, follow: bool) -> Result<Spot> {
        let mut rest: Vec<&str> = parts(path).collect();
        let mut at = ROOT;
        let mut links = 0;
        while let Some(part) = rest.pop() {
            if part == ".." {
                self.folder(at)?;
                at = self.nodes[at].names.first().map_or(ROOT, |n| n.0);
                continue;
            }
            let folder = self.folder(at)?;
            let (name, key) = self.key(self.nodes[at].volume, part)?;
            let node = folder.now.get(&key).map(|e| e.node);
            let last = rest.is_empty();
            match node.map(|n| &self.nodes[n].is) {
                None if !last => return fail(ENOENT),
                Some(Is::Link(target)) if !last || follow => {
                    links += 1;
                    if links > 40 {
                        return fail(ELOOP);
                    }
                    if target.starts_with('/') {
                        at = ROOT;
                    }
                    rest.extend(parts(target));
                }
                _ if last => {
                    return Ok(Spot { folder: at, name, key, node });
                }
                _ => at = node.unwrap(),
            }
        }
        // the path named a folder by `/` or `..`
        let name = "".into();
        Ok(match self.nodes[at].names.first() {
            Some((folder, key)) => Spot { folder: *folder, name, key: key.clone(), node: Some(at) },
            None => Spot { folder: ROOT, name, key: "".into(), node: Some(at) },
        })
    }

    pub fn node_at(&self, path: &str, follow: bool) -> Result<Node> {
        self.find(path, follow)?.node.map_or(fail(ENOENT), Ok)
    }

    /// Does the way to this path end outside of the folder?
    pub fn leads_out(&self, top: Node, path: &str, follow: bool) -> bool {
        let out = |node| self.path_below(top, node).is_none();
        self.find(path, follow).is_ok_and(|spot| spot.node.map_or(out(spot.folder), out))
    }

    fn free_spot(&self, path: &str) -> Result<Spot> {
        let spot = self.find(path, false)?;
        match spot.node {
            Some(_) => fail(EEXIST),
            None if !self.nodes[spot.folder].writable => fail(EACCES),
            None => Ok(spot),
        }
    }

    /// The path from one folder down to a node, if it lies below it. A file of several names (after a torn rename too)
    /// may have some that lead nowhere any more.
    pub fn path_below(&self, top: Node, node: Node) -> Option<String> {
        if node == top {
            return Some(String::new());
        }
        self.nodes[node].names.iter().find_map(|(folder, key)| {
            let name = &self.folder(*folder).ok()?.now.get(key)?.name;
            Some(self.path_below(top, *folder)? + "/" + name)
        })
    }

    fn set_name(&mut self, folder: Node, key: &Name, entry: Option<Entry>) -> Option<Node> {
        if let Some(e) = &entry {
            self.nodes[e.node].names.push((folder, key.clone()));
        }
        let names = &mut self.folder_mut(folder).now;
        let old = match entry {
            Some(e) => names.insert(key.clone(), e),
            None => names.remove(key),
        }?;
        let names = &mut self.nodes[old.node].names;
        let i = names.iter().position(|(f, k)| *f == folder && k == key).expect("both ways are kept alike");
        names.remove(i);
        Some(old.node)
    }

    /// Every change of names goes through here.
    fn change_names(&mut self, edits: Vec<Edit>, with: Option<(Node, usize)>) {
        let volume = self.nodes[edits[0].folder].volume;
        let time = self.file_time(volume);
        let mut lost = Vec::new();
        for edit in &edits {
            let before = self.folder(edit.folder).ok().and_then(|f| f.now.get(&edit.key)).map(|e| e.name.clone());
            lost.extend(self.set_name(edit.folder, &edit.key, edit.entry.clone()));
            let name = edit.entry.as_ref().map(|e| e.name.clone()).or(before).unwrap_or_else(|| edit.key.clone());
            self.changed.push((edit.folder, name));
            self.nodes[edit.folder].modified = time;
        }
        for node in lost {
            if self.nodes[node].names.is_empty() {
                if let Is::File(content) = &self.nodes[node].is {
                    self.destroyed.push((content.now.clone(), content.kept.clone()));
                }
                self.release(node);
            }
        }
        self.volumes[volume].waiting.push(Renaming { edits, with });
        if self.from_afar || self.volumes[volume].settings.names_lost == NamesLost::Never {
            self.keep_names(volume, usize::MAX);
        }
    }

    /// Without a name and not open, a file is no more: its number and its space are free.
    fn release(&mut self, node: Node) {
        let item = &self.nodes[node];
        if !item.names.is_empty() || item.opened > 0 {
            return;
        }
        let v = &mut self.volumes[item.volume];
        if let Is::File(content) = &item.is {
            v.used -= content.now.len() as u64;
        }
        if v.settings.numbers == Numbers::Reused {
            v.free_numbers.insert(item.number);
        }
    }

    // What is on the medium

    fn keep_names(&mut self, volume: usize, first: usize) {
        let waiting = &mut self.volumes[volume].waiting;
        let kept: Vec<Renaming> = waiting.drain(..first.min(waiting.len())).collect();
        kept.into_iter().for_each(|r| self.keep_renaming(r));
    }

    fn keep_renaming(&mut self, renaming: Renaming) {
        if let Some((node, changes)) = renaming.with
            && let Is::File(content) = &mut self.nodes[node].is
        {
            let sure = changes.saturating_sub(content.settled);
            content.settled += sure;
            content.since.drain(..sure).for_each(|c| c.apply(&mut content.kept));
        }
        for edit in renaming.edits {
            let kept = &mut self.folder_mut(edit.folder).kept;
            match edit.entry {
                Some(entry) => kept.insert(edit.key, entry),
                None => kept.remove(&edit.key),
            };
        }
    }

    pub fn flush(&mut self, node: Node) {
        if let Is::File(content) = &mut self.nodes[node].is
            && !content.forgotten
        {
            content.keep();
            self.unflushed.remove(&node);
        }
        let volume = self.nodes[node].volume;
        if self.volumes[volume].settings.flush_keeps_names {
            self.keep_names(volume, usize::MAX);
        }
    }

    /// The medium refused the content.
    pub fn flush_failed(&mut self, node: Node) {
        if let Is::File(content) = &mut self.nodes[node].is {
            content.forgotten |= !content.since.is_empty();
        }
    }

    pub fn flush_folder(&mut self, path: &str) -> Result<()> {
        let folder = self.node_at(path, true)?;
        self.folder(folder)?;
        let volume = self.nodes[folder].volume;
        let v = &mut self.volumes[volume];
        if let Some(error) = v.settings.folder_flush {
            return if error == 0 { Ok(()) } else { fail(error) };
        }
        if v.settings.names_lost == NamesLost::Any {
            // only what stands in this folder, even of a rename from one folder to another
            for mut renaming in std::mem::take(&mut v.waiting) {
                let here = |e: &Edit| e.folder == folder;
                let edits: Vec<Edit> = renaming.edits.iter().filter(|e| here(e)).cloned().collect();
                renaming.edits.retain(|e| !here(e));
                if !renaming.edits.is_empty() {
                    self.volumes[volume].waiting.push(Renaming { edits: renaming.edits, with: renaming.with });
                }
                if !edits.is_empty() {
                    self.keep_renaming(Renaming { edits, with: renaming.with });
                }
            }
        } else if let Some(last) = v.waiting.iter().rposition(|r| r.edits.iter().any(|e| e.folder == folder)) {
            self.keep_names(volume, last + 1);
        }
        Ok(())
    }

    /// Everything stands on the medium as it is now.
    pub fn keep_all(&mut self) {
        self.volumes().for_each(|v| self.keep_names(v, usize::MAX));
        for node in std::mem::take(&mut self.unflushed) {
            if let Is::File(content) = &mut self.nodes[node].is {
                content.keep();
            }
        }
    }

    /// What was not flushed is kept, lost or kept in part, as `choose` says; 0 keeps all. No file may be open here
    /// but from other machines.
    pub fn lose_power(&mut self, volume: usize, choose: &mut dyn FnMut(usize) -> usize) {
        let waiting = std::mem::take(&mut self.volumes[volume].waiting);
        let touched: Vec<(Node, Name)> =
            waiting.iter().flat_map(|r| &r.edits).map(|e| (e.folder, e.key.clone())).collect();
        let settings = &self.volumes[volume].settings;
        let (tears, any) = (settings.rename_tears, settings.names_lost == NamesLost::Any);
        let mut newest_kept = match settings.names_lost {
            NamesLost::Newest => waiting.len() - choose(waiting.len() + 1),
            _ => waiting.len(),
        };
        let mut lost: BTreeSet<(Node, Name)> = BTreeSet::new();
        for renaming in waiting {
            let mut kept = renaming.edits.clone();
            if newest_kept == 0 || kept.iter().any(|e| lost.contains(&(e.folder, e.key.clone()))) {
                kept.clear();
            } else {
                newest_kept -= 1;
                let halves = if tears && kept.len() > 1 { kept.len() } else { 0 };
                match choose(if any { 2 + halves } else { 1 }) {
                    0 => {}
                    1 => kept.clear(),
                    one => kept = vec![kept.swap_remove(one - 2)],
                }
            }
            for e in &renaming.edits {
                if !kept.iter().any(|k| k.folder == e.folder && k.key == e.key) {
                    lost.insert((e.folder, e.key.clone()));
                }
            }
            if !kept.is_empty() {
                self.keep_renaming(Renaming { edits: kept, with: renaming.with });
            }
        }
        for (folder, key) in touched {
            let entry = self.folder(folder).ok().and_then(|f| f.kept.get(&key)).cloned();
            self.set_name(folder, &key, entry);
        }
        let root = self.volumes[volume].root;
        let unflushed: Vec<Node> = self.unflushed.iter().copied().filter(|n| self.nodes[*n].volume == volume).collect();
        for node in unflushed {
            self.unflushed.remove(&node);
            let named = self.path_below(root, node).is_some();
            let Is::File(content) = &mut self.nodes[node].is else {
                continue;
            };
            if named {
                let mut ways = content.after_loss();
                content.now = ways.swap_remove(choose(ways.len()));
            }
            content.keep();
            content.forgotten = false;
        }
        self.count_anew(volume);
    }

    /// After a loss of power files are back that were gone, and gone that were there.
    fn count_anew(&mut self, volume: usize) {
        let mut used = 0;
        let mut numbers = BTreeSet::new();
        for item in self.nodes.iter_mut().filter(|i| i.volume == volume) {
            if item.names.is_empty() && item.opened == 0 && item.number != 2 {
                continue;
            }
            if let Is::File(content) = &item.is {
                used += content.now.len() as u64;
            }
            if !numbers.insert(item.number) {
                item.number = numbers.last().unwrap().max(&self.volumes[volume].next_number) + 1;
                numbers.insert(item.number);
            }
        }
        let v = &mut self.volumes[volume];
        v.used = used;
        v.next_number = v.next_number.max(numbers.last().map_or(0, |n| n + 1));
        if v.settings.numbers == Numbers::Reused {
            v.free_numbers = (2..v.next_number).filter(|n| !numbers.contains(n)).collect();
        }
    }

    // Calls by path

    /// The open file counts as held until `close`.
    pub fn open(&mut self, path: &str, how: Open) -> Result<Node> {
        let spot = self.find(path, how.follow && how.make != Make::New)?;
        let node = match spot.node {
            Some(_) if how.make == Make::New => return fail(EEXIST),
            Some(node) => {
                let item = &self.nodes[node];
                match item.is {
                    Is::Link(_) => return fail(ELOOP),
                    Is::Folder(_) if how.write || how.make != Make::No => return fail(EISDIR),
                    _ if !item.readable || how.write && !item.writable => return fail(EACCES),
                    _ => {}
                }
                if how.write && how.empty {
                    self.truncate(node, 0);
                }
                node
            }
            None if how.make == Make::No => return fail(ENOENT),
            None if !self.nodes[spot.folder].writable => return fail(EACCES),
            None => self.add(&spot, Is::File(Content::default())),
        };
        self.nodes[node].opened += 1;
        Ok(node)
    }

    pub fn close(&mut self, node: Node, written: bool) {
        self.nodes[node].opened -= 1;
        if written && self.volumes[self.nodes[node].volume].settings.close_flushes {
            self.flush(node);
        }
        self.release(node);
    }

    fn add(&mut self, spot: &Spot, is: Is) -> Node {
        let node = self.new_node(self.nodes[spot.folder].volume, is);
        let entry = Entry { name: spot.name.clone(), node };
        self.change_names(vec![Edit { folder: spot.folder, key: spot.key.clone(), entry: Some(entry) }], None);
        node
    }

    pub fn make_folder(&mut self, path: &str) -> Result<()> {
        let spot = self.free_spot(path)?;
        self.add(&spot, Is::Folder(Folder::default()));
        Ok(())
    }

    pub fn make_link(&mut self, path: &str, target: &str) -> Result<()> {
        let spot = self.free_spot(path)?;
        self.add(&spot, Is::Link(target.into()));
        Ok(())
    }

    pub fn remove(&mut self, path: &str, folder: bool) -> Result<()> {
        let spot = self.find(path, false)?;
        let Some(node) = spot.node else {
            return fail(ENOENT);
        };
        if self.is_root(node) {
            return fail(EBUSY);
        }
        if !self.nodes[spot.folder].writable {
            return fail(EACCES);
        }
        match (&self.nodes[node].is, folder) {
            (Is::Folder(_), false) => return fail(EISDIR),
            (Is::Folder(f), true) if !f.now.is_empty() => return fail(ENOTEMPTY),
            (Is::File(_) | Is::Link(_), true) => return fail(ENOTDIR),
            _ => {}
        }
        self.change_names(vec![Edit { folder: spot.folder, key: spot.key, entry: None }], None);
        Ok(())
    }

    fn is_root(&self, node: Node) -> bool {
        self.volumes[self.nodes[node].volume].root == node
    }

    pub fn link(&mut self, file: &str, name: &str) -> Result<()> {
        let node = self.node_at(file, false)?;
        let spot = self.find(name, false)?;
        if spot.node.is_some() {
            return fail(EEXIST);
        }
        let volume = self.nodes[spot.folder].volume;
        if self.nodes[node].volume != volume {
            return fail(EXDEV);
        }
        if !self.nodes[spot.folder].writable {
            return fail(EACCES);
        }
        if matches!(self.nodes[node].is, Is::Folder(_)) || !self.volumes[volume].settings.hard_links {
            return fail(EPERM);
        }
        let entry = Entry { name: spot.name, node };
        self.change_names(vec![Edit { folder: spot.folder, key: spot.key, entry: Some(entry) }], None);
        Ok(())
    }

    pub fn rename(&mut self, from: &str, to: &str, how: Rename) -> Result<()> {
        // The order of the checks is Linux's: it decides which of two errors is given.
        for path in [from, to] {
            let above = path.trim_end_matches('/').rsplit_once('/').map_or("/", |p| p.0);
            self.folder(self.node_at(above, true)?)?;
        }
        let from = self.find(from, false)?;
        let to = match self.find(to, false) {
            Err(e) if e.raw_os_error() == Some(ENAMETOOLONG) && from.node.is_none() => {
                return fail(ENOENT);
            }
            to => to?,
        };
        let volume = self.nodes[from.folder].volume;
        if volume != self.nodes[to.folder].volume {
            return fail(EXDEV);
        }
        let settings = &self.volumes[volume].settings;
        let Some(moved) = from.node else {
            return fail(ENOENT);
        };
        let capitals_only = to.node == Some(moved) && (from.folder, &from.key) == (to.folder, &to.key);
        match (how, to.node) {
            (Rename::Swap, None) => return fail(ENOENT),
            (Rename::IfFree, Some(_)) if !capitals_only || from.name == to.name => {
                return fail(EEXIST);
            }
            _ => {}
        }
        if self.is_root(moved) || to.node.is_some_and(|n| self.is_root(n)) {
            return fail(EBUSY);
        }
        if self.is_above(moved, to.folder) {
            return fail(EINVAL);
        }
        if to.node.is_some_and(|n| self.is_above(n, from.folder)) {
            return fail(if how == Rename::Swap { EINVAL } else { ENOTEMPTY });
        }
        if how == Rename::IfFree && !settings.rename_if_free || how == Rename::Swap && !settings.rename_swap {
            return fail(EINVAL);
        }
        if capitals_only && (from.name == to.name || settings.keeps_old_capitals) {
            return Ok(());
        }
        if to.node == Some(moved) && !capitals_only {
            return Ok(()); // two names of one file: rename does nothing, says POSIX
        }
        if !self.nodes[from.folder].writable || !self.nodes[to.folder].writable {
            return fail(EACCES);
        }
        let entry = |spot: &Spot, name: &Name, node| Edit {
            folder: spot.folder,
            key: spot.key.clone(),
            entry: Some(Entry { name: name.clone(), node }),
        };
        let mut edits =
            vec![Edit { folder: from.folder, key: from.key.clone(), entry: None }, entry(&to, &to.name, moved)];
        let mut with = None;
        if capitals_only {
            edits.remove(0);
        } else if let Some(target) = to.node {
            if how == Rename::Swap {
                edits[0] = entry(&from, &from.name, target);
            } else {
                match (&self.nodes[moved].is, &self.nodes[target].is) {
                    (Is::Folder(_), Is::Folder(f)) if !f.now.is_empty() => return fail(ENOTEMPTY),
                    (Is::Folder(_), Is::Folder(_)) => {}
                    (Is::Folder(_), _) => return fail(ENOTDIR),
                    (_, Is::Folder(_)) => return fail(EISDIR),
                    _ => {}
                }
                if settings.replaced_time_stays {
                    self.nodes[moved].modified = self.nodes[target].modified;
                }
                if self.volumes[volume].settings.rename_takes_content
                    && let Is::File(content) = &self.nodes[moved].is
                {
                    with = Some((moved, content.settled + content.since.len()));
                }
            }
        }
        self.change_names(edits, with);
        if self.volumes[volume].settings.rename_is_kept {
            self.keep_names(volume, usize::MAX);
        }
        Ok(())
    }

    fn is_above(&self, above: Node, node: Node) -> bool {
        let mut at = Some(node);
        while let Some(n) = at {
            if n == above {
                return true;
            }
            at = self.nodes[n].names.first().map(|n| n.0);
        }
        false
    }

    /// In the order of names. `after`: only those that come later.
    pub fn list(&self, path: &str, after: Option<&str>) -> Result<Vec<Listed>> {
        let node = self.node_at(path, true)?;
        let folder = self.folder(node)?;
        if !self.nodes[node].readable {
            return fail(EACCES);
        }
        let after = match after {
            Some(name) => Some(self.key(self.nodes[node].volume, name)?.1),
            None => None,
        };
        let later = folder.now.iter().filter(|(key, _)| after.as_ref().is_none_or(|a| *key > a));
        Ok(later.map(|(_, e)| Listed { name: e.name.to_string(), kind: self.kind(e.node) }).collect())
    }

    fn kind(&self, node: Node) -> Kind {
        match self.nodes[node].is {
            Is::File(_) => Kind::File,
            Is::Folder(_) => Kind::Folder,
            Is::Link(_) => Kind::Link,
        }
    }

    // Calls on a node

    pub fn stat(&self, node: Node) -> Stat {
        let item = &self.nodes[node];
        Stat {
            kind: self.kind(node),
            len: match &item.is {
                Is::File(_) if item.placeholder == Some(Placeholder::ReadsEmpty) => 0,
                Is::File(content) => content.now.len() as u64,
                Is::Link(target) => target.len() as u64,
                Is::Folder(_) => 0,
            },
            modified: item.modified,
            born: self.volumes[item.volume].settings.birth_time.then_some(item.born),
            device: item.volume as u64,
            number: item.number.into(),
            names: item.names.len() as u64,
            writable: item.writable,
        }
    }

    pub fn new_number(&mut self, node: Node) {
        let v = &mut self.volumes[self.nodes[node].volume];
        self.nodes[node].number = v.next_number;
        v.next_number += 1;
    }

    pub fn is_gone(&self, node: Node) -> bool {
        self.volumes[self.nodes[node].volume].gone
    }

    pub fn read(&self, node: Node, at: u64, into: &mut [u8]) -> Result<usize> {
        let item = &self.nodes[node];
        let Is::File(content) = &item.is else {
            return fail(EISDIR);
        };
        match item.placeholder {
            Some(Placeholder::Fails) => return fail(EIO),
            Some(Placeholder::ReadsEmpty) => return Ok(0),
            None => {}
        }
        let rest = content.now.get(at as usize..).unwrap_or_default();
        let n = rest.len().min(into.len());
        into[..n].copy_from_slice(&rest[..n]);
        Ok(n)
    }

    pub fn len(&self, node: Node) -> usize {
        self.content(node).map_or(0, <[u8]>::len)
    }

    /// What really stands in the file, also behind a placeholder.
    pub fn content(&self, node: Node) -> Option<&[u8]> {
        match &self.nodes[node].is {
            Is::File(content) => Some(&content.now),
            _ => None,
        }
    }

    pub fn write(&mut self, node: Node, at: usize, bytes: &[u8]) -> Result<usize> {
        let len = self.len(node);
        let v = &self.volumes[self.nodes[node].volume];
        let room = v.settings.space.map_or(usize::MAX, |space| space.saturating_sub(v.used) as usize);
        // counted without the gap a write behind the end leaves, which takes no space
        let new = (at + bytes.len()).saturating_sub(len.max(at));
        let bytes = &bytes[..bytes.len() - new.saturating_sub(room)];
        if bytes.is_empty() {
            return if new > 0 { fail(ENOSPC) } else { Ok(0) };
        }
        self.change(node, Change::Write(at, bytes.to_vec()));
        Ok(bytes.len())
    }

    pub fn truncate(&mut self, node: Node, len: usize) {
        if self.len(node) != len {
            self.change(node, Change::Cut(len));
        }
        if let (Is::File(content), 0) = (&mut self.nodes[node].is, len) {
            content.forgotten = false;
        }
    }

    fn change(&mut self, node: Node, change: Change) {
        let time = self.file_time(self.nodes[node].volume);
        let item = &mut self.nodes[node];
        let Is::File(content) = &mut item.is else {
            return;
        };
        let before = content.now.len();
        let overwrites = match &change {
            Change::Write(at, _) => *at < before,
            Change::Cut(len) => *len < before,
        };
        if overwrites && !item.names.is_empty() {
            self.destroyed.push((content.now.clone(), content.kept.clone()));
        }
        change.apply(&mut content.now);
        content.since.push(change);
        let after = content.now.len();
        if self.from_afar {
            content.keep();
        } else {
            self.unflushed.insert(node);
        }
        item.modified = time;
        item.placeholder = None;
        let v = &mut self.volumes[item.volume];
        v.used = v.used + after as u64 - before as u64;
        for (folder, key) in self.nodes[node].names.clone() {
            let name = self.folder(folder).ok().and_then(|f| f.now.get(&key)).map(|e| e.name.clone());
            self.changed.extend(name.map(|n| (folder, n)));
        }
    }

    pub fn set_modified(&mut self, node: Node, time: SystemTime) {
        let v = &self.volumes[self.nodes[node].volume];
        let item = &mut self.nodes[node];
        item.modified = time;
        if v.settings.birth_follows {
            item.born = item.born.min(time);
        }
    }

    pub fn set_allowed(&mut self, node: Node, read: bool, write: bool) {
        self.nodes[node].readable = read;
        self.nodes[node].writable = write;
    }

    pub fn copy_allowed(&mut self, from: Node, to: Node) {
        (self.nodes[to].readable, self.nodes[to].writable) = (self.nodes[from].readable, self.nodes[from].writable);
    }

    pub fn set_placeholder(&mut self, node: Node, placeholder: Option<Placeholder>) {
        self.nodes[node].placeholder = placeholder;
    }

    // Looking at everything

    /// Every file below a path: its path and what stands in it, now or on the medium.
    pub fn files_below(&self, path: &str, kept: bool) -> Vec<(String, &[u8])> {
        let mut found = Vec::new();
        if let Ok(node) = self.node_at(path, true) {
            self.gather(node, path.trim_end_matches('/').to_string(), kept, &mut found);
        }
        found
    }

    fn gather<'a>(&'a self, node: Node, path: String, kept: bool, found: &mut Vec<(String, &'a [u8])>) {
        match &self.nodes[node].is {
            Is::File(content) => found.push((path, if kept { &content.kept } else { &content.now })),
            Is::Folder(folder) => {
                for entry in if kept { &folder.kept } else { &folder.now }.values() {
                    self.gather(entry.node, format!("{path}/{}", entry.name), kept, found);
                }
            }
            Is::Link(_) => {}
        }
    }
}

/// The parts of a path, last first.
fn parts(path: &str) -> impl Iterator<Item = &str> {
    path.rsplit('/').filter(|p| !p.is_empty() && *p != ".")
}

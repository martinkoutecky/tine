//! Where a graph reads its files: the disk, or a fixed set of files held in
//! memory ([`MemoryTree`]). Both sources answer directory listings, spelling
//! lookups ([`FileSource::lstat_spelled`]), opens, and timestamps with the
//! same errors, so every loader step above them runs identically on disk and
//! in memory.

use crate::atomic_file::EntryKind;
use crate::path_identity::deepest_existing;
use indexmap::IndexMap;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// The root of every memory graph: an absolute path no read leaves (a read
/// that bypassed the source would find nothing there).
pub const MEMORY_ROOT: &str = "/tine-memory-graph";

/// One memory file: its graph-relative key, content, and optional mtime.
pub type MemoryFile<C> = (String, C, Option<SystemTime>);

/// One memory-file change ([`MemoryTree::replace`]): a key and the content and
/// time it now holds, or `None` to delete the file.
pub(crate) type MemoryChange<C> = (String, Option<(C, Option<SystemTime>)>);

/// The longest file name the reference volume holds (POSIX `NAME_MAX`).
const NAME_MAX: usize = 255;

/// Where a graph reads its files: the disk, or a memory tree generic over its
/// stored content type `C`.
pub enum FileSource<C> {
    Disk,
    Memory(Arc<MemoryTree<C>>),
}

impl<C> Default for FileSource<C> {
    fn default() -> Self {
        Self::Disk
    }
}

impl<C> Clone for FileSource<C> {
    fn clone(&self) -> Self {
        match self {
            Self::Disk => Self::Disk,
            Self::Memory(tree) => Self::Memory(Arc::clone(tree)),
        }
    }
}

/// A memory graph's tree (MEMORY-SOURCE-MODEL Q1): node 0 is the root
/// directory; a path is resolved by one walk of its components.
pub struct MemoryTree<C> {
    root: PathBuf,
    nodes: Vec<Node<C>>,
    /// Nodes a deletion freed, reused before the arena grows.
    free: Vec<usize>,
}

enum Node<C> {
    File(C, Option<SystemTime>),
    /// Children by name, in the order they were given (the listing's); each
    /// name held once. Boxed, so a file's node stays small.
    Dir(Box<IndexMap<Box<str>, usize>>),
    /// Slot freed by deletion until [`MemoryTree::add`] reuses it.
    Freed,
}

/// A memory file name: one the reference volume (case-sensitive POSIX)
/// holds, and that no platform separator splits.
fn canonical_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= NAME_MAX
        && name != "."
        && name != ".."
        && !name.contains('\0')
        && !name.chars().any(std::path::is_separator)
}

/// Tine's names in a graph path's spelling: split on the platform's
/// separators (`/`, and on Windows `\` too, as `Path` splits), empty and `.`
/// names dropped. `x//./pages` names `x` and `pages`. On Windows a name
/// holding `:` is refused (`InvalidInput`) before anything is probed: the
/// platform reads `C:` as a drive's current directory and `name:stream` as
/// an alternate data stream, so the name would not be the graph's entry.
fn tine_names(spelling: &str) -> io::Result<impl Iterator<Item = &str> + Clone> {
    if cfg!(windows) && spelling.contains(':') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{spelling:?} has a name with `:`, which Windows reads as a drive or a stream"),
        ));
    }
    Ok((spelling.split(std::path::is_separator)).filter(|name| !name.is_empty() && *name != "."))
}

/// Whether `spelling` is spelled as a directory: ending in a separator or a
/// `.` name (`x/`, `x/.`, `x//./`).
fn spelled_as_directory(mut spelling: &str) -> bool {
    let whole = spelling.len();
    loop {
        let trimmed = spelling.trim_end_matches(std::path::is_separator);
        match trimmed.strip_suffix('.') {
            Some(rest) if rest.is_empty() || rest.ends_with(std::path::is_separator) => {
                spelling = rest
            }
            _ => return trimmed.len() != whole,
        }
    }
}

/// What a lookup of a spelling's names found ([`MemoryTree::locate`],
/// [`spelled_disk_kind`]): how many of its `names` exist (`depth`), and what is
/// at the deepest existing prefix (`None`: a directory nothing probed, the
/// root or an ancestor the platform would not answer for).
struct Located<T> {
    depth: usize,
    names: usize,
    at: Option<T>,
}

/// What kind of entry a graph-relative spelling names, decided from its
/// [`Located`] answer alone: the one rule both sources read a path by (Tine's
/// names, [`tine_names`], never the platform's normalization of a joined
/// path; MEMORY-SOURCE-MODEL Q2).
fn spelled_kind<T>(
    as_directory: bool,
    located: io::Result<Located<T>>,
    is_dir: impl Fn(&T) -> bool,
    shown: &Path,
) -> io::Result<T> {
    let not_a_directory = |why: &str| {
        io::Error::new(
            io::ErrorKind::NotADirectory,
            format!("{} {why}", shown.display()),
        )
    };
    let Located { depth, names, at } = located?;
    match at {
        Some(at) if depth == names && as_directory && !is_dir(&at) => {
            Err(not_a_directory("is not a directory"))
        }
        Some(at) if depth == names => Ok(at),
        Some(at) if !is_dir(&at) => Err(not_a_directory("is under a file")),
        _ => Err(not_found(shown)),
    }
}

/// `root` joined with `names`, built once as one string: the root's own
/// spelling, then each name after the platform separator. Never
/// `PathBuf::push` per name, which re-parses a verbatim (`\\?\`) root on every
/// push. Returns the path and how many names it holds. O(path bytes).
fn spelled_path<'a>(root: &Path, names: impl Iterator<Item = &'a str>) -> (PathBuf, usize) {
    let root = root.as_os_str();
    let mut path = std::ffi::OsString::with_capacity(root.len() + 256);
    path.push(root);
    let ends =
        (root.as_encoded_bytes().last()).is_some_and(|&b| std::path::is_separator(b as char));
    let mut separate = !root.is_empty() && !ends;
    let mut count = 0;
    for name in names {
        #[cfg(test)]
        names_tests::NAME_VISITS.with(|visits| visits.set(visits.get() + 1));
        if separate {
            path.push(std::path::MAIN_SEPARATOR_STR);
        }
        path.push(name);
        (separate, count) = (true, count + 1);
    }
    (PathBuf::from(path), count)
}

/// What the disk says the `names` names below the graph root at the end of
/// `path` ([`spelled_path`]) are, by [`spelled_kind`] over the one
/// existing-prefix walk ([`deepest_existing`], floored at the root).
fn spelled_disk_kind(
    path: &Path,
    names: usize,
    as_directory: bool,
    mut kind: impl FnMut(&Path, bool) -> io::Result<EntryKind>,
) -> io::Result<EntryKind> {
    let (up, found) = deepest_existing(path, names, |prefix| kind(prefix, false))?;
    let at = match found {
        Some(EntryKind::Other) if up > 0 || as_directory => {
            let prefix = path.ancestors().nth(up).expect("the prefix the walk found");
            match kind(prefix, true) {
                Ok(kind) => Some(kind),
                Err(error) if up == 0 && error.kind() != io::ErrorKind::NotFound => {
                    return Err(error)
                }
                Err(_) => None,
            }
        }
        found => found,
    };
    let is_dir = |kind: &EntryKind| matches!(kind, EntryKind::Dir);
    let depth = names - up;
    spelled_kind(as_directory, Ok(Located { depth, names, at }), is_dir, path)
}

/// One disk metadata call on `path`: following a link (`metadata`), as a
/// lookup through an ancestor does, or not (`symlink_metadata`).
fn disk_kind(path: &Path, follow: bool) -> io::Result<EntryKind> {
    #[cfg(test)]
    names_tests::DISK_PROBES.with(|count| count.set(count.get() + 1));
    let metadata = if follow {
        fs::metadata(path)?
    } else {
        fs::symlink_metadata(path)?
    };
    Ok(metadata.file_type().into())
}

impl<C> MemoryTree<C> {
    /// `files` are graph-relative keys, contents and times, under `root`.
    /// A key is canonical names joined by single `/` ([`canonical_name`]);
    /// any other spelling, a key given twice and a key that is also another
    /// key's directory are refused (`InvalidInput`). O(total key bytes).
    pub fn new(
        root: &Path,
        files: impl IntoIterator<Item = MemoryFile<C>>,
    ) -> io::Result<MemoryTree<C>> {
        let mut out = MemoryTree {
            root: root.to_path_buf(),
            nodes: vec![Node::Dir(Box::default())],
            free: Vec::new(),
        };
        let invalid = |rel: &str, why: &str| {
            io::Error::new(io::ErrorKind::InvalidInput, format!("{why}: {rel:?}"))
        };
        for (rel, content, modified) in files {
            let mut file = Some(Node::File(content, modified));
            let mut names = rel.split('/').peekable();
            let mut at = 0;
            while let Some(name) = names.next() {
                if !canonical_name(name) {
                    return Err(invalid(&rel, "not a graph-relative file path"));
                }
                let last = names.peek().is_none();
                at = match (out.child(at, name), last) {
                    (None, false) => out.add(at, name, Node::Dir(Box::default())),
                    (None, true) => out.add(at, name, file.take().expect("one file per key")),
                    (Some(i), false) if out.is_dir(i) => i,
                    (Some(i), true) if !out.is_dir(i) => {
                        return Err(invalid(&rel, "a path is given twice"))
                    }
                    (Some(_), _) => {
                        return Err(invalid(&rel, "a path is both a file and a directory"))
                    }
                };
            }
        }
        Ok(out)
    }

    fn is_dir(&self, at: usize) -> bool {
        matches!(self.nodes[at], Node::Dir(..))
    }

    fn child(&self, at: usize, name: &str) -> Option<usize> {
        match &self.nodes[at] {
            Node::Dir(children) => children.get(name).copied(),
            Node::File(..) | Node::Freed => None,
        }
    }

    fn add(&mut self, at: usize, name: &str, node: Node<C>) -> usize {
        let id = match self.free.pop() {
            Some(id) => {
                self.nodes[id] = node;
                id
            }
            None => {
                self.nodes.push(node);
                self.nodes.len() - 1
            }
        };
        let Node::Dir(children) = &mut self.nodes[at] else {
            unreachable!("a child is added to a directory")
        };
        children.insert(name.into(), id);
        id
    }

    /// Apply `changes`, all or none, under Q1's key rules. Returns, per
    /// change in order, its inverse (`None` where the key was absent):
    /// applying them restores the files. O(changed key bytes).
    pub fn replace(&mut self, changes: Vec<MemoryChange<C>>) -> io::Result<Vec<MemoryChange<C>>> {
        let invalid = |rel: &str, why: &str| {
            io::Error::new(io::ErrorKind::InvalidInput, format!("{why}: {rel:?}"))
        };
        let both = "a path is both a file and a directory";
        let (mut keys, mut dirs) = (HashSet::new(), HashSet::new());
        for (rel, change) in &changes {
            if !rel.split('/').all(canonical_name) {
                return Err(invalid(rel, "not a graph-relative file path"));
            }
            if !keys.insert(rel.as_str()) {
                return Err(invalid(rel, "a path is given twice"));
            }
            let (mut at, mut end) = (Some(0), 0);
            let mut names = rel.split('/').peekable();
            while let Some(name) = names.next() {
                let last = names.peek().is_none();
                at = at.and_then(|i| self.child(i, name));
                if at.is_some_and(|i| self.is_dir(i) == last) {
                    return Err(invalid(rel, both));
                }
                end += name.len();
                if !last {
                    dirs.insert(&rel[..end]);
                    end += 1;
                }
            }
            if at.is_none() && change.is_none() {
                return Err(not_found(&self.root.join(rel)));
            }
        }
        if let Some(rel) = keys.iter().find(|key| dirs.contains(*key)) {
            return Err(invalid(rel, both));
        }
        Ok((changes.into_iter())
            .map(|(rel, change)| {
                let before = self.put(&rel, change);
                (rel, before)
            })
            .collect())
    }

    /// Write or delete the file at a key [`Self::replace`] admitted; the
    /// file it held.
    fn put(
        &mut self,
        rel: &str,
        change: Option<(C, Option<SystemTime>)>,
    ) -> Option<(C, Option<SystemTime>)> {
        let names: Vec<&str> = rel.split('/').collect();
        let (mut dirs, mut at) = (Vec::with_capacity(names.len()), 0);
        for (depth, name) in names.iter().enumerate() {
            dirs.push(at);
            at = match (self.child(at, name), depth + 1 == names.len()) {
                (Some(i), _) => i,
                (None, false) => self.add(at, name, Node::Dir(Box::default())),
                (None, true) => {
                    let (content, modified) = change.expect("a deleted key exists");
                    self.add(at, name, Node::File(content, modified));
                    return None;
                }
            };
        }
        let deleted = change.is_none();
        let node = match change {
            Some((content, modified)) => Node::File(content, modified),
            None => Node::Freed,
        };
        let Node::File(content, modified) = std::mem::replace(&mut self.nodes[at], node) else {
            unreachable!("an admitted key names a file")
        };
        if deleted {
            self.free.push(at);
            // Unlink the name, then each directory the deletion empties.
            for (depth, &dir) in dirs.iter().enumerate().rev() {
                let Node::Dir(children) = &mut self.nodes[dir] else {
                    unreachable!("a key's ancestors are directories")
                };
                // O(1): the last sibling takes the slot. No answer reads the
                // listing's order (a disk listing has none either).
                children.swap_remove(names[depth]);
                if !children.is_empty() || dir == 0 {
                    break;
                }
                self.nodes[dir] = Node::Freed;
                self.free.push(dir);
            }
        }
        Some((content, modified))
    }

    fn node(&self, path: &Path) -> io::Result<usize> {
        let rel = path.strip_prefix(&self.root).map_err(|_| not_found(path))?;
        let rel = rel.to_str().ok_or_else(|| not_found(path))?;
        let raw = path.as_os_str().to_str().unwrap_or_default();
        let located = self.locate(tine_names(rel)?, path);
        spelled_kind(
            spelled_as_directory(raw),
            located,
            |&at| self.is_dir(at),
            path,
        )
    }

    fn locate<'a>(
        &self,
        mut names: impl Iterator<Item = &'a str>,
        path: &Path,
    ) -> io::Result<Located<usize>> {
        let (mut at, mut depth) = (0, 0);
        while let Some(name) = names.next() {
            #[cfg(test)]
            names_tests::NAME_VISITS.with(|count| count.set(count.get() + 1));
            let next = match &self.nodes[at] {
                Node::Dir(_) if name.len() > NAME_MAX => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidFilename,
                        format!("a name in {} is too long", path.display()),
                    ))
                }
                Node::Dir(children) => children.get(name),
                Node::File(..) | Node::Freed => None,
            };
            let Some(&next) = next else {
                let names = depth + 1 + names.count();
                return Ok(Located {
                    depth,
                    names,
                    at: Some(at),
                });
            };
            (at, depth) = (next, depth + 1);
        }
        Ok(Located {
            depth,
            names: depth,
            at: Some(at),
        })
    }

    /// The file at `path`: a directory there is not one (`IsADirectory`).
    pub fn file(&self, path: &Path) -> io::Result<(&C, Option<SystemTime>)> {
        match &self.nodes[self.node(path)?] {
            Node::File(content, modified) => Ok((content, *modified)),
            Node::Dir(..) | Node::Freed => Err(io::Error::new(
                io::ErrorKind::IsADirectory,
                format!("{} is a directory", path.display()),
            )),
        }
    }
}

/// One directory entry. A disk entry keeps its `DirEntry`, whose metadata
/// needs no file open on Windows (the launch listing's stamps); a memory
/// entry carries its optional modification time.
pub struct DirItem {
    pub path: PathBuf,
    pub kind: EntryKind,
    origin: Origin,
}

impl DirItem {
    /// No-follow metadata from a disk `DirEntry`, or `None` for a memory entry.
    pub fn disk_metadata(&self) -> Option<fs::Metadata> {
        match &self.origin {
            Origin::Disk(entry) => entry.metadata().ok(),
            Origin::Memory(_) => None,
        }
    }

    /// Carried modification time for a memory file entry (`None` for a disk
    /// entry or a memory directory).
    pub fn memory_modified(&self) -> Option<Option<SystemTime>> {
        match self.origin {
            Origin::Disk(_) => None,
            Origin::Memory(modified) => modified,
        }
    }
}

enum Origin {
    Disk(fs::DirEntry),
    /// `Some(modified)` for a memory file, `None` for a memory directory.
    Memory(Option<Option<SystemTime>>),
}

/// An opened file: its reader and its length when opened.
pub struct Opened {
    pub reader: Box<dyn io::Read + Send>,
    pub len: u64,
}

fn not_found(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::NotFound,
        format!("{} is not in this graph", path.display()),
    )
}

impl<C> FileSource<C> {
    /// The entries of `dir`, read as the caller iterates; an entry whose kind
    /// cannot be read is an error for that entry's path (a whole-directory
    /// failure is the outer error).
    pub fn read_dir<'a>(
        &'a self,
        dir: &Path,
    ) -> io::Result<Box<dyn Iterator<Item = Result<DirItem, (PathBuf, io::Error)>> + 'a>> {
        let dir = dir.to_path_buf();
        match self {
            FileSource::Disk => Ok(Box::new(fs::read_dir(&dir)?.map(move |entry| {
                let entry = entry.map_err(|error| (dir.to_path_buf(), error))?;
                let path = entry.path();
                let kind = match entry.file_type() {
                    Ok(kind) => kind.into(),
                    Err(error) => return Err((path, error)),
                };
                Ok(DirItem {
                    path,
                    kind,
                    origin: Origin::Disk(entry),
                })
            }))),
            FileSource::Memory(files) => match &files.nodes[files.node(&dir)?] {
                Node::Dir(children) => Ok(Box::new(children.iter().map(move |(name, id)| {
                    let (kind, modified) = match &files.nodes[*id] {
                        Node::Dir(..) => (EntryKind::Dir, None),
                        Node::File(_, modified) => (EntryKind::File, Some(*modified)),
                        Node::Freed => unreachable!("a listed child is live"),
                    };
                    Ok(DirItem {
                        path: dir.join(&**name),
                        kind,
                        origin: Origin::Memory(modified),
                    })
                }))),
                Node::File(..) | Node::Freed => Err(io::Error::new(
                    io::ErrorKind::NotADirectory,
                    format!("{} is not a directory", dir.display()),
                )),
            },
        }
    }

    /// Open `path` from disk, or resolve it in memory and build an [`Opened`]
    /// from its content `C` via `open_memory`.
    pub fn open_with(
        &self,
        path: &Path,
        open_memory: impl FnOnce(&C, &Path) -> Opened,
    ) -> io::Result<Opened> {
        match self {
            FileSource::Disk => {
                let file = fs::File::open(path)?;
                Ok(Opened {
                    len: file.metadata()?.len(),
                    reader: Box::new(file),
                })
            }
            FileSource::Memory(files) => Ok(open_memory(files.file(path)?.0, path)),
        }
    }

    /// What `path` is, without following a symlink (`symlink_metadata`: a
    /// spelling ending in `/` or `/.` must name a directory).
    pub fn lstat(&self, path: &Path) -> io::Result<EntryKind> {
        match self {
            FileSource::Disk => Ok(fs::symlink_metadata(path)?.file_type().into()),
            FileSource::Memory(files) => Ok(if files.is_dir(files.node(path)?) {
                EntryKind::Dir
            } else {
                EntryKind::File
            }),
        }
    }

    /// What the graph-relative spelling `rel` (a configured directory) names
    /// under `root`, by [`spelled_kind`]: the memory tree's one walk
    /// ([`MemoryTree::node`]), or on disk [`spelled_disk_kind`] over the path
    /// built once ([`spelled_path`]).
    pub fn lstat_spelled(&self, root: &Path, rel: &str) -> io::Result<EntryKind> {
        if let FileSource::Memory(_) = self {
            return self.lstat(&root.join(rel));
        }
        let (path, names) = spelled_path(root, tine_names(rel)?);
        spelled_disk_kind(&path, names, spelled_as_directory(rel), |prefix, follow| {
            #[cfg(test)]
            names_tests::count_components(root, prefix);
            disk_kind(prefix, follow)
        })
    }

    /// When `path` was created, if the filesystem says. A memory file has
    /// no creation after the graph was built.
    pub fn created(&self, path: &Path) -> Option<SystemTime> {
        match self {
            FileSource::Disk => fs::symlink_metadata(path)
                .and_then(|meta| meta.created())
                .ok(),
            FileSource::Memory(_) => None,
        }
    }

    /// A file's modification time (a memory file's carried one).
    pub fn modified(&self, path: &Path) -> Option<SystemTime> {
        match self {
            FileSource::Disk => fs::metadata(path).and_then(|meta| meta.modified()).ok(),
            FileSource::Memory(files) => files.file(path).ok()?.1,
        }
    }
}

#[cfg(test)]
#[path = "file_source_names_tests.rs"]
mod names_tests;

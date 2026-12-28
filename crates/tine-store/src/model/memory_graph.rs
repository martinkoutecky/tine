//! Graph-level memory-source orchestration: `Content` (bytes or serialized
//! `Document`), `CONFIG_FILE` / `affects_config_lookup`, store-typed
//! `FileSource` helpers, and `Graph`'s in-memory constructors & atomic
//! replacement. The source mechanics and configured-spelling rules live in
//! `tine_files::file_source`.

use super::Graph;
use std::borrow::Cow;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;
use tine_base::format::Format;
use tine_config::date::JournalFormat;
use tine_config::Config;
use tine_files::atomic_file::EntryKind;
pub(crate) use tine_files::file_source::{DirItem, Opened, MEMORY_ROOT};
pub(crate) type Files = tine_files::file_source::MemoryTree<Content>;

/// The graph-relative config file an open reads.
pub(crate) const CONFIG_FILE: &str = "logseq/config.edn";

/// Whether a change at the key `rel` can move what an open's config read
/// ([`super::read_config_in`]) answers: the key is a path that read looks up
/// (the config file or its iCloud placeholder), lies under one (a child of a
/// directory there), or is one's ancestor (a `logseq` file).
pub(crate) fn affects_config_lookup(rel: &str) -> bool {
    fn nested(inner: &str, outer: &str) -> bool {
        (inner.strip_prefix(outer)).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }
    // Keys are spelled with `/` on every platform; a `PathBuf` is not.
    let placeholder = super::config_placeholder(Path::new(CONFIG_FILE));
    let name = (placeholder.file_name().and_then(|name| name.to_str())).expect("a UTF-8 constant");
    let (dir, _) = CONFIG_FILE.rsplit_once('/').expect("a nested constant");
    let placeholder = format!("{dir}/{name}");
    let lookups = [CONFIG_FILE, placeholder.as_str()];
    (lookups.iter()).any(|lookup| nested(rel, lookup) || nested(lookup, rel))
}

pub(crate) type FileSource = tine_files::file_source::FileSource<Content>;

/// One memory file's content: its bytes, or a page document serialized on read.
pub(crate) enum Content {
    Bytes(Arc<Vec<u8>>),
    Document(Arc<tine_text::doc::Document>),
}

/// A reader's view of shared bytes (no copy).
struct SharedBytes(Arc<Vec<u8>>);

impl AsRef<[u8]> for SharedBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// One memory file: its content and the modification time it carries (the
/// source file's, for an export), which recency queries read.
pub(crate) type MemoryFile = (String, Content, Option<SystemTime>);

/// One key a [`Graph::replace_memory_files`] changed: whether a file was there
/// before, and whether the file there is graph text under the resulting config
/// (the one answer its page validation and its publication read).
pub(crate) struct Replaced {
    pub(crate) rel: String,
    pub(crate) existed: bool,
    pub(crate) page: bool,
}

/// A page document as its file's text.
pub(crate) fn serialized(document: &tine_text::doc::Document, path: &Path) -> String {
    match Format::from_path(path) {
        Format::Org => tine_text::org::serialize_org(document),
        _ => tine_text::doc::serialize(document),
    }
}

/// A listed entry's stamp: a disk entry's metadata, or a memory file's
/// carried time.
pub(crate) fn stamp(source: &FileSource, item: &DirItem) -> Option<crate::watch::Stamp> {
    match source {
        FileSource::Disk => crate::watch::Stamp::from_metadata(&item.disk_metadata()?),
        FileSource::Memory(_) => Some(crate::watch::Stamp::in_memory(item.memory_modified()?)),
    }
}

/// Open `path` from disk or from a memory graph's content.
pub(crate) fn open(source: &FileSource, path: &Path) -> io::Result<Opened> {
    source.open_with(path, |content, path| match content {
        Content::Bytes(bytes) => Opened {
            len: bytes.len() as u64,
            reader: Box::new(io::Cursor::new(SharedBytes(Arc::clone(bytes)))),
        },
        Content::Document(document) => {
            let bytes = serialized(document, path).into_bytes();
            Opened {
                len: bytes.len() as u64,
                reader: Box::new(io::Cursor::new(bytes)),
            }
        }
    })
}

/// Whether `path` is a regular file of the graph at `root`: not a
/// symlink, and on disk inside the root once its ancestors resolve.
pub(crate) fn graph_file(source: &FileSource, root: &Path, path: &Path) -> io::Result<bool> {
    match source {
        FileSource::Disk => {
            let metadata = fs::symlink_metadata(path)?;
            Ok(metadata.is_file() && super::path_stays_within_root(root, path))
        }
        FileSource::Memory(_) => Ok(matches!(source.lstat(path)?, EntryKind::File)),
    }
}

/// A parse read of `path` from memory, if `source` is a memory source.
pub(crate) fn memory_parse_text<'a>(
    source: &'a FileSource,
    path: &Path,
) -> Option<io::Result<Cow<'a, str>>> {
    let FileSource::Memory(files) = source else {
        return None;
    };
    let (content, _) = match files.file(path) {
        Ok(v) => v,
        Err(e) => return Some(Err(e)),
    };
    #[cfg(feature = "test-faults")]
    tine_base::cost_counters::full_read();
    Some(match content {
        Content::Bytes(bytes) => super::validate_parse_text(bytes, path).map(Cow::Borrowed),
        Content::Document(document) => {
            let text = serialized(document, path);
            match super::validate_parse_text(text.as_bytes(), path) {
                Ok(_) => Ok(Cow::Owned(text)),
                Err(e) => Err(e),
            }
        }
    })
}

impl Graph {
    /// A graph of `files` held in memory under the config among them
    /// (`WholeGraph::from_files`), read and refused as a disk open reads and
    /// refuses its own ([`Graph::require_open_layout`]).
    pub(crate) fn in_memory_with_config(files: Vec<MemoryFile>) -> io::Result<Graph> {
        let root = PathBuf::from(MEMORY_ROOT);
        let files = Files::new(&root, files)?;
        Self::checked_source(root, FileSource::Memory(Arc::new(files)))
    }

    /// Replace files of a graph [`Self::in_memory_with_config`] built
    /// ([`Files::replace`]): `Some(bytes)` writes a file with the time `now`,
    /// `None` deletes one. All or none: a refusal restores the files and config.
    pub(crate) fn replace_memory_files(
        &mut self,
        changes: Vec<(String, Option<Arc<Vec<u8>>>)>,
        now: SystemTime,
    ) -> io::Result<(Vec<Replaced>, bool)> {
        let reread = changes.iter().any(|(rel, _)| affects_config_lookup(rel));
        let mut written = Vec::with_capacity(changes.len());
        let changes = (changes.into_iter())
            .map(|(rel, bytes)| {
                written.push(bytes.clone());
                (rel, bytes.map(|bytes| (Content::Bytes(bytes), Some(now))))
            })
            .collect();
        let undo = self.memory_files()?.replace(changes)?;
        let before = reread.then(|| {
            let path = self.root.join(CONFIG_FILE);
            let read = super::read_config_file(&self.source, &path).1;
            let read = super::config_of_read(&self.source, &path, read, false)
                .expect("a read that keeps no previous config answers");
            self.set_config_read(read)
        });
        let config = self.current_config();
        let replaced: Vec<Replaced> = (undo.iter())
            .map(|(rel, before)| Replaced {
                rel: rel.clone(),
                existed: before.is_some(),
                page: super::graph_text_eligible(&self.root, &self.root.join(rel), &config),
            })
            .collect();
        let checked = (replaced.iter().zip(&written))
            .filter(|(replaced, _)| replaced.page)
            .filter_map(|(replaced, bytes)| Some((&replaced.rel, bytes.as_ref()?)))
            .try_for_each(|(rel, bytes)| {
                super::validate_parse_text(bytes, &self.root.join(rel)).map(drop)
            })
            .and_then(|()| self.require_open_layout());
        if let Err(error) = checked {
            if let Some(before) = before {
                self.set_config_read(before);
            }
            let mut inverse = undo;
            inverse.reverse();
            (self.memory_files()?.replace(inverse)).expect("an inverse change applies");
            return Err(error);
        }
        if before.is_some_and(|(old, _, _)| old.build_key() != config.build_key()) {
            self.invalidate_cache();
        }
        Ok((replaced, reread))
    }

    fn memory_files(&mut self) -> io::Result<&mut Files> {
        match &mut self.source {
            FileSource::Memory(files) => Arc::get_mut(files)
                .ok_or_else(|| io::Error::other("a memory graph's files are shared")),
            FileSource::Disk => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "only a memory graph's files are replaced",
            )),
        }
    }

    /// The bytes a memory graph holds at `path` (a document serialized),
    /// shared; `None` when no file is there. O(1) for held bytes.
    pub(crate) fn memory_bytes(&self, path: &Path) -> io::Result<Option<Arc<Vec<u8>>>> {
        let FileSource::Memory(files) = &self.source else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "not a memory graph",
            ));
        };
        match files.file(path) {
            Ok((Content::Bytes(bytes), _)) => Ok(Some(Arc::clone(bytes))),
            Ok((Content::Document(document), _)) => {
                Ok(Some(Arc::new(serialized(document, path).into_bytes())))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// A graph of `files` (graph-relative path, document, modification time)
    /// held in memory under `config` (`WholeGraph::subgraph`).
    pub(crate) fn in_memory(
        files: Vec<MemoryFile>,
        config: Config,
        journal_format: JournalFormat,
    ) -> io::Result<Graph> {
        let root = PathBuf::from(MEMORY_ROOT);
        let files = Files::new(&root, files)?;
        Ok(Self::empty_with_config(
            root,
            FileSource::Memory(Arc::new(files)),
            config,
            journal_format,
        ))
    }

    /// [`super::read_parse_bytes_in`] this graph's [`FileSource`].
    pub(crate) fn read_parse_bytes_sourced(&self, path: &Path) -> io::Result<(Vec<u8>, u64)> {
        super::read_parse_bytes_in(&self.source, path)
    }

    /// [`super::read_parse_input_in`] this graph's [`FileSource`].
    pub(crate) fn read_parse_input(&self, path: &Path) -> io::Result<Cow<'_, str>> {
        super::read_parse_input_in(&self.source, path)
    }
}

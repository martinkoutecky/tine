//! Staged publication: every Store::publish destination shares the
//! stage/sync/retire/no-replace/identity protocol. Query destination review is
//! read-only O(colliding siblings); commit is O(output bytes + retirement),
//! holds the writer lock and emits no page Change. It never mutates source pages.
//! Create refuses a concurrent winner. Replace retires the current directory
//! into logseq/.recycle and reports it on success or later failure.
//! Missing assets warn, copied bytes are caller-budgeted, and TooLarge refuses
//! before commit. Graph files are streamed into the stage
//! ([`SiteWriter::copy`]), never held whole. I/O errors may follow a completed rename: inspect named output
//! and recovery before retrying. Windows directory sync is filesystem-dependent;
//! Linux/macOS/iOS/Android sync output entries. Callers need no staging knowledge.

use crate::model::{Graph, WriteTarget};
use crate::store::Store;
use crate::StoreError;
use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};
#[cfg(not(target_os = "windows"))]
use same_file::Handle as FileIdentity;
#[cfg(test)]
use std::cell::RefCell;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tine_base::format::Format;
use tine_base::io_error::IoError;
use tine_config::Config;
use tine_names::{FileId, PageKind};
use tine_text::doc::Document;

type PageIdentity = (String, String, PageKind);

/// Read publication sources' config and physical page identities and parse
/// the generated page, when supplied, from its held bytes.
/// Cost: one config read, one path listing and one preamble observation per
/// ordinary page, plus one parse of the generated page. Uses the store's
/// title and journal claims. Invalid layout, unreadable identities and an
/// unparseable generated page are refused.
pub fn publication_page_identities(
    files: Vec<(String, Arc<Vec<u8>>)>,
    generated: Option<(&str, &[u8])>,
) -> io::Result<(Config, Vec<PageIdentity>, Option<Document>)> {
    use crate::model::memory_graph::Content;
    let graph = Graph::in_memory_with_config(
        files
            .into_iter()
            .map(|(path, bytes)| (path, Content::Bytes(bytes), None))
            .collect(),
    )?;
    let pages = graph.physical_page_identities()?;
    let generated = generated
        .map(|(path, bytes)| {
            let path = Path::new(path);
            let content = crate::model::validate_parse_text(bytes, path)?;
            let format = Format::from_path(path);
            std::panic::catch_unwind(|| tine_text::doc::parse_page(format, content, false).0)
                .map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidData, crate::model::ParserPanicked)
                })
        })
        .transpose()?;
    Ok(((*graph.current_config()).clone(), pages, generated))
}

// `same_file::Handle` keeps its Windows handle open without FILE_SHARE_DELETE,
// which makes MoveFileW reject the final stage rename. Keep a separately-opened
// identity handle that does share deletion instead. We first compare it against
// the bound capability while both are open, so an ambient path swap cannot make
// the identity refer to a different directory; the live handle then prevents
// file-ID reuse through the move and supports ReFS's full 128-bit identities.
#[cfg(target_os = "windows")]
#[derive(Debug)]
struct FileIdentity {
    _file: fs::File,
    volume: u64,
    id: [u8; 16],
}

#[cfg(target_os = "windows")]
impl PartialEq for FileIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.volume == other.volume && self.id == other.id
    }
}

#[cfg(target_os = "windows")]
impl Eq for FileIdentity {}

#[cfg(target_os = "windows")]
fn identity_from_file(file: fs::File) -> io::Result<FileIdentity> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileIdInfo, GetFileInformationByHandleEx, FILE_ID_INFO,
    };

    let mut information = FILE_ID_INFO::default();
    let result = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            (&mut information as *mut FILE_ID_INFO).cast(),
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(FileIdentity {
        _file: file,
        volume: information.VolumeSerialNumber,
        id: information.FileId.Identifier,
    })
}

#[cfg(not(target_os = "windows"))]
fn identity_from_file(file: fs::File) -> io::Result<FileIdentity> {
    FileIdentity::from_file(file)
}

#[cfg(target_os = "windows")]
fn identity_from_path(path: &Path) -> io::Result<FileIdentity> {
    use std::os::windows::{ffi::OsStrExt, io::FromRawHandle};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    identity_from_file(unsafe { fs::File::from_raw_handle(handle) })
}

#[cfg(not(target_os = "windows"))]
fn identity_from_path(path: &Path) -> io::Result<FileIdentity> {
    FileIdentity::from_path(path)
}

struct PublishStage {
    path: PathBuf,
    root: Dir,
    dir: Dir,
    identity: FileIdentity,
}

// The stage may be moved to `publish` on success. A failed emit or commit
// leaves its original name in place; remove only that same directory.
struct StageCleanup {
    path: PathBuf,
    root: Dir,
    identity: FileIdentity,
}

impl StageCleanup {
    fn new(stage: &PublishStage) -> io::Result<Self> {
        Ok(Self {
            path: stage.path.clone(),
            root: stage.root.try_clone()?,
            identity: identity_from_path(&stage.path)?,
        })
    }
}

impl Drop for StageCleanup {
    fn drop(&mut self) {
        if !identity_from_path(&self.path).is_ok_and(|live| live == self.identity) {
            return;
        }
        if let Some(name) = self.path.file_name() {
            let _ = remove_publish_stage(&self.root, name);
        }
    }
}

/// Where [`Store::publish`] puts a static site.
#[derive(Clone, Copy, Debug)]
pub enum PublishDest<'a> {
    /// `<graph root>/publish`, retiring the previous site into recovery.
    GraphSite,
    /// A portable leaf under `<graph root>/published-queries`.
    QueryLeaf {
        /// Portable leaf name (lowercase ASCII letters, digits and `-`).
        folder: &'a str,
        /// Retire a directory occupying the leaf instead of refusing.
        replace: bool,
    },
    /// A fresh create-only leaf under a user-picked directory outside the graph.
    External {
        /// User-chosen parent directory (an OS path input).
        parent: &'a Path,
        /// Portable leaf name (lowercase ASCII letters, digits and `-`).
        leaf: &'a str,
    },
}

/// A staged site file writer. Each call writes and fsyncs one new file.
pub struct SiteWriter<'a> {
    store: &'a Store,
    stage: PublishStage,
    files: u64,
}

impl SiteWriter<'_> {
    /// Write a unique relative file name. Empty or absolute names, backslashes,
    /// empty components, `.`, and `..` are refused; writing the same name
    /// twice returns `AlreadyExists`. Cost O(bytes).
    pub fn write(&mut self, rel: &str, mut bytes: &[u8]) -> Result<(), IoError> {
        write_publish_stage_file(&self.stage, rel, &mut bytes).map_err(IoError::from)?;
        self.files += 1;
        Ok(())
    }

    /// Copy the graph file `source` to a new site file `rel` (named as for
    /// [`Self::write`]) through a fixed buffer, and return its length. The
    /// copy is of the file opened here: one renamed over or deleted meanwhile
    /// is still copied whole. One whose length or modification time changes
    /// during the copy fails, as does one longer than `max_bytes`
    /// (`TooLarge`, before anything is written). Cost O(bytes).
    pub fn copy(&mut self, rel: &str, source: &FileId, max_bytes: u64) -> Result<u64, StoreError> {
        let (input, before) = self.store.open_within(source, Some(max_bytes))?;
        #[cfg(test)]
        if let Some(change) = DURING_COPY.take() {
            change();
        }
        let mut bounded = (&input).take(before.len().saturating_add(1));
        let copied = write_publish_stage_file(&self.stage, rel, &mut bounded)
            .map_err(StoreError::from_io)?;
        let after = input.metadata().map_err(StoreError::from_io)?;
        if copied != before.len()
            || after.len() != before.len()
            || after.modified().ok() != before.modified().ok()
        {
            return Err(StoreError::Io(
                io::Error::other("it changed while it was being copied").into(),
            ));
        }
        self.files += 1;
        Ok(copied)
    }
}

/// A failed site export attempts to remove its unpublished stage. An early
/// setup failure or cleanup error may leave it on disk. Any retired previous
/// site remains under `logseq/.recycle/`.
#[derive(Debug)]
pub struct PublishFailed {
    /// Error that prevented the new site from being published.
    pub cause: IoError,
    /// Recovery location of the retired site, if retirement had completed.
    pub previous_kept: Option<PathBuf>,
}

/// A query export found an occupied destination without permission to replace it.
#[derive(Debug)]
pub struct DestinationOccupied(());

impl DestinationOccupied {
    /// Refuse an occupied destination unless the caller requested replacement.
    /// Use the observation from the plan or the commit without reading the disk again.
    pub fn refuse(occupied: bool, replace: bool) -> Result<(), Self> {
        if occupied && !replace {
            return Err(Self(()));
        }
        Ok(())
    }
}

/// The published site path is for handing to the OS or showing to the user.
#[derive(Debug)]
pub struct PublishReceipt {
    /// Published directory for an OS or browser handoff.
    pub site: PathBuf,
    /// Number of files emitted by the caller.
    pub files: u64,
    /// Recovery location of a previous site retired during successful replacement.
    pub previous_kept: Option<PathBuf>,
}

impl Store {
    /// Publish a create-only site under a directory explicitly picked by the
    /// user. The leaf must be a portable name. The parent must exist outside
    /// the graph; even a symlink into the graph is refused. Files are fsynced
    /// in an owned stage and the stage is moved without clobbering an existing
    /// leaf. A failure after the rename can leave a complete but unsynced site;
    /// inspect the named destination before retrying. Cost O(emitted bytes).
    fn publish_site_external(
        &self,
        parent: &Path,
        leaf: &str,
        emit: &mut dyn FnMut(&mut SiteWriter<'_>) -> Result<(), IoError>,
    ) -> Result<PublishReceipt, PublishFailed> {
        let failed = |error: io::Error| PublishFailed {
            cause: error.into(),
            previous_kept: None,
        };
        validate_leaf(leaf).map_err(failed)?;
        let parent = fs::canonicalize(parent).map_err(failed)?;
        let graph_root = fs::canonicalize(&self.graph.root).map_err(failed)?;
        if parent.starts_with(&graph_root) {
            return Err(failed(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "export destination is inside the graph",
            )));
        }
        let _writing = self.writing();
        if self.is_closed() {
            return Err(failed(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "store closed",
            )));
        }
        let stage = reserve_publish_stage_at(StageParent::External(&parent)).map_err(failed)?;
        let _cleanup = StageCleanup::new(&stage).map_err(failed)?;
        let mut writer = SiteWriter {
            store: self,
            stage,
            files: 0,
        };
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| emit(&mut writer))) {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                return Err(PublishFailed {
                    cause: error,
                    previous_kept: None,
                })
            }
            Err(_) => return Err(failed(io::Error::other("export callback panicked"))),
        }
        let files = writer.files;
        let out = parent.join(leaf);
        let PublishStage {
            path,
            root,
            dir,
            identity,
            ..
        } = writer.stage;
        tine_files::directory_durability::sync_directory_entry(&path).map_err(failed)?;
        drop(dir);
        match root.symlink_metadata(leaf) {
            Ok(_) => {
                return Err(failed(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "export folder already exists",
                )))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(failed(error)),
        }
        // This explicitly selected destination is outside the graph. Its
        // parent capability and stage identity are the guards, rather than
        // the graph-root mutation wrapper's containment witness.
        tine_files::no_replace::move_file_noreplace(&path, &out).map_err(failed)?;
        if !identity_from_path(&out).is_ok_and(|current| current == identity) {
            return Err(failed(io::Error::new(
                io::ErrorKind::InvalidData,
                "export stage changed during publication",
            )));
        }
        tine_files::directory_durability::sync_directory_entry(&parent).map_err(failed)?;
        Ok(PublishReceipt {
            site: out,
            files,
            previous_kept: None,
        })
    }

    /// Publish a static site to `dest` through one staged door. Each emitted
    /// file is fsynced in an owned stage, which then moves into place without
    /// replacing a concurrent winner. This does not emit a graph `Change`.
    /// Cost O(emitted bytes + previous-site retirement); a graph destination
    /// blocks page saves and other writes for the full operation, including
    /// the caller's `emit` closure and each output file's fsync. Prepare
    /// expensive content before calling and keep `emit` bounded; graph files go
    /// through [`SiteWriter::copy`], not through memory. `emit` must
    /// not call methods on this store: they can wait for the writer lock held
    /// here. A callback panic is returned as a failure after stage cleanup,
    /// so later store calls remain usable. Failure attempts to remove the
    /// reserved stage; an early setup or cleanup error may leave it on disk.
    ///
    /// - [`PublishDest::GraphSite`]: `<graph root>/publish`. The previous
    ///   site is retired into recovery; a concurrent directory that appears
    ///   at the destination stays live and causes an error rather than a
    ///   successful receipt, and the prior site remains in recovery.
    /// - [`PublishDest::QueryLeaf`]: a query leaf under `published-queries`.
    ///   Create refuses a concurrent winner; replace preserves the directory
    ///   occupying the leaf at commit and reports its recovery path on success
    ///   or later failure. Stage/retirement/install errors can leave complete
    ///   output or recovery on disk: inspect reported paths before retrying.
    /// - [`PublishDest::External`]: a create-only site under a directory
    ///   explicitly picked by the user. The leaf must be a portable name. The
    ///   parent must exist outside the graph; even a symlink into the graph is
    ///   refused. A collision or a changed stage refuses publication. A
    ///   failure after the rename can leave a complete but unsynced site;
    ///   inspect the named destination before retrying.
    pub fn publish(
        &self,
        dest: PublishDest<'_>,
        emit: &mut dyn FnMut(&mut SiteWriter<'_>) -> Result<(), IoError>,
    ) -> Result<PublishReceipt, PublishFailed> {
        match dest {
            PublishDest::GraphSite => self.publish_site_at(None, true, emit),
            PublishDest::QueryLeaf { folder, replace } => {
                self.publish_site_at(Some(folder), replace, emit)
            }
            PublishDest::External { parent, leaf } => {
                self.publish_site_external(parent, leaf, emit)
            }
        }
    }

    fn publish_site_at(
        &self,
        query_folder: Option<&str>,
        replace: bool,
        emit: &mut dyn FnMut(&mut SiteWriter<'_>) -> Result<(), IoError>,
    ) -> Result<PublishReceipt, PublishFailed> {
        let _writing = self.writing();
        if self.is_closed() {
            return Err(PublishFailed {
                cause: io::Error::new(io::ErrorKind::BrokenPipe, "store closed").into(),
                previous_kept: None,
            });
        }
        let setup = (|| {
            let out = match query_folder {
                Some(folder) => {
                    validate_leaf(folder)?;
                    let parent = self.graph.root.join("published-queries");
                    let parent = self.graph.ensure_write_target(&parent)?;
                    let out = parent.below(folder);
                    self.graph.create_folder_of(&out)?;
                    tine_files::directory_durability::sync_directory_entry(&self.graph.root)?;
                    self.graph.ensure_write_target(&out)?
                }
                None => self
                    .graph
                    .ensure_write_target(&self.graph.root.join("publish"))?,
            };
            let stage = reserve_publish_stage_at(StageParent::Graph(
                &out.folder().expect("publish output inside graph root"),
            ))?;
            Ok::<_, io::Error>((out, stage))
        })();
        let (out, stage) = setup.map_err(|cause| PublishFailed {
            cause: cause.into(),
            previous_kept: None,
        })?;
        let _cleanup = StageCleanup::new(&stage).map_err(|cause| PublishFailed {
            cause: cause.into(),
            previous_kept: None,
        })?;
        let mut writer = SiteWriter {
            store: self,
            stage,
            files: 0,
        };
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| emit(&mut writer))) {
            Ok(Ok(())) => {}
            Ok(Err(cause)) => {
                return Err(PublishFailed {
                    cause,
                    previous_kept: None,
                });
            }
            Err(_) => {
                return Err(PublishFailed {
                    cause: io::Error::other("static-site emit callback panicked").into(),
                    previous_kept: None,
                });
            }
        }
        let files = writer.files;
        let previous_kept = commit_publish_stage_report(&self.graph, writer.stage, &out, replace)
            .map_err(|(cause, previous_kept)| PublishFailed {
            cause: cause.into(),
            previous_kept,
        })?;
        Ok(PublishReceipt {
            site: out.into_path(),
            files,
            previous_kept,
        })
    }
}

fn validate_leaf(leaf: &str) -> io::Result<()> {
    if leaf.is_empty()
        || leaf.len() > 80
        || leaf.starts_with('-')
        || leaf.ends_with('-')
        || !leaf
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid export folder",
        ));
    }
    Ok(())
}

/// Inspect a portable query leaf without creating output. Returns its display
/// path, whether it exists, the first unused -N suggestion on collision, and
/// optional bounded bytes of its previous app snapshot. Unavailable snapshot
/// evidence is None; it never prevents a count-only review.
/// Cost O(colliding sibling names + requested snapshot bytes). Unsafe layout errors refuse review;
/// the suggestion is advisory, and commit never reallocates a chosen name.
pub fn query_publication_destination(
    store: &Store,
    folder: &str,
    snapshot_byte_limit: Option<u64>,
) -> io::Result<(String, bool, Option<String>, Option<Vec<u8>>)> {
    validate_leaf(folder)?;
    let parent = store.graph.root.join("published-queries");
    store.graph.ensure_write_target(&parent.join(folder))?;
    let exists = |name: &str| match fs::symlink_metadata(parent.join(name)) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    };
    let occupied = exists(folder)?;
    let mut suggested = None;
    if occupied {
        for n in 2u32.. {
            let suffix = format!("-{n}");
            let stem = folder[..folder.len().min(80 - suffix.len())].trim_end_matches('-');
            let candidate = format!("{stem}{suffix}");
            if !exists(&candidate)? {
                suggested = Some(candidate);
                break;
            }
        }
    }
    Ok((
        parent.join(folder).display().to_string(),
        occupied,
        suggested,
        snapshot_byte_limit
            .filter(|_| occupied)
            .and_then(|limit| query_publication_snapshot(store, folder, limit).ok()),
    ))
}

/// Read only the existing query leaf's app snapshot, confined to the graph
/// capability even through symlinks. No lock, publication or graph mutation.
/// Cost O(snapshot bytes), bounded before allocation and during the read.
fn query_publication_snapshot(store: &Store, folder: &str, max_bytes: u64) -> io::Result<Vec<u8>> {
    validate_leaf(folder)?;
    if store.is_closed() {
        return Err(io::Error::new(io::ErrorKind::BrokenPipe, "store closed"));
    }
    let root = Dir::open_ambient_dir(&store.graph.root, ambient_authority())?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        // A replaced snapshot must not block the planning worker as a FIFO.
        options.custom_flags(libc::O_NONBLOCK);
    }
    let input = root.open_with(
        format!("published-queries/{folder}/app/snapshot.json"),
        &options,
    )?;
    let metadata = input.metadata()?;
    if !metadata.is_file() || metadata.len() > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "snapshot is not a bounded regular file",
        ));
    }
    let mut bytes = Vec::new();
    input
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "snapshot exceeds byte limit",
        ));
    }
    Ok(bytes)
}

struct PublishRecovery {
    path: WriteTarget,
    dir: Dir,
}

#[cfg(target_os = "windows")]
fn dir_identity(dir: &Dir, path: &Path) -> io::Result<FileIdentity> {
    let capability = identity_from_file(dir.try_clone()?.into_std_file())?;
    let share_delete = identity_from_path(path)?;
    if capability != share_delete {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "static-publish staging path changed while binding its identity",
        ));
    }
    Ok(share_delete)
}

#[cfg(not(target_os = "windows"))]
fn dir_identity(dir: &Dir, _path: &Path) -> io::Result<FileIdentity> {
    identity_from_file(dir.try_clone()?.into_std_file())
}

#[cfg(test)]
fn reserve_publish_stage(graph: &Graph) -> io::Result<PublishStage> {
    reserve_publish_stage_at(StageParent::Graph(&graph.ensure_write_target(&graph.root)?))
}

enum StageParent<'a> {
    Graph(&'a WriteTarget),
    External(&'a Path),
}

fn reserve_publish_stage_at(parent: StageParent<'_>) -> io::Result<PublishStage> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let parent: &Path = match parent {
        StageParent::Graph(target) => target,
        StageParent::External(path) => path,
    };
    let root = Dir::open_ambient_dir(parent, ambient_authority())?;
    for _ in 0..128 {
        let name = format!(
            ".tine-publish-stage-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        );
        let path = parent.join(&name);
        match root.create_dir(&name) {
            Ok(()) => {
                #[cfg(test)]
                STAGES_CREATED.set(STAGES_CREATED.get() + 1);
                let dir = root.open_dir(&name)?;
                let identity = dir_identity(&dir, &path)?;
                return Ok(PublishStage {
                    path,
                    root,
                    dir,
                    identity,
                });
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not reserve a unique static-publish staging directory",
    ))
}

/// Create `name` in the stage from `source`, make it durable and return its
/// length. A file source is copied by the kernel where it can be.
fn write_publish_stage_file(
    stage: &PublishStage,
    name: &str,
    source: &mut impl Read,
) -> io::Result<u64> {
    let relative = Path::new(name);
    if name.is_empty()
        || name.contains('\\')
        || name
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        || relative.is_absolute()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "static-publish output name must be one file",
        ));
    }
    publish_stage_write_race_hook(stage)?;
    // All generation is relative to the directory handle reserved above. A
    // rename plus symlink/junction replacement of the ambient stage pathname
    // therefore cannot redirect an open or truncate outside the graph.
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    if let Some(parent) = relative
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        stage.dir.create_dir_all(parent)?;
    }
    let mut file = stage.dir.open_with(relative, &options)?.into_std();
    let written = io::copy(source, &mut file)?;
    file.sync_all()?;
    // Directory entries for nested app/asset paths must be durable before the
    // leaf is installed (crash/power-loss boundary, storage-contract.md).
    let mut parent = relative.parent();
    while let Some(dir) = parent {
        tine_files::directory_durability::sync_directory_entry(&stage.path.join(dir))?;
        parent = dir.parent();
    }
    Ok(written)
}

fn remove_publish_stage(root: &Dir, name: &std::ffi::OsStr) -> io::Result<()> {
    root.remove_dir_all(name)
}

#[cfg(test)]
thread_local! {
    static STAGES_CREATED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static PUBLISH_STAGE_WRITE_SWAP: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static PUBLISH_RECOVERY_SWAP: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static DURING_COPY: std::cell::Cell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn replace_bound_dir_path(path: &Path, outside: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let displaced = path.with_file_name(format!(
            "{}.displaced",
            path.file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("bound")
        ));
        fs::rename(path, &displaced)?;
        symlink(outside, path)
    }
    #[cfg(not(unix))]
    {
        let _ = (path, outside);
        Ok(())
    }
}

#[cfg(test)]
fn publish_stage_write_race_hook(stage: &PublishStage) -> io::Result<()> {
    PUBLISH_STAGE_WRITE_SWAP.with(|outside| match outside.borrow_mut().take() {
        Some(outside) => replace_bound_dir_path(&stage.path, &outside),
        None => Ok(()),
    })
}

#[cfg(not(test))]
fn publish_stage_write_race_hook(_stage: &PublishStage) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
fn publish_recovery_race_hook(recovery: &PublishRecovery) -> io::Result<()> {
    PUBLISH_RECOVERY_SWAP.with(|outside| match outside.borrow_mut().take() {
        Some(outside) => replace_bound_dir_path(&recovery.path, &outside),
        None => Ok(()),
    })
}

#[cfg(not(test))]
fn publish_recovery_race_hook(_recovery: &PublishRecovery) -> io::Result<()> {
    Ok(())
}

fn reserve_publish_recovery(graph: &Graph, root: &Dir) -> io::Result<PublishRecovery> {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let recovery_rel = Path::new(crate::model::TRASH_REL);
    let recovery = graph.ensure_write_target(&graph.root.join(recovery_rel))?;
    root.create_dir_all(recovery_rel)?;
    let recovery_root = root.open_dir(recovery_rel)?;
    for rel in [crate::model::TRASH_REL, "logseq", ""] {
        tine_files::directory_durability::sync_directory_entry(&graph.root.join(rel))?;
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    for _ in 0..128 {
        let name = format!(
            "{stamp}-{}__previous-publish",
            SEQ.fetch_add(1, Ordering::Relaxed)
        );
        match recovery_root.create_dir(&name) {
            Ok(()) => {
                tine_files::directory_durability::sync_directory_entry(&recovery)?;
                return Ok(PublishRecovery {
                    path: recovery.below(&name),
                    dir: recovery_root.open_dir(&name)?,
                });
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not reserve static-publish recovery directory",
    ))
}

fn commit_publish_stage_report(
    graph: &Graph,
    stage: PublishStage,
    out: &Path,
    replace: bool,
) -> Result<Option<PathBuf>, (io::Error, Option<PathBuf>)> {
    graph
        .ensure_write_target(out)
        .map_err(|error| (error, None))?;
    tine_files::directory_durability::sync_directory_entry(&stage.path)
        .map_err(|error| (error, None))?;
    let PublishStage {
        path,
        root,
        dir,
        identity,
        ..
    } = stage;
    // Windows refuses to rename a directory while this capability is open.
    // Every file is already synced and the stable identity above survives the
    // close for the post-move replacement check.
    drop(dir);

    let parent_identity = dir_identity(&root, out.parent().unwrap()).map_err(|e| (e, None))?;
    if !identity_from_path(out.parent().unwrap()).is_ok_and(|live| live == parent_identity) {
        return Err((
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "publication parent changed before commit",
            ),
            None,
        ));
    }

    // Reject a pre-existing alias without touching it. A replacement racing the
    // check is moved as an inode into bound recovery and rejected there; it is
    // never followed for a write.
    let leaf = out.file_name().unwrap();
    let graph_dir =
        Dir::open_ambient_dir(&graph.root, ambient_authority()).map_err(|e| (e, None))?;
    let old_recovery = match root.symlink_metadata(leaf) {
        Ok(metadata) => {
            DestinationOccupied::refuse(true, replace).map_err(|_| (io::Error::new(io::ErrorKind::AlreadyExists, "another export occupies the destination; replace it or choose a separate folder"), None))?;
            if !metadata.is_dir() || metadata.file_type().is_symlink() {
                return Err((
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "static-publish output is not a real directory",
                    ),
                    None,
                ));
            }
            let recovery =
                reserve_publish_recovery(graph, &graph_dir).map_err(|error| (error, None))?;
            publish_recovery_race_hook(&recovery).map_err(|error| (error, None))?;
            rename_publish_entry(&root, leaf, &recovery, "previous")
                .map_err(|error| (error, None))?;
            let previous = recovery.path.join("previous");
            let retired = recovery
                .dir
                .symlink_metadata("previous")
                .map_err(|error| (error, Some(previous.clone())))?;
            if !retired.is_dir() || retired.file_type().is_symlink() {
                return Err((
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "static-publish output changed during retirement",
                    ),
                    Some(previous),
                ));
            }
            tine_files::directory_durability::sync_directory_entry(&recovery.path)
                .and_then(|_| {
                    tine_files::directory_durability::sync_directory_entry(out.parent().unwrap())
                })
                .map_err(|e| (e, Some(previous)))?;
            publication_pause("retired");
            Some(recovery)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err((error, None)),
    };

    let previous_kept = old_recovery
        .as_ref()
        .map(|recovery| recovery.path.join("previous"));

    publication_pause("before-install");
    let checked_out = graph
        .ensure_write_target(out)
        .map_err(|error| (error, previous_kept.clone()))?;
    if let Err(error) = crate::model::move_file_noreplace(&path, &checked_out) {
        // The previous site stays complete in conflict recovery. Avoid a
        // compare-then-replace restoration that could clobber a late winner.
        return Err((error, previous_kept));
    }
    let out_meta = fs::symlink_metadata(out).map_err(|error| (error, previous_kept.clone()))?;
    let same_stage = out_meta.is_dir()
        && !out_meta.file_type().is_symlink()
        && identity_from_path(out).is_ok_and(|live| live == identity);
    if same_stage {
        tine_files::directory_durability::sync_directory_entry(out.parent().unwrap())
            .map_err(|e| (e, previous_kept.clone()))?;
        return Ok(previous_kept);
    }

    // A replaced stage must never remain live. Move it through the bound graph
    // and recovery directory handles; the previous complete site is already
    // retained separately and is not overwritten during automatic recovery.
    let bad = reserve_publish_recovery(graph, &graph_dir)
        .map_err(|error| (error, previous_kept.clone()))?;
    let _ = rename_publish_entry(&root, leaf, &bad, "invalid-stage");
    Err((
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "static-publish staging directory changed during commit",
        ),
        previous_kept,
    ))
}

fn rename_publish_entry(
    root: &Dir,
    leaf: &std::ffi::OsStr,
    recovery: &PublishRecovery,
    name: &str,
) -> io::Result<()> {
    root.rename(leaf, &recovery.dir, name)
}

#[cfg(test)]
mod cleanup_tests {
    use super::*;

    #[test]
    fn external_export_refuses_graph_parent_before_staging() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("pages");
        fs::create_dir(&parent).unwrap();
        let store = Store::open(dir.path(), Default::default()).unwrap().0;
        let before = STAGES_CREATED.get();
        let result = store.publish(
            PublishDest::External {
                parent: &parent,
                leaf: "site",
            },
            &mut |writer| writer.write("index.html", b"export"),
        );
        assert_eq!(STAGES_CREATED.get(), before);
        assert_eq!(
            result.unwrap_err().cause.kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(fs::read_dir(parent).unwrap().count(), 0);
    }

    #[test]
    fn rg7_publish_cleanup_keeps_its_bound_scope_after_another_check() {
        let dir = tempfile::tempdir().unwrap();
        let graph = Graph::open(dir.path());
        let stage = reserve_publish_stage(&graph).unwrap();
        let cleanup = StageCleanup::new(&stage).unwrap();
        graph
            .ensure_write_target(&dir.path().join("unrelated"))
            .unwrap();
        let path = stage.path.clone();
        // Match callback teardown: close the stage capability before cleanup
        // removes the directory (required by Windows sharing semantics).
        drop(stage);
        drop(cleanup);
        assert!(!path.exists());
    }
}

// Process-level interruption/race hooks are compiled only for fixture tests.
fn publication_pause(point: &str) {
    #[cfg(feature = "test-faults")]
    if std::env::var("TINE_PUBLICATION_PAUSE").as_deref() == Ok(point) {
        if let Ok(marker) = std::env::var("TINE_PUBLICATION_MARKER") {
            while !Path::new(&format!("{marker}.continue")).exists() {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }
    let _ = point;
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Write as _;
    use std::os::unix::fs::symlink;

    fn stage_names(root: &Path) -> Vec<String> {
        fs::read_dir(root)
            .unwrap()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.starts_with(".tine-publish-stage-"))
            .collect()
    }

    #[test]
    fn failed_publish_removes_its_reserved_stage() {
        let (base, _) = roots("cleanup-on-error");
        let store = Store::open(&base, Default::default()).unwrap().0;
        let result = store.publish(crate::publish::PublishDest::GraphSite, &mut |writer| {
            writer.write("index.html", b"partial")?;
            Err(io::Error::other("emit failed").into())
        });
        assert!(result.is_err());
        assert!(stage_names(&base).is_empty());

        fs::write(base.join("publish"), b"not a directory").unwrap();
        let result = store.publish(crate::publish::PublishDest::GraphSite, &mut |writer| {
            writer.write("index.html", b"partial")
        });
        assert!(result.is_err());
        assert!(stage_names(&base).is_empty());
    }

    #[test]
    fn panicking_emit_cleans_stage_and_leaves_writer_usable() {
        let (base, _) = roots("panic-on-emit");
        let store = Store::open(&base, Default::default()).unwrap().0;
        let failed = store.publish(crate::publish::PublishDest::GraphSite, &mut |writer| {
            writer.write("index.html", b"partial")?;
            panic!("injected emitter panic")
        });
        assert!(failed.is_err());
        assert!(stage_names(&base).is_empty());
        let published = store
            .publish(crate::publish::PublishDest::GraphSite, &mut |writer| {
                writer.write("index.html", b"complete")
            })
            .unwrap();
        assert_eq!(published.files, 1);
        assert_eq!(
            fs::read(base.join("publish/index.html")).unwrap(),
            b"complete"
        );
        store.close();
    }

    /// Copy `assets/a.bin`, running `change` on it between its opening and the
    /// copy: what the copy answered and what the site then holds.
    fn copy_while(change: fn(&Path)) -> (Result<u64, String>, Option<Vec<u8>>) {
        let (base, _) = roots("copy-while");
        fs::create_dir_all(base.join("assets")).unwrap();
        let source = base.join("assets/a.bin");
        fs::write(&source, b"old bytes").unwrap();
        let store = Store::open(&base, Default::default()).unwrap().0;
        let id = store.file_id(crate::Area::Assets, "a.bin").unwrap();
        DURING_COPY.set(Some(Box::new(move || change(&source))));
        let mut copied = None;
        let published = store.publish(crate::publish::PublishDest::GraphSite, &mut |writer| {
            let result = writer.copy("a.bin", &id, 100);
            let failed = result.is_err();
            copied = Some(result.map_err(|e| io::Error::from(e).to_string()));
            match failed {
                true => Err(io::Error::other("stopped").into()),
                false => Ok(()),
            }
        });
        assert!(stage_names(&base).is_empty());
        let site = published
            .ok()
            .map(|r| fs::read(r.site.join("a.bin")).unwrap());
        (copied.unwrap(), site)
    }

    #[test]
    fn a_file_written_in_place_during_its_copy_is_not_published() {
        for change in [
            (|path: &Path| fs::write(path, b"new bytes, longer").unwrap()) as fn(&Path),
            |path| {
                let file = fs::OpenOptions::new().write(true).open(path).unwrap();
                (&file).write_all(b"NEW").unwrap();
                let past = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1);
                file.set_modified(past).unwrap();
            },
        ] {
            let (copied, site) = copy_while(change);
            assert!(copied.unwrap_err().contains("changed while"));
            assert_eq!(site, None);
        }
    }

    #[test]
    fn a_file_renamed_over_or_removed_during_its_copy_is_copied_whole() {
        for change in [
            (|path: &Path| {
                let next = path.with_file_name("next");
                fs::write(&next, b"replacement").unwrap();
                fs::rename(next, path).unwrap();
            }) as fn(&Path),
            |path| fs::rename(path, path.with_file_name("gone")).unwrap(),
        ] {
            let (copied, site) = copy_while(change);
            assert_eq!(copied, Ok(9));
            assert_eq!(site.as_deref(), Some(&b"old bytes"[..]));
        }
    }

    fn roots(label: &str) -> (PathBuf, PathBuf) {
        let base = crate::test_support::fresh_dir(&format!("tine-publish-{label}-"));
        let outside = crate::test_support::fresh_dir(&format!("tine-publish-{label}-outside-"));
        fs::create_dir_all(&base).unwrap();
        fs::create_dir_all(&outside).unwrap();
        (base, outside)
    }

    #[test]
    fn external_publication_is_atomic_and_never_enters_the_graph() {
        let (base, outside) = roots("external-destination");
        let store = Store::open(&base, Default::default()).unwrap().0;
        let first = store
            .publish_site_external(&outside, "selected", &mut |writer| {
                writer.write("index.html", b"first")
            })
            .unwrap();
        assert_eq!(
            first.site,
            fs::canonicalize(&outside).unwrap().join("selected")
        );
        assert_eq!(fs::read(first.site.join("index.html")).unwrap(), b"first");
        assert!(!base.join("selected").exists());
        assert!(store
            .publish_site_external(&outside, "selected", &mut |writer| {
                writer.write("index.html", b"second")
            })
            .is_err());
        assert_eq!(
            fs::read(outside.join("selected/index.html")).unwrap(),
            b"first"
        );
        assert!(store
            .publish_site_external(&base, "inside", &mut |writer| {
                writer.write("index.html", b"leak")
            })
            .is_err());
        assert!(!base.join("inside").exists());
        store.close();
    }

    #[test]
    fn publish_commit_never_writes_through_a_replaced_output_symlink() {
        let (base, outside) = roots("output-swap");
        fs::write(outside.join("index.html"), "outside sentinel").unwrap();
        let graph = Graph::open(&base);
        let stage = reserve_publish_stage(&graph).unwrap();
        write_publish_stage_file(&stage, "index.html", &mut &b"generated"[..]).unwrap();
        symlink(&outside, base.join("publish")).unwrap();
        assert!(commit_publish_stage_report(&graph, stage, &base.join("publish"), true).is_err());
        assert_eq!(
            fs::read_to_string(outside.join("index.html")).unwrap(),
            "outside sentinel"
        );
        assert!(fs::symlink_metadata(base.join("publish"))
            .unwrap()
            .file_type()
            .is_symlink());
    }

    #[test]
    fn publish_stage_handle_survives_ambient_symlink_swap_without_outside_write() {
        let (base, outside) = roots("stage-swap");
        fs::write(outside.join("style.css"), "outside sentinel").unwrap();
        PUBLISH_STAGE_WRITE_SWAP.with(|slot| *slot.borrow_mut() = Some(outside.clone()));
        let store = Store::open(&base, Default::default()).unwrap().0;
        let result = store.publish(crate::publish::PublishDest::GraphSite, &mut |writer| {
            writer.write("style.css", b"generated")?;
            writer.write("public.html", b"generated page")
        });
        assert!(result.is_err());
        assert_eq!(
            fs::read_to_string(outside.join("style.css")).unwrap(),
            "outside sentinel"
        );
        assert!(!outside.join("public.html").exists());
    }

    #[test]
    fn publish_recovery_handle_survives_ambient_symlink_swap_without_outside_move() {
        let (base, outside) = roots("recovery-swap");
        fs::create_dir_all(base.join("publish")).unwrap();
        fs::write(base.join("publish/index.html"), "previous site").unwrap();
        fs::write(outside.join("previous"), "outside sentinel").unwrap();
        PUBLISH_RECOVERY_SWAP.with(|slot| *slot.borrow_mut() = Some(outside.clone()));
        let store = Store::open(&base, Default::default()).unwrap().0;
        let receipt = store
            .publish(crate::publish::PublishDest::GraphSite, &mut |writer| {
                writer.write("index.html", b"generated")
            })
            .unwrap();
        assert!(receipt.site.join("index.html").exists());
        assert_eq!(
            fs::read_to_string(outside.join("previous")).unwrap(),
            "outside sentinel"
        );
        let conflicts = base.join("logseq/.recycle");
        assert!(fs::read_dir(conflicts)
            .unwrap()
            .flatten()
            .any(|entry| entry.path().join("previous/index.html").exists()));
    }
}

//! Shared atomic writes for store and device files.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use super::platform_step::at;
use super::regular_file::read_app_text;

mod leftover;
use leftover::writing;
pub use leftover::{interrupted_save, keep_displaced};

/// The sequence part of every [`temp_path`] this file makes.
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// The longest file name every Tine platform accepts: 255 bytes on Linux,
/// Android and macOS; Windows counts 255 UTF-16 units, never more than the
/// UTF-8 byte count.
const NAME_MAX_BYTES: usize = 255;
/// A temp name may always use this many bytes, even beside a short target.
const TEMP_NAME_FLOOR: usize = 100;

/// Every tag a current [`temp_path`] writer gives its temp, one per writer.
/// The writers' list: a writer names its temp by a variant. [`parse_temp_name`]
/// accepts exactly these suffixes and the shipped-only [`LEGACY_TEMP_TAGS`],
/// so a user's file that only looks alike (`.report.2026.11.backup.tmp`) is
/// never taken for Tine's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TempTag {
    /// A replacing save ([`atomic_write`], [`PreparedWrite::publish_if`]).
    Replace,
    /// A create-new publication ([`atomic_write_new`]).
    New,
    /// An owner-only write ([`atomic_write_private`]).
    Private,
    /// Restore's copy of a file into a new name.
    Restore,
    /// A streamed capture into a new name.
    Capture,
    /// A replacing save's temp from its move before the exchange, then the
    /// entry the exchange displaced ([`PreparedWrite::publish_if`]); launch
    /// takes a leftover by its kind ([`keep_displaced`]).
    Displaced,
}

impl TempTag {
    pub(crate) const ALL: [Self; 6] = [
        Self::Replace,
        Self::New,
        Self::Private,
        Self::Restore,
        Self::Capture,
        Self::Displaced,
    ];

    /// The text the tag puts before `.tmp`.
    pub(crate) const fn suffix(self) -> &'static str {
        match self {
            Self::Replace => "",
            Self::New => ".new",
            Self::Private => ".private",
            Self::Restore => ".restore",
            Self::Capture => ".capture",
            Self::Displaced => ".displaced",
        }
    }

    /// Whether `name` is a temp of this tag, whatever file it was for. O(name length), no I/O.
    pub fn is_temp(self, name: &str) -> bool {
        parse_temp_name(name).is_some_and(|(_, tag)| tag == self.suffix())
    }

    /// Whether `name` is a temp of this tag that a run of Tine, this or an
    /// earlier one, can have made for `path` ([`temp_path`]). Two long names can
    /// share a shortened one. O(name length), no I/O.
    pub fn is_temp_of(self, name: &OsStr, path: &Path) -> bool {
        let Some(name) = name.to_str() else {
            return false;
        };
        parse_temp_name(name).is_some_and(|(carried, tag)| {
            let end = name.len() - tag.len() - ".tmp".len();
            tag == self.suffix() && temp_name(path, &name[1 + carried.len()..end], self) == name
        })
    }
}

/// Same-directory temp for `path`: `.{name}.{pid}.{seq}{tag}.tmp`. Its name is
/// never longer than `max(target name, TEMP_NAME_FLOOR)` bytes, so the temp fits
/// whenever the target does (C3W W1 / L04: the name + ~20 bytes made every save
/// of a 231–255-byte page name, e.g. an 80-CJK-char title OG writes in place,
/// fail with ENAMETOOLONG). When shortening, the stem is cut at a char boundary
/// and a short extension is kept, so [`parse_temp_name`] still finds a page
/// temp's extension; uniqueness comes from pid + seq alone. The only temp-name
/// format in tine-store for a user-named target (C3Y Y1; guarded by
/// `tests/c3y_derived_names_guard.rs`). The tags: [`TempTag`]. A
/// [`TempTag::Displaced`] name may take all of NAME_MAX: a move to it that
/// fails only refuses the swap ([`carries_target`]).
pub fn temp_path(path: &Path, seq: u64, tag: TempTag) -> PathBuf {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let unique = format!(".{}.{seq}", std::process::id());
    dir.join(temp_name(path, &unique, tag))
}

/// The name [`temp_path`] gives; `unique` is `.{pid}.{seq}`.
fn temp_name(path: &Path, unique: &str, tag: TempTag) -> String {
    let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("page");
    let suffix = format!("{unique}{}.tmp", tag.suffix());
    let limit = match tag {
        TempTag::Displaced => NAME_MAX_BYTES,
        _ => fname.len().max(TEMP_NAME_FLOOR).min(NAME_MAX_BYTES),
    };
    let (stem, ext) = split_short_ext(fname);
    fit_name(".", stem, &format!("{ext}{suffix}"), limit)
}

/// Whether the displaced name `displaced` and every conflict copy name
/// [`conflict_copy`] can give carry `target`'s name whole, so launch's
/// [`keep_displaced`] and the sync-copy pairing name the page it was
/// displaced from. Not (a name past 210 bytes): no swap, 2a's rename.
fn carries_target(displaced: &Path, target: &Path) -> bool {
    fn name(path: &Path) -> Option<&str> {
        path.file_name().and_then(|s| s.to_str())
    }
    let widest = copy_mark(&utc_stamp(std::time::UNIX_EPOCH), 9);
    match (name(displaced).and_then(parse_temp_name), name(target)) {
        (Some((carried, _)), Some(target)) => {
            carried == target && whole_copy_name(target, &widest).is_some()
        }
        _ => false,
    }
}

/// Tags a shipped release's temp writer put before `.tmp` that no current
/// writer does: parse-only, so the scratch a crash of that release left in a
/// graph stays Tine's (review of 5582895519, B1). Found by reading every temp
/// writer at every `v*` tag; each entry names the releases that wrote it and
/// where. The pid is `std::process::id()` and the sequence an `AtomicU64` in
/// all of them, as in [`temp_path`].
const LEGACY_TEMP_TAGS: [&str; 4] = [
    // Asset import copy, v0.3.0 to v0.7.0-beta.1: v0.3.0
    // crates/tine-core/src/model.rs:3123, v0.5.0 crates/tine-core/src/model.rs:3954,
    // v0.6.987 crates/tine-core/src/model/atomic_copy.rs:17, v0.7.0-beta.1
    // crates/tine-store/src/model.rs:4849.
    ".import",
    // Expected-bytes replace, its staged copy, v0.6.985 to v0.6.987:
    // crates/tine-core/src/filesystem_durability/atomic_fs.rs:220.
    ".stage",
    // Expected-bytes replace, its publication, v0.6.97 to v0.6.987: v0.6.97
    // crates/tine-core/src/model.rs:23827, v0.6.987
    // crates/tine-core/src/filesystem_durability/atomic_fs.rs:221.
    ".publish",
    // Projection page temp, v0.6.90 to v0.6.987: v0.6.90
    // crates/tine-core/src/model.rs:29552, v0.6.987
    // crates/tine-core/src/model/projection_rename.rs:12 (name made at :120).
    ".projection",
];

/// The largest pid a writer formats: `std::process::id()` is a `u32`.
const PID_MAX: u128 = u32::MAX as u128;
/// The largest sequence a writer formats: every temp sequence is an `AtomicU64`.
const SEQ_MAX: u128 = u64::MAX as u128;
/// The largest millisecond stamp `trash_stamp` formats: `Duration::as_millis`
/// of the longest `Duration` (a `u128` type, but no writer gets past this;
/// model check of c897398d8).
const MILLIS_MAX: u128 = std::time::Duration::MAX.as_millis();

/// Whether `part` is an unsigned integer of at most `max` exactly as the
/// writers format one (`{}` of a `u32`, `u64` or `u128`): decimal digits, no
/// sign, no leading zero except `0` itself. `01` or a value past the writer's
/// type is no name a writer makes (review of 5582895519, B2).
fn writer_number(part: &str, max: u128) -> bool {
    let canonical = part == "0" || part.bytes().next().is_some_and(|b| b != b'0');
    canonical
        && part.bytes().all(|b| b.is_ascii_digit())
        && part.parse::<u128>().is_ok_and(|number| number <= max)
}

/// The one reader of [`temp_path`]'s names: `(target name, tag)` for
/// `.{name}.{pid}.{seq}{tag}.tmp`, with a name a file can have (not empty,
/// `.` or `..`: a writer takes it from a file), pid and seq as the
/// writers format them ([`writer_number`]) and a tag of [`TempTag::ALL`] or
/// [`LEGACY_TEMP_TAGS`], nothing else. For a shortened temp the target name is
/// the one the temp carries (the cut stem and its kept extension), not the
/// full name: the cut is not reversible. Each watcher keeps its own folder
/// scope. O(name length × 9), no I/O.
/// A name a file can carry: what a temp writer's target name always is.
fn is_file_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
}

pub(crate) fn parse_temp_name(name: &str) -> Option<(&str, &'static str)> {
    let stem = name.strip_prefix('.')?.strip_suffix(".tmp")?;
    TempTag::ALL
        .into_iter()
        .map(TempTag::suffix)
        .chain(LEGACY_TEMP_TAGS)
        .find_map(|tag| {
            let (before, seq) = stem.strip_suffix(tag)?.rsplit_once('.')?;
            let (target, pid) = before.rsplit_once('.')?;
            (writer_number(seq, SEQ_MAX) && writer_number(pid, PID_MAX) && is_file_name(target))
                .then_some((target, tag))
        })
}

/// The kinds of fixed-form temp, one per writer that makes one. The one list:
/// [`fixed_temp_name`] spells a kind and [`is_fixed_temp_name`] accepts exactly
/// these, so a user's `.tine-report.tmp` is never taken for Tine's. Both have
/// kept their shape since they first shipped (`.tine-restore-{pid}-{seq}.tmp`
/// from v0.5.10 src-tauri/src/backup.rs:832, `.tine-tx-{ms}-{seq}.tmp` from
/// v0.7.0-beta.1 crates/tine-store/src/transaction.rs:1072), so no fixed shape
/// is legacy-only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FixedTempKind {
    /// A streamed transaction's stage: `{ms}-{seq}` (`trash_stamp`).
    Tx,
    /// Restore's directory-handle copy: `{pid}-{seq}`.
    Restore,
}

impl FixedTempKind {
    pub(crate) const ALL: [Self; 2] = [Self::Tx, Self::Restore];

    const fn word(self) -> &'static str {
        match self {
            Self::Tx => "tx",
            Self::Restore => "restore",
        }
    }

    /// The largest first number of the unique part, by its writer's type.
    const fn first_max(self) -> u128 {
        match self {
            Self::Tx => MILLIS_MAX,
            Self::Restore => PID_MAX,
        }
    }
}

/// Whether `unique` has the shape `kind`'s writer gives it: `{first}-{seq}`,
/// both [`writer_number`]s (a millisecond stamp or a pid, then a sequence).
fn fixed_unique(kind: FixedTempKind, unique: &str) -> bool {
    unique.split_once('-').is_some_and(|(first, seq)| {
        writer_number(first, kind.first_max()) && writer_number(seq, SEQ_MAX)
    })
}

/// The fixed-form temp `.tine-{kind}-{unique}.tmp`, for scratch that has no
/// user-named target of its own (restore's directory-handle copy, a streamed
/// transaction's stage). `unique` is `{first}-{seq}` ([`fixed_unique`]). Never
/// shortened: `kind` and `unique` are Tine's.
pub fn fixed_temp_name(kind: FixedTempKind, unique: &str) -> String {
    debug_assert!(fixed_unique(kind, unique), "{unique}");
    format!(".tine-{}-{unique}.tmp", kind.word())
}

/// Whether `name` is a [`fixed_temp_name`]: one of [`FixedTempKind::ALL`] and
/// its writer's unique part, nothing else. O(name length), no I/O.
pub(crate) fn is_fixed_temp_name(name: &str) -> bool {
    let Some(body) = name
        .strip_prefix(".tine-")
        .and_then(|rest| rest.strip_suffix(".tmp"))
    else {
        return false;
    };
    FixedTempKind::ALL.into_iter().any(|kind| {
        body.strip_prefix(kind.word())
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|unique| fixed_unique(kind, unique))
    })
}

/// Whether the file name `name` is Tine scratch: one this version or a
/// shipped one could have written as a temp, i.e. a [`temp_path`] temp of any
/// target with a current or legacy tag ([`parse_temp_name`]), or a
/// [`fixed_temp_name`], numbers as the writers format them. The one answer:
/// the graph and asset watchers, Git autocommit and pull resume only ask it. A user's file spelled
/// exactly like one is taken as scratch: it is a name Tine writes. Guarded by
/// `tests/temp_name_owner_guard.rs`. O(name length), no I/O.
pub fn is_temp_name(name: &str) -> bool {
    is_fixed_temp_name(name) || parse_temp_name(name).is_some()
}

/// A trash or conflict-copy name `{prefix}{name}` (prefix = stamp + reason)
/// that fits NAME_MAX whenever `name` itself does: the stem is cut at a char
/// boundary and its extension kept, so the copy is still recognized by kind
/// and recoverable; the unique stamp in `prefix` survives intact (C3Y Y2).
pub fn prefixed_name(prefix: &str, name: &str) -> String {
    let (stem, ext) = split_short_ext(name);
    fit_name(prefix, stem, ext, NAME_MAX_BYTES)
}

/// A collision candidate `{stem}{mark}{ext}` (e.g. `_1`) that fits NAME_MAX
/// whenever the uncollided name does (C3Y Y2).
pub fn marked_name(stem: &str, mark: &str, ext: &str) -> String {
    fit_name("", stem, &format!("{mark}{ext}"), NAME_MAX_BYTES)
}

/// A probe of a derived name (the `.md`/`.org` twin) that the filesystem
/// reports absent or unable to exist — a 255-byte `.md` page's `.org` twin is
/// 256 bytes — found nothing (C3Y Y3: the twin probe used to fail the create).
pub fn names_nothing(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::InvalidFilename
    )
}

// GH #811: the mtime reset after a replacing rename on Android is best
// effort; its outcomes are counted process-wide, for the storage
// diagnostics (`androidMtimeReset`). Kept here, not in
// `storage_diag`, because the app crate also includes this file.
#[cfg(target_os = "android")]
#[allow(dead_code)]
pub static ANDROID_MTIME_RESET_SUCCEEDED: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
#[cfg(target_os = "android")]
#[allow(dead_code)]
pub static ANDROID_MTIME_RESET_FAILED: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// `path`'s mtime without opening it (utimensat, the atime untouched): one
/// FUSE SETATTR on Android shared storage, and no open there.
#[cfg(target_os = "android")]
fn set_modified_at(path: &Path, modified: SystemTime) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let since = modified
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(io::Error::other)?;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
    let times = [
        libc::timespec {
            tv_sec: 0,
            tv_nsec: libc::UTIME_OMIT,
        },
        libc::timespec {
            tv_sec: since.as_secs() as libc::time_t,
            tv_nsec: since.subsec_nanos() as _,
        },
    ];
    // SAFETY: a NUL-terminated path and two timespecs, as utimensat(2) takes.
    let result = unsafe {
        libc::utimensat(
            libc::AT_FDCWD,
            path.as_ptr(),
            times.as_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Split at a short (at most 10-byte) extension a shortened name keeps.
fn split_short_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && name.len() - dot <= 10 => name.split_at(dot),
        _ => (name, ""),
    }
}

/// `{prefix}{stem}{tail}`, with `stem` cut at a char boundary so the whole is
/// at most `limit` bytes. The one shortening rule for every file name tine-store
/// derives from a user's file name.
fn fit_name(prefix: &str, stem: &str, tail: &str, limit: usize) -> String {
    let room = limit.saturating_sub(prefix.len() + tail.len());
    let mut cut = room.min(stem.len());
    while !stem.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{prefix}{}{tail}", &stem[..cut])
}

/// Shared replace-allowed platform rename (rename(2) / MoveFileExW with
/// REPLACE_EXISTING). The caller owns its guard and directory durability.
pub fn rename_replace(src: &Path, dst: &Path) -> io::Result<()> {
    #[cfg(feature = "test-faults")]
    tine_base::cost_counters::file_rename();
    #[cfg(target_os = "windows")]
    {
        // std's own call plus MOVEFILE_WRITE_THROUGH, on the shared native
        // path form. Any failure takes std's rename itself, so its long-path
        // handling and ACCESS_DENIED -> FileRenameInfoEx retry stay Beta's
        // behaviour (REVIEW-2b F10).
        use windows_sys::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };
        let moved = unsafe {
            MoveFileExW(
                native_path(src).as_ptr(),
                native_path(dst).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            ) != 0
        };
        if moved {
            Ok(())
        } else {
            fs::rename(src, dst)
        }
    }
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    ))]
    {
        // GH #811: on Android shared storage a rename over a file leaves the
        // replaced file's mtime on the new one (the kernel flushes the
        // replaced FUSE inode's times by node id, and MediaProvider applies
        // them at the path). Put the source's own mtime back, as rename(2)
        // keeps it, so a sync client's rescan sees a same-size edit.
        #[cfg(target_os = "android")]
        let modified = fs::symlink_metadata(src).and_then(|metadata| metadata.modified());
        fs::rename(src, dst)?;
        #[cfg(target_os = "android")]
        {
            // The rename has landed; failing here would report a published
            // file as unwritten. A failure leaves MediaProvider's mtime and
            // is counted in the storage diagnostics.
            let reset = modified.and_then(|modified| set_modified_at(dst, modified));
            let counter = if reset.is_ok() {
                &ANDROID_MTIME_RESET_SUCCEEDED
            } else {
                &ANDROID_MTIME_RESET_FAILED
            };
            counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        Ok(())
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        target_os = "windows"
    )))]
    {
        let _ = (src, dst);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "replace unavailable on this target",
        ))
    }
}

/// The one Windows path form for Tine's native moves (`rename_replace` and
/// `no_replace::move_windows`; REVIEW-2b-r2 R2), NUL-terminated. A path that is
/// already verbatim, or whose absolute form (`std::path::absolute`, i.e.
/// GetFullPathNameW) is shorter than the 248-unit legacy limit, is passed
/// exactly as spelled, which is what these calls received before. Only a
/// longer one becomes `\\?\` + absolute (`\\.\` → `\\?\`, `\\server` →
/// `\\?\UNC\server`), so the only change is failure → success past MAX_PATH.
/// This is std's `get_long_path` prefix table, not its exact algorithm: std
/// also converts short relative paths and skips GetFullPathNameW for short
/// absolute ones.
#[cfg(windows)]
pub(crate) fn native_path(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    const LEGACY_MAX_PATH: usize = 248;
    let spelled: Vec<u16> = path.as_os_str().encode_wide().collect();
    let absolute: Vec<u16> = match std::path::absolute(path) {
        Ok(absolute)
            if !spelled.starts_with(&[0x5c, 0x5c, 0x3f, 0x5c])
                && !spelled.starts_with(&[0x5c, 0x3f, 0x3f, 0x5c]) =>
        {
            absolute.as_os_str().encode_wide().collect()
        }
        _ => vec![],
    };
    if absolute.len() < LEGACY_MAX_PATH {
        return spelled.into_iter().chain(Some(0)).collect();
    }
    let (prefix, rest): (&str, &[u16]) = match absolute.as_slice() {
        [_, 0x3a, 0x5c, ..] => ("\\\\?\\", &absolute),
        [0x5c, 0x5c, 0x2e, 0x5c, rest @ ..] => ("\\\\?\\", rest),
        [0x5c, 0x5c, rest @ ..] => ("\\\\?\\UNC\\", rest),
        _ => ("", &absolute),
    };
    prefix
        .encode_utf16()
        .chain(rest.iter().copied())
        .chain(Some(0))
        .collect()
}

/// What a prepared temporary holds.
pub enum Source<'a> {
    /// The whole payload.
    Bytes(&'a [u8]),
    /// An open file copied in, refused once it passes the byte cap
    /// (`u64::MAX`: no cap). A capture source is read through its open
    /// handle, never reopened by path. The concrete `&File` (not `dyn Read`)
    /// keeps std's file-to-file copy fast path (`copy_file_range` on Linux):
    /// a few syscalls per copy instead of one read and one write per 8 KiB.
    File(&'a fs::File, u64),
}

/// The temporary's file mode at creation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The platform default (umask, inherited ACL).
    Default,
    /// Owner-only for a file that holds secrets (quick share's account token
    /// and share keys): mode 0600 at creation, not a later chmod, on the
    /// Unix-family targets, kept through fsync and rename; on Windows the
    /// per-user app-data ACL is inherited. An unknown target refuses rather
    /// than write a secret with default permissions.
    Private,
}

/// The one write-temp, fsync, rename recipe (`docs/storage-contract.md`), split at
/// its synced-temp barrier: [`PreparedWrite::prepare`] leaves a written and
/// fsynced same-directory temp, and [`PreparedWrite::publish_if`] makes the
/// caller's base-revision comparison as the last step before the rename. The
/// caller retains its page lock through publication and sync. Cost per write: 1 temp file, 1
/// file fsync, 1 rename, plus 1 directory fsync in
/// [`PreparedWrite::publish_and_sync`] (the page host syncs the directory
/// itself, for its witness). A guarded replace where the exchange is honoured
/// adds at least 1 rename and 1 `symlink_metadata`, then what the displaced
/// entry's kind needs; every prepare adds 1 `fstat` of the temp.
pub struct PreparedWrite {
    seq: u64,
    temporary: PathBuf,
    /// The temp's name from its move before the exchange, which then
    /// holds the file the exchange displaced.
    displaced: PathBuf,
    /// Whether `displaced` and every conflict copy name carry the target's
    /// name whole ([`carries_target`]); if not, no swap.
    swaps: bool,
    target: PathBuf,
    /// The temp file as synced: what [`Self::restore_directory`] tells it by.
    mine: Option<fs::Metadata>,
    /// The temp name no longer holds this write: published, or moved to
    /// `displaced`. `Drop` then removes nothing.
    published: bool,
}

impl PreparedWrite {
    /// Create `temp_path(target, seq, tag)` with `mode`, write `source` into
    /// it and fsync it. On any failure the temp is gone and the target is
    /// untouched.
    pub fn prepare(
        target: &Path,
        source: Source<'_>,
        mode: Mode,
        tag: TempTag,
    ) -> io::Result<Self> {
        Self::prepare_dated(target, source, mode, tag, None)
    }

    /// [`Self::prepare`], the temp dated by `date` before its fsync: given
    /// the modification time the file system gave it, the time it gets
    /// instead, if any. A file system that takes no time keeps its own.
    pub fn prepare_dated(
        target: &Path,
        source: Source<'_>,
        mode: Mode,
        tag: TempTag,
        date: Option<&dyn Fn(SystemTime) -> Option<SystemTime>>,
    ) -> io::Result<Self> {
        let options = temp_options(mode)?;
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let temporary = temp_path(target, seq, tag);
        let mut file = options
            .open(&temporary)
            .map_err(at("create temporary file"))?;
        let displaced = temp_path(target, seq, TempTag::Displaced);
        writing().insert(seq);
        let mut prepared = Self {
            seq,
            temporary,
            swaps: carries_target(&displaced, target),
            displaced,
            target: target.to_path_buf(),
            mine: None,
            published: false,
        };
        let written = match source {
            Source::Bytes(bytes) => {
                file.write_all(bytes).map_err(at("write temporary file"))?;
                bytes.len() as u64
            }
            Source::File(input, max_bytes) => {
                let mut limited = io::Read::take(input, max_bytes.saturating_add(1));
                let copied =
                    io::copy(&mut limited, &mut file).map_err(at("write temporary file"))?;
                if copied > max_bytes {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("capture exceeds {max_bytes} byte limit"),
                    ));
                }
                copied
            }
        };
        count_write(written);
        if let Some(date) = date {
            let own = file.metadata().and_then(|own| own.modified());
            if let Some(date) = own.ok().and_then(date) {
                let _ = file.set_modified(date);
            }
        }
        sync_file_handle(&file).map_err(at("fsync temporary file"))?;
        prepared.mine = file.metadata().ok();
        Ok(prepared)
    }

    /// Rename the temp onto the target: no-replace for a `create`, else
    /// replace. The caller owns the directory sync.
    pub fn publish(mut self, create: bool) -> io::Result<()> {
        self.rename(create)
    }

    /// Publish only while the target still holds `expected` (`None`: absent,
    /// published no-replace, or an absence check then a rename where the file
    /// system refuses the flag). The target is read up
    /// to `expected.len() + 1` bytes and compared; then `last` runs (the
    /// caller's containment check; a no-op for the transaction). A create
    /// renames next. A replace moves the temp with no-replace to its
    /// displaced name and exchanges it with the target, where the filesystem
    /// honours an exchange ([`Self::swap`]); the displaced file is then
    /// compared with `expected` again: equal, it is removed (`Done`);
    /// different, it becomes a conflict copy beside the target (`Kept`); any
    /// other kind as [`Self::keep`] says (a directory is put back).
    /// Where the exchange is refused, the temp is renamed over the target.
    /// On `Changed` the temporary file stays prepared, so the caller may
    /// publish again or drop it. The caller owns the directory sync.
    pub fn publish_if(
        &mut self,
        expected: Option<&[u8]>,
        last: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<Published> {
        let Some(expected) = expected else {
            last()?;
            return match self.rename(true) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    Ok(Published::Changed { absent: false })
                }
                result => result.map(|()| Published::Done),
            };
        };
        match holds(&self.target, expected) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Published::Changed { absent: true })
            }
            Err(error) => return Err(error),
            Ok(false) => return Ok(Published::Changed { absent: false }),
            Ok(true) => {}
        }
        last()?;
        match self.swap()? {
            Swap::Done => self.keep(expected),
            Swap::Absent { page: true } => {
                // The target is gone; the temp goes back to its name.
                self.unmove();
                Ok(Published::Changed { absent: true })
            }
            Swap::Absent { page: false } => Err(io::Error::new(
                io::ErrorKind::NotFound,
                "the displaced name was gone at the exchange",
            )),
            Swap::Refused => {
                let source = match self.published {
                    true => &self.displaced,
                    false => &self.temporary,
                };
                if let Err(error) = rename_replace(source, &self.target) {
                    self.unmove();
                    return Err(at("rename temporary file over target")(error));
                }
                self.published = true;
                let _ = step(&self.target, "inspect");
                Ok(Published::Done)
            }
        }
    }

    /// The temp back from its displaced name to the temp name when no
    /// exchange happened, so `Drop` removes it and launch never finds Tine's
    /// own bytes under a displaced name. A no-op when it never moved.
    fn unmove(&mut self) {
        if self.published
            && super::no_replace::move_file_noreplace(&self.displaced, &self.temporary).is_ok()
        {
            self.published = false;
        }
    }

    /// The exchange of the temp and the target. Where the target
    /// has one, the temp first moves with no-replace to its displaced name
    /// (that move failing: `Refused`, the temp unmoved); then the displaced
    /// name and the target are exchanged atomically. `Refused`: no exchange
    /// on this target (Windows, a displaced name that cannot carry it whole)
    /// or this filesystem refuses one, which
    /// is remembered by device for the process so the next save skips both
    /// steps. `Absent`: ENOENT, `page` when the target is the missing
    /// name. Any other error is returned, the target untouched and the temp
    /// back under its temp name.
    fn swap(&mut self) -> io::Result<Swap> {
        if !self.swaps {
            return Ok(Swap::Refused);
        }
        #[cfg(any(
            target_os = "linux",
            target_os = "android",
            target_os = "macos",
            target_os = "ios"
        ))]
        {
            use std::os::unix::fs::MetadataExt;
            let device = |path: &Path| fs::symlink_metadata(path).map(|m| m.dev());
            let refused = REFUSED_SWAP.lock().unwrap_or_else(|e| e.into_inner());
            if !refused.is_empty() && device(&self.temporary).is_ok_and(|d| refused.contains(&d)) {
                return Ok(Swap::Refused);
            }
            drop(refused);
            if super::no_replace::move_file_noreplace(&self.temporary, &self.displaced).is_err() {
                return Ok(Swap::Refused);
            }
            self.published = true;
            let exchanged = step(&self.target, "exchange")
                .and_then(|()| exchange(&self.displaced, &self.target));
            match exchanged {
                Ok(()) => Ok(Swap::Done),
                Err(error) if super::no_replace::refuses_flag(&error) => {
                    if let Ok(device) = device(&self.displaced) {
                        REFUSED_SWAP
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .push(device);
                    }
                    Ok(Swap::Refused)
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Swap::Absent {
                    page: fs::symlink_metadata(&self.displaced).is_ok(),
                }),
                Err(error) => {
                    self.unmove();
                    Err(at("exchange the displaced name with the target")(error))
                }
            }
        }
        #[cfg(target_os = "windows")]
        {
            Ok(Swap::Refused)
        }
        #[cfg(not(any(
            target_os = "linux",
            target_os = "android",
            target_os = "macos",
            target_os = "ios",
            target_os = "windows"
        )))]
        {
            Ok(Swap::Refused)
        }
    }

    /// After the exchange: the displaced name holds what the target held at
    /// that instant, classified once. A regular file equal to `expected` is
    /// removed (`Done`); a different one is moved to a conflict copy beside
    /// the target (`Kept`), or stays under its name (`Kept { copy: None }`)
    /// when that move or its read fails. A symlink, FIFO, socket or device
    /// node, which the plain rename would have replaced, is unlinked
    /// (`Done`; the unlink failing: `Kept { copy: None }`). A directory is put
    /// back ([`Self::restore_directory`]). A failed inspection or an unknown
    /// kind leaves the name alone: `Kept { copy: None }`. Nothing here
    /// touches the target but a directory's one exchange back.
    fn keep(&self, expected: &[u8]) -> io::Result<Published> {
        let displaced = &self.displaced;
        let kind =
            match step(&self.target, "inspect").and_then(|()| fs::symlink_metadata(displaced)) {
                Ok(metadata) => metadata.file_type(),
                Err(_) => return Ok(Published::Kept { copy: None }),
            };
        let removed = if kind.is_dir() {
            return self.restore_directory();
        } else if kind.is_file() {
            match holds(displaced, expected) {
                Ok(true) => fs::remove_file(displaced),
                Ok(false) => {
                    return Ok(Published::Kept {
                        copy: conflict_copy(displaced, &self.target, now()).ok(),
                    })
                }
                Err(error) => Err(error),
            }
        } else if is_node(kind) {
            fs::remove_file(displaced)
        } else {
            return Ok(Published::Kept { copy: None });
        };
        Ok(match removed {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Published::Kept { copy: None },
            _ => Published::Done,
        })
    }

    /// A directory displaced by the exchange is exchanged back to the target;
    /// what that takes from the target then stands at the displaced name: the
    /// temp as synced is removed, another regular file is moved to a conflict
    /// copy (left where that fails), anything else is left. The answer is
    /// the plain rename's over a directory, an error (the save is not done);
    /// the exchange back failing is its own error.
    fn restore_directory(&self) -> io::Result<Published> {
        exchange(&self.displaced, &self.target)
            .map_err(at("exchange the displaced directory back"))?;
        match fs::symlink_metadata(&self.displaced) {
            Ok(entry)
                if entry.is_file() && self.mine.as_ref().is_some_and(|m| unchanged(m, &entry)) =>
            {
                let _ = fs::remove_file(&self.displaced);
            }
            Ok(entry) if entry.is_file() => {
                let _ = conflict_copy(&self.displaced, &self.target, now());
            }
            _ => {}
        }
        Err(at("rename temporary file over target")(io::Error::from(
            io::ErrorKind::IsADirectory,
        )))
    }

    fn rename(&mut self, create: bool) -> io::Result<()> {
        if create {
            super::no_replace::move_file_noreplace(&self.temporary, &self.target)?;
        } else {
            rename_replace(&self.temporary, &self.target)
                .map_err(at("rename temporary file over target"))?;
        }
        self.published = true;
        Ok(())
    }

    /// [`Self::publish`], then fsync the target's directory.
    pub fn publish_and_sync(self, create: bool) -> io::Result<()> {
        let dir = self
            .target
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        self.publish(create)?;
        sync_target_directory(&dir)
    }

    /// [`Self::publish_if`], then fsync the target's directory when publication landed.
    pub fn publish_if_and_sync(
        &mut self,
        expected: Option<&[u8]>,
        last: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<Published> {
        let published = self.publish_if(expected, last)?;
        if matches!(published, Published::Done | Published::Kept { .. }) {
            sync_target_directory(self.target.parent().unwrap_or_else(|| Path::new(".")))?;
        }
        Ok(published)
    }
}

/// The outcome of a guarded publication ([`PreparedWrite::publish_if`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Published {
    Done,
    /// The target no longer holds the expected bytes (`absent`: it is gone);
    /// nothing was renamed.
    Changed {
        absent: bool,
    },
    /// The target holds the new bytes and the exchange displaced something
    /// that is not removed: a regular file that differed from the expected
    /// bytes, at `copy` (a conflict copy beside the target); or (`None`) a
    /// step after the exchange failed, and whatever the displaced name still
    /// holds is left for launch's rule ([`keep_displaced`]).
    Kept {
        copy: Option<PathBuf>,
    },
}

/// Exchange the entries at `from` and `to` atomically, or fail with both
/// untouched; unsupported where no exchange exists.
fn exchange(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(feature = "test-faults")]
    tine_base::cost_counters::file_rename();
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    ))]
    {
        use std::os::unix::ffi::OsStrExt;
        let from = std::ffi::CString::new(from.as_os_str().as_bytes())?;
        let to = std::ffi::CString::new(to.as_os_str().as_bytes())?;
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let call = unsafe {
            // Android's renameat2 wrapper is unavailable on older API levels.
            libc::syscall(
                libc::SYS_renameat2,
                libc::AT_FDCWD,
                from.as_ptr(),
                libc::AT_FDCWD,
                to.as_ptr(),
                libc::RENAME_EXCHANGE as libc::c_uint,
            )
        };
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let call = unsafe {
            libc::renameatx_np(
                libc::AT_FDCWD,
                from.as_ptr(),
                libc::AT_FDCWD,
                to.as_ptr(),
                libc::RENAME_SWAP as libc::c_uint,
            ) as libc::c_long
        };
        match call {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }
    #[cfg(target_os = "windows")]
    {
        let _ = (from, to);
        Err(io::ErrorKind::Unsupported.into())
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        target_os = "windows"
    )))]
    {
        let _ = (from, to);
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// What [`PreparedWrite::swap`] did.
enum Swap {
    Done,
    Refused,
    Absent { page: bool },
}

/// The devices whose filesystem refused the exchange in this process.
#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
))]
static REFUSED_SWAP: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());

impl Drop for PreparedWrite {
    fn drop(&mut self) {
        writing().remove(&self.seq);
        // Only this protocol's unpublished scratch file, while it holds the
        // temp name; never the target or the displaced name.
        if !self.published {
            let _ = fs::remove_file(&self.temporary);
        }
    }
}

/// Whether `path` holds exactly `expected`, reading at most
/// `expected.len() + 1` bytes: the comparison before a replace and the one of
/// the file it displaced.
fn holds(path: &Path, expected: &[u8]) -> io::Result<bool> {
    let file = fs::File::open(path).map_err(at("open target before rename"))?;
    let mut current = Vec::with_capacity(expected.len() + 1);
    io::Read::read_to_end(
        &mut io::Read::take(file, expected.len() as u64 + 1),
        &mut current,
    )
    .map_err(at("read target before rename"))?;
    Ok(current == expected)
}

/// Whether `kind` is a symlink, FIFO, socket or device node: an entry the
/// plain rename replaces without touching what it names or holds.
fn is_node(kind: fs::FileType) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        kind.is_symlink()
            || kind.is_fifo()
            || kind.is_socket()
            || kind.is_block_device()
            || kind.is_char_device()
    }
    #[cfg(not(unix))]
    {
        kind.is_symlink()
    }
}

/// Whether `entry` is still the file `mine` describes, unwritten since: the
/// same device and inode, length and modification time.
fn unchanged(mine: &fs::Metadata, entry: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let id = |m: &fs::Metadata| (m.dev(), m.ino(), m.len(), m.mtime(), m.mtime_nsec());
        id(mine) == id(entry)
    }
    #[cfg(not(unix))]
    {
        let _ = (mine, entry);
        false
    }
}

/// Move `displaced` with no-replace to a visible conflict copy beside `page`:
/// `{stem} (Tine conflicted copy YYYY-MM-DD HH-MM-SS){ext}` of `made` in UTC, then the
/// same with ` 2` to ` 9` inside the parentheses. The sync-copy
/// listing pairs it with `page` by that name, so a name that would cut
/// `page`'s stem is never made: `InvalidFilename`, the file stays. Every
/// name taken: the last `AlreadyExists`.
fn conflict_copy(displaced: &Path, page: &Path, made: SystemTime) -> io::Result<PathBuf> {
    let dir = page.parent().unwrap_or_else(|| Path::new("."));
    let name = page.file_name().and_then(|s| s.to_str());
    let stamp = utc_stamp(made);
    let mut taken = io::Error::from(io::ErrorKind::AlreadyExists);
    for n in COPIES {
        let copy = name.and_then(|name| copy_name(name, &stamp, n));
        let copy = dir.join(copy.ok_or(io::ErrorKind::InvalidFilename)?);
        match super::no_replace::move_file_noreplace(displaced, &copy) {
            Ok(()) => return Ok(copy),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => taken = error,
            Err(error) => return Err(error),
        }
    }
    Err(taken)
}

fn now() -> SystemTime {
    tine_base::clock::system_now()
}

/// The conflict copies one second can name for one file.
const COPIES: std::ops::RangeInclusive<u32> = 1..=9;

/// The `n`th conflict copy name of the file name `name`; `None` where
/// NAME_MAX would cut it.
fn copy_name(name: &str, stamp: &str, n: u32) -> Option<String> {
    whole_copy_name(name, &copy_mark(stamp, n))
}

/// A name for a conflict copy of the file name `name` made now, the first
/// that `free` accepts, for a writer that creates the copy itself. `None`:
/// every name is taken, or `name` is too long to carry the mark and may not
/// be `cut` for it (a cut name pairs with a different page).
pub fn free_copy_name(name: &str, cut: bool, mut free: impl FnMut(&str) -> bool) -> Option<String> {
    let stamp = utc_stamp(now());
    let (stem, ext) = split_short_ext(name);
    COPIES
        .filter_map(|n| match cut {
            true => Some(marked_name(stem, &copy_mark(&stamp, n), ext)),
            false => copy_name(name, &stamp, n),
        })
        .find(|copy| free(copy))
}

/// The `n`th (1 to 9) conflict copy mark of `stamp`.
fn copy_mark(stamp: &str, n: u32) -> String {
    match n {
        1 => format!(" (Tine conflicted copy {stamp})"),
        n => format!(" (Tine conflicted copy {stamp} {n})"),
    }
}

/// `{stem}{mark}{ext}` of the page name `name`, or `None` where NAME_MAX
/// would cut its stem: a cut name pairs with a different page.
fn whole_copy_name(name: &str, mark: &str) -> Option<String> {
    let (stem, ext) = split_short_ext(name);
    let copy = marked_name(stem, mark, ext);
    (copy.len() == name.len() + mark.len()).then_some(copy)
}

/// `YYYY-MM-DD HH-MM-SS` of `time` in UTC.
fn utc_stamp(time: SystemTime) -> String {
    let secs = time
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (year, month, day) = tine_base::civil::civil_from_days((secs / 86_400) as i64);
    let time = secs % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02} {:02}-{:02}-{:02}",
        time / 3600,
        time / 60 % 60,
        time % 60
    )
}

/// What a directory listing says an entry is, without following a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    Other,
}

impl From<fs::FileType> for EntryKind {
    fn from(kind: fs::FileType) -> Self {
        if kind.is_file() {
            EntryKind::File
        } else if kind.is_dir() {
            EntryKind::Dir
        } else {
            EntryKind::Other
        }
    }
}

#[cfg(any(test, feature = "test-faults"))]
type StepHook = Box<dyn FnOnce() -> io::Result<()> + Send>;
#[cfg(any(test, feature = "test-faults"))]
static STEP_HOOKS: std::sync::Mutex<Vec<(PathBuf, &str, StepHook)>> =
    std::sync::Mutex::new(Vec::new());

/// Run `hook` once, on the publishing thread, at `step` of the next guarded
/// replace of `target`, any thread's: `"exchange"` between the move to the
/// displaced name and the exchange (an error is the exchange's own; never
/// reached where there is no exchange), or `"inspect"` right after the
/// replace: before the displaced file's inspection (an error is the
/// inspection's), or after the rename where there is no exchange (nothing is
/// inspected, so an error does nothing).
#[cfg(any(test, feature = "test-faults"))]
pub fn on_step(
    target: &Path,
    step: &'static str,
    hook: impl FnOnce() -> io::Result<()> + Send + 'static,
) {
    let mut hooks = STEP_HOOKS.lock().unwrap_or_else(|e| e.into_inner());
    hooks.push((target.to_path_buf(), step, Box::new(hook)));
}

/// A test's [`on_step`] hook for `target` at `name`; `Ok` without one.
fn step(target: &Path, name: &str) -> io::Result<()> {
    #[cfg(any(test, feature = "test-faults"))]
    {
        let mut hooks = STEP_HOOKS.lock().unwrap_or_else(|e| e.into_inner());
        let found = hooks
            .iter()
            .position(|(path, at, _)| path == target && *at == name);
        if let Some(hook) = found.map(|i| hooks.remove(i).2) {
            drop(hooks);
            return hook();
        }
    }
    let _ = (target, name);
    Ok(())
}

/// The temp's open options: always a new file, owner-only for [`Mode::Private`].
fn temp_options(mode: Mode) -> io::Result<fs::OpenOptions> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    if mode == Mode::Private {
        #[cfg(any(
            target_os = "linux",
            target_os = "android",
            target_os = "macos",
            target_os = "ios"
        ))]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        #[cfg(not(any(
            target_os = "linux",
            target_os = "android",
            target_os = "macos",
            target_os = "ios",
            target_os = "windows"
        )))]
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "private files are unavailable on this target",
        ));
    }
    Ok(options)
}

#[cfg(any(test, feature = "test-faults"))]
thread_local! {
    pub static FAIL_FILE_SYNC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    pub static FILE_SYNCS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    pub static TEMP_WRITES: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };
}

/// The process-wide `test-faults` cost counters (without the feature,
/// [`counting`] is a no-op).
#[cfg(feature = "test-faults")]
mod counting {
    use std::cell::Cell;

    thread_local! {
        static UNCOUNTED: Cell<bool> = const { Cell::new(false) };
    }

    pub(super) fn uncounted<R>(write: impl FnOnce() -> R) -> R {
        struct Reset(bool);
        impl Drop for Reset {
            fn drop(&mut self) {
                UNCOUNTED.with(|uncounted| uncounted.set(self.0));
            }
        }
        let _reset = Reset(UNCOUNTED.with(|uncounted| uncounted.replace(true)));
        write()
    }

    pub(super) fn fsync() {
        if !UNCOUNTED.with(Cell::get) {
            tine_base::cost_counters::fsync();
        }
    }

    pub(super) fn wrote(bytes: u64) {
        if !UNCOUNTED.with(Cell::get) {
            tine_base::cost_counters::wrote(bytes as usize);
        }
    }
}

#[cfg(not(feature = "test-faults"))]
mod counting {
    pub(super) fn uncounted<R>(write: impl FnOnce() -> R) -> R {
        write()
    }
    pub(super) fn fsync() {}
    pub(super) fn wrote(_: u64) {}
}

/// Run `write` off the process-wide `cost_counters`: for app-data writes
/// that are no part of a measured graph operation and may run on their own
/// thread during one (the launch checkpoint), which would race every
/// measured window. The thread-local unit-test counters still see them.
pub fn uncounted<R>(write: impl FnOnce() -> R) -> R {
    counting::uncounted(write)
}

/// Count one fsync (file or directory) for the cost tests.
fn count_fsync() {
    counting::fsync();
}

/// Count one temp payload of `bytes` for the cost tests.
fn count_write(bytes: u64) {
    #[cfg(any(test, feature = "test-faults"))]
    TEMP_WRITES.with(|count| {
        let (files, written) = count.get();
        count.set((files + 1, written + bytes));
    });
    counting::wrote(bytes);
}

/// Fsync `dir`'s entries ([`super::directory_durability::sync_directory_entry`]),
/// counted like a file fsync.
fn sync_target_directory(dir: &Path) -> io::Result<()> {
    count_fsync();
    super::directory_durability::sync_directory_entry(dir)
}

/// Create-new publication of `bytes` at `path` (temp tag `.new`): fails with
/// `AlreadyExists` if a file appeared there after the caller's check.
pub fn atomic_write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    PreparedWrite::prepare(path, Source::Bytes(bytes), Mode::Default, TempTag::New)?
        .publish_and_sync(true)
}

/// [`atomic_write`], owner-only ([`Mode::Private`]; temp tag `.private`).
pub fn atomic_write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    PreparedWrite::prepare(path, Source::Bytes(bytes), Mode::Private, TempTag::Private)?
        .publish_and_sync(false)
}

/// Make the bytes already at `path` durable: fsync the file, then its
/// directory entry. A save whose bytes equal the disk reports success without
/// a rename, and success retires the editor's crash copy, so those bytes must
/// be as durable as a rename would have made them. Scenario: another program
/// (Syncthing) writes the user's unsaved text without fsync, Tine's save finds
/// equal bytes, and a power cut then reverts the file (storage.qnt mutant MQ).
/// Windows needs a writable handle for FlushFileBuffers.
pub fn sync_existing(path: &Path) -> io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    sync_file_bytes(path)?;
    sync_target_directory(dir)
}

/// File part of the existing durability recipe.
fn sync_file_bytes(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    let file = fs::OpenOptions::new().write(true).open(path);
    #[cfg(not(windows))]
    let file = fs::File::open(path);
    file.and_then(|file| sync_file_handle(&file))
        .map_err(at("fsync unchanged file"))
}

/// The one file fsync: every count of it (`FILE_SYNCS` for unit tests, the
/// `test-faults` cost counters) and its injected failure live here.
pub fn sync_file_handle(file: &fs::File) -> io::Result<()> {
    #[cfg(any(test, feature = "test-faults"))]
    FILE_SYNCS.with(|count| count.set(count.get() + 1));
    count_fsync();
    #[cfg(any(test, feature = "test-faults"))]
    if FAIL_FILE_SYNC.with(|fail| fail.replace(false)) {
        return Err(io::Error::other("injected file sync failure"));
    }
    file.sync_all()
}

/// Edit a small app file under its writer lock. Only a missing file starts
/// as an empty object. Other read errors and edit errors abort publication.
/// The edit may run up to four times if another writer changes the baseline
/// or creates a missing file before the no-replace rename.
pub fn atomic_update(
    path: &Path,
    lock: &std::sync::Mutex<()>,
    edit: impl Fn(&str) -> io::Result<String>,
) -> io::Result<()> {
    atomic_update_with_hooks(path, lock, edit, |_| {}, |_| {})
}

fn atomic_update_with_hooks(
    path: &Path,
    lock: &std::sync::Mutex<()>,
    edit: impl Fn(&str) -> io::Result<String>,
    before_recheck: impl Fn(usize),
    before_publish: impl Fn(usize),
) -> io::Result<()> {
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for attempt in 0..4 {
        let baseline = match read_app_text(path) {
            Ok(s) => Some(s),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let next = edit(baseline.as_deref().unwrap_or("{}\n"))?;
        // The supplied file lock serializes Tine writers; external editors and
        // sync services do not take it. Re-read immediately before publish and retry the key-local edit on
        // their new bytes instead of overwriting an external update with our stale
        // full-file copy.
        before_recheck(attempt);
        let current = match read_app_text(path) {
            Ok(s) => Some(s),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        if current != baseline {
            continue;
        }
        before_publish(attempt);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let published = if baseline.is_none() {
            atomic_write_new(path, next.as_bytes())
        } else {
            atomic_write(path, next.as_bytes())
        };
        match published {
            Ok(()) => return Ok(()),
            Err(error) if baseline.is_none() && error.kind() == io::ErrorKind::AlreadyExists => {
                continue;
            }
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::WouldBlock,
        "config changed repeatedly during update",
    ))
}

/// An unguarded replacing write of `bytes`: for files no
/// other program writes (app data) and test fixtures. A caller with a base
/// guards it with [`PreparedWrite::publish_if`].
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    PreparedWrite::prepare(path, Source::Bytes(bytes), Mode::Default, TempTag::Replace)?
        .publish_and_sync(false)
}

/// User file names shaped like Tine's temps that no Tine version writes (an
/// unknown or empty tag, an unknown, empty or malformed fixed kind, a glued
/// sequence, a number no writer formats: a leading zero, a sign, a value past
/// the writer's type): every caller of [`is_temp_name`] must leave them to the
/// user. The acceptance names of the reviews of 6fb074e9f (B) and 5582895519
/// (B2) lead. The table the watchers' and Git's tests share.
#[cfg(any(test, feature = "test-faults"))]
pub const TEMP_LOOK_ALIKES: &[&str] = &[
    ".report.2026.11.backup.tmp",
    // Targets no writer takes from a file (review of a7de52a73, B1).
    "...1.2.new.tmp",
    "....1.2.new.tmp",
    "....1.2.import.tmp",
    ".tine-report.tmp",
    ".report.2026.11..tmp",
    ".tine-.tmp",
    ".report.01.2.new.tmp",
    ".report.4294967296.2.private.tmp",
    ".report.1.18446744073709551616.restore.tmp",
    ".tine-restore-01-2.tmp",
    ".tine-tx-1-18446744073709551616.tmp",
    // A stamp past `Duration::MAX.as_millis()` (model check of c897398d8).
    ".tine-tx-18446744073709551616000-1.tmp",
    ".tine-tx-340282366920938463463374607431768211455-1.tmp",
    ".a.md.1.2new.tmp",
    ".a.md.1.2.new.new.tmp",
    ".a.md.1.02.tmp",
    ".a.md.+1.2.tmp",
    ".a.md.1.2.import.new.tmp",
    ".tine-tx-.tmp",
    ".tine-tx-1.tmp",
    ".tine-tx-1-x.tmp",
    ".tine-tx-01-2.tmp",
    ".tine-restore-4294967296-1.tmp",
    ".tine-publish-1-2.tmp",
];

/// Every temp name Tine writes or a shipped version wrote beside `target` (a
/// file name): one per [`TempTag`] from the writers' own name maker, one per
/// [`LEGACY_TEMP_TAGS`] entry spelled as its release wrote it, one per
/// [`FixedTempKind`] and a tagged temp of each, and the writers' largest
/// numbers. The table the watchers' and Git's tests share.
#[cfg(any(test, feature = "test-faults"))]
pub fn tine_temp_names(target: &str) -> Vec<String> {
    let name = |path: PathBuf| path.file_name().unwrap().to_str().unwrap().to_owned();
    let dir = Path::new("/g");
    let mut names: Vec<String> = TempTag::ALL
        .into_iter()
        .map(|tag| name(temp_path(&dir.join(target), 7, tag)))
        .collect();
    names.extend(
        LEGACY_TEMP_TAGS
            .iter()
            .map(|tag| format!(".{target}.123.7{tag}.tmp")),
    );
    names.push(format!(".{target}.4294967295.18446744073709551615.tmp"));
    names.push(format!(".{target}.0.0.new.tmp"));
    for (kind, unique) in [
        (FixedTempKind::Tx, "1759000000000-1"),
        (
            FixedTempKind::Tx,
            "18446744073709551615999-18446744073709551615",
        ),
        (FixedTempKind::Restore, "4294967295-18446744073709551615"),
    ] {
        let fixed = fixed_temp_name(kind, unique);
        names.push(name(temp_path(&dir.join(&fixed), 7, TempTag::Capture)));
        names.push(fixed);
    }
    names
}

#[cfg(test)]
#[path = "atomic_file_swap_tests.rs"]
mod swap_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// REVIEW-2b F10, hosted Windows only: a path past MAX_PATH takes the
    /// write-through call on std's verbatim form and replaces the target.
    #[cfg(windows)]
    #[test]
    fn windows_replace_handles_long_paths() {
        let root = tempfile::tempdir().unwrap();
        let mut dir = root.path().to_path_buf();
        while dir.as_os_str().len() < 300 {
            dir.push("a-directory-name-that-makes-the-path-long");
        }
        std::fs::create_dir_all(&dir).unwrap();
        let (src, dst) = (dir.join("src.md"), dir.join("dst.md"));
        std::fs::write(&src, b"new").unwrap();
        std::fs::write(&dst, b"old").unwrap();
        super::rename_replace(&src, &dst).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"new");
        assert!(!src.exists());
    }

    /// REVIEW-2b F10, hosted Windows only: a read-only destination gets
    /// exactly std's outcome (its ACCESS_DENIED -> FileRenameInfoEx retry).
    #[cfg(windows)]
    #[test]
    fn windows_replace_matches_std_on_a_read_only_destination() {
        let mut outcomes = vec![];
        for ours in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let (src, dst) = (root.path().join("src.md"), root.path().join("dst.md"));
            std::fs::write(&src, b"new").unwrap();
            std::fs::write(&dst, b"old").unwrap();
            let mut permissions = std::fs::metadata(&dst).unwrap().permissions();
            permissions.set_readonly(true);
            std::fs::set_permissions(&dst, permissions).unwrap();
            let result = if ours {
                super::rename_replace(&src, &dst)
            } else {
                std::fs::rename(&src, &dst)
            };
            outcomes.push((result.is_ok(), std::fs::read(&dst).unwrap(), src.exists()));
        }
        assert_eq!(outcomes[0], outcomes[1]);
    }

    /// REVIEW-2b-r2 R2, hosted Windows only: the shared form keeps every
    /// spelling under the legacy limit exactly and extends only long ones.
    #[cfg(windows)]
    #[test]
    fn windows_native_path_keeps_short_spellings_and_extends_long_ones() {
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        for short in [
            r"C:\g\pages\a.md",
            r"pages\a.md",
            r"\\server\share\a.md",
            r"\\?\C:\g\a.md",
        ] {
            assert_eq!(native_path(Path::new(short)), wide(short), "{short}");
        }
        let long = format!(r"C:\{}\a.md", "d".repeat(300));
        assert_eq!(native_path(Path::new(&long)), wide(&format!(r"\\?\{long}")));
        let unc = format!(r"\\server\share\{}\a.md", "d".repeat(300));
        assert_eq!(
            native_path(Path::new(&unc)),
            wide(&format!(r"\\?\UNC\{}", &unc[2..]))
        );
    }

    /// REVIEW-2b-r2 R2, hosted Windows only: no-replace and replace moves on
    /// short absolute, short relative, long (>300) and, where the admin
    /// share is reachable, UNC paths.
    #[cfg(windows)]
    #[test]
    fn windows_moves_short_relative_long_and_unc_paths() {
        fn both(dir: &Path) {
            let (src, dst) = (dir.join("src.md"), dir.join("dst.md"));
            fs::write(&src, b"one").unwrap();
            super::super::no_replace::move_file_noreplace(&src, &dst).unwrap();
            fs::write(&src, b"two").unwrap();
            let refused = super::super::no_replace::move_file_noreplace(&src, &dst).unwrap_err();
            assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists, "{dir:?}");
            rename_replace(&src, &dst).unwrap();
            assert_eq!(fs::read(&dst).unwrap(), b"two", "{dir:?}");
            assert!(!src.exists());
            fs::remove_file(&dst).unwrap();
        }
        let root = tempfile::tempdir().unwrap();
        both(root.path());
        let here = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        both(Path::new(here.path().file_name().unwrap()));
        let mut long = root.path().to_path_buf();
        while long.as_os_str().len() < 300 {
            long.push("a-directory-name-that-makes-the-path-long");
        }
        fs::create_dir_all(&long).unwrap();
        both(&long);
        let absolute = root.path().to_string_lossy().into_owned();
        if let [drive, b':', ..] = absolute.as_bytes() {
            let unc = format!(r"\\localhost\{}$\{}", *drive as char, &absolute[3..]);
            if Path::new(&unc).is_dir() {
                both(Path::new(&unc));
            } else {
                eprintln!("UNC admin share unavailable: {unc}");
            }
        }
    }

    #[test]
    fn temp_name_never_outgrows_a_long_target_and_keeps_the_page_extension() {
        for title in ["a".repeat(250), "漢".repeat(84), "漢".repeat(40)] {
            let target = Path::new("/g/pages").join(format!("{title}.md"));
            let name_len = target.file_name().unwrap().len();
            for tag in [TempTag::Replace, TempTag::New] {
                let tmp = temp_path(&target, u64::MAX, tag);
                let tmp_name = tmp.file_name().unwrap().to_str().unwrap();
                assert!(
                    tmp_name.len() <= name_len.max(TEMP_NAME_FLOOR),
                    "{tmp_name}"
                );
                assert!(tmp_name.starts_with('.') && tmp_name.ends_with(".tmp"));
                assert!(tmp_name.contains(".md."), "{tmp_name}");
                assert_eq!(tmp.parent(), target.parent());
            }
        }
        let short = temp_path(Path::new("/g/pages/A.md"), 7, TempTag::Capture);
        assert_eq!(
            short.file_name().unwrap().to_str().unwrap(),
            format!(".A.md.{}.7.capture.tmp", std::process::id())
        );
        let short = temp_path(Path::new("/g/pages/A.md"), 7, TempTag::Replace);
        assert_eq!(
            short.file_name().unwrap().to_str().unwrap(),
            format!(".A.md.{}.7.tmp", std::process::id())
        );
    }

    /// A quick-share secret is owner-only from creation: the temp is created
    /// 0600 even under umask 0, and no chmod follows (the mode is set only in
    /// `temp_options`, and nothing in this file calls `set_permissions`).
    #[cfg(unix)]
    #[test]
    fn a_private_write_is_created_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("secret.json");
        let options = temp_options(Mode::Private).unwrap();
        let old = unsafe { libc::umask(0) };
        let probe = options.open(root.path().join("probe"));
        let result = atomic_write_private(&path, b"{}");
        unsafe { libc::umask(old) };
        probe.unwrap();
        result.unwrap();
        for file in [root.path().join("probe"), path] {
            assert_eq!(
                fs::metadata(&file).unwrap().permissions().mode() & 0o777,
                0o600,
                "{file:?}"
            );
        }
        let source = include_str!("atomic_file.rs");
        let code = &source[..source.find("#[cfg(test)]\nmod tests").unwrap()];
        assert!(!code.contains("set_permissions"));
        assert_eq!(code.matches(".mode(0o600)").count(), 1);
    }

    /// Also a shortened name and one an earlier process made.
    #[test]
    fn a_temp_is_told_by_its_target_and_tag() {
        let long = format!("{}.md", "漢".repeat(84));
        for name in ["A.md", long.as_str()] {
            let target = Path::new("/g/pages").join(name);
            let temp = temp_path(&target, 7, TempTag::New);
            let temp = temp.file_name().unwrap().to_str().unwrap();
            let pid = std::process::id().to_string();
            let earlier = temp.replace(&pid, &"9".repeat(pid.len()));
            for temp in [temp, earlier.as_str()] {
                let is = |path: &Path, tag: TempTag| tag.is_temp_of(OsStr::new(temp), path);
                assert!(is(&target, TempTag::New), "{temp}");
                assert!(!is(&target, TempTag::Replace), "{temp}");
                assert!(!is(Path::new("/g/pages/B.md"), TempTag::New), "{temp}");
            }
        }
        assert!(TempTag::New.is_temp(".A.md.7.1.new.tmp"));
        assert!(!TempTag::New.is_temp(".A.md.7.1.private.tmp"));
        assert!(!TempTag::New.is_temp("A.md"));
        let theirs = OsStr::new(".A.md.new.tmp");
        assert!(!TempTag::New.is_temp_of(theirs, Path::new("A.md")));
    }

    /// Every tag in use and a long, shortened name: `parse_temp_name` gives
    /// the tag back exactly, and the target name the temp carries: the full
    /// name when it fits, else the cut stem with the extension kept.
    #[test]
    fn parse_temp_name_reads_back_every_temp_path() {
        let long = format!("{}.md", "漢".repeat(84));
        for name in ["A.md", "assets/x.png", "config.edn", long.as_str()] {
            let target = Path::new("/g/pages").join(name);
            let fname = target.file_name().unwrap().to_str().unwrap();
            for tag in TempTag::ALL {
                for seq in [0, 7, u64::MAX] {
                    let temp = temp_path(&target, seq, tag);
                    let temp = temp.file_name().unwrap().to_str().unwrap();
                    let (carried, parsed_tag) = parse_temp_name(temp).expect(temp);
                    assert_eq!(parsed_tag, tag.suffix(), "{temp}");
                    if name != long {
                        assert_eq!(carried, fname, "{temp}");
                    } else {
                        let (stem, ext) = split_short_ext(fname);
                        let (cut, carried_ext) = split_short_ext(carried);
                        assert_eq!(carried_ext, ext, "{temp}");
                        assert!(stem.starts_with(cut) && !cut.is_empty(), "{temp}");
                    }
                }
            }
        }
        let tx = fixed_temp_name(FixedTempKind::Tx, "1759000000000-1");
        assert_eq!(tx, ".tine-tx-1759000000000-1.tmp");
        assert!(is_fixed_temp_name(&tx));
        let stage = temp_path(&Path::new("/g/pages").join(&tx), 3, TempTag::Capture);
        let (carried, tag) = parse_temp_name(stage.file_name().unwrap().to_str().unwrap()).unwrap();
        assert_eq!((carried, tag), (tx.as_str(), TempTag::Capture.suffix()));
        for foreign in [
            "A.md",
            ".A.md.tmp",
            ".A.md.12.tmp",
            ".A.md.x.7.tmp",
            ".A.md.1.x.tmp",
            "A.md.1.2.tmp",
            ".1.2.tmp",
            ".A.md.1.2.new.part",
        ] {
            assert_eq!(parse_temp_name(foreign), None, "{foreign}");
            assert!(!is_temp_name(foreign), "{foreign}");
        }
    }

    /// Numbers exactly as `{}` formats the writers' integer types.
    #[test]
    fn writer_number_is_exactly_the_writers_format() {
        for (part, max, expected) in [
            ("0", PID_MAX, true),
            ("7", PID_MAX, true),
            ("4294967295", PID_MAX, true),
            ("4294967296", PID_MAX, false),
            ("18446744073709551615", SEQ_MAX, true),
            ("18446744073709551616", SEQ_MAX, false),
            ("18446744073709551616", MILLIS_MAX, true),
            ("18446744073709551615999", MILLIS_MAX, true),
            ("18446744073709551616000", MILLIS_MAX, false),
            ("340282366920938463463374607431768211455", MILLIS_MAX, false),
            ("340282366920938463463374607431768211456", MILLIS_MAX, false),
            ("", SEQ_MAX, false),
            ("00", SEQ_MAX, false),
            ("01", SEQ_MAX, false),
            ("+1", SEQ_MAX, false),
            ("-1", SEQ_MAX, false),
            ("1 ", SEQ_MAX, false),
            ("١", SEQ_MAX, false),
        ] {
            assert_eq!(writer_number(part, max), expected, "{part:?}");
        }
    }

    /// `is_temp_name` says yes to every name Tine's temp makers produce (every
    /// tag, a shortened name, the fixed form, a temp of a fixed temp) and no
    /// to user names that only look alike.
    #[test]
    fn is_temp_name_covers_every_temp_maker() {
        let long = format!("{}.md", "漢".repeat(84));
        for name in ["A.md", "x.png", "config.edn", long.as_str()] {
            for tag in TempTag::ALL {
                let temp = temp_path(&Path::new("/g/pages").join(name), 9, tag);
                let temp = temp.file_name().unwrap().to_str().unwrap();
                assert!(is_temp_name(temp), "{temp}");
            }
        }
        assert!(is_temp_name(&fixed_temp_name(
            FixedTempKind::Tx,
            "1759000000000-1"
        )));
        // A millisecond stamp is a `u128`: past `u64` is still one, up to
        // `Duration::MAX.as_millis()`, the most a writer can format.
        assert!(is_temp_name(".tine-tx-18446744073709551616-0.tmp"));
        assert!(is_temp_name(".tine-tx-18446744073709551615999-0.tmp"));
        assert!(!is_temp_name(".tine-tx-18446744073709551616000-0.tmp"));
        assert!(!is_temp_name(
            ".tine-tx-340282366920938463463374607431768211455-1.tmp"
        ));
        let tx = fixed_temp_name(FixedTempKind::Restore, "12-3");
        assert!(is_temp_name(&tx));
        let stage = temp_path(&Path::new("/g").join(&tx), 1, TempTag::New);
        assert!(is_temp_name(stage.file_name().unwrap().to_str().unwrap()));
        for foreign in [
            "notes.tmp",
            ".hidden.tmp",
            "a.x.y.tmp",
            ".tine-trash",
            ".config.edn.9.10new.tmp",
        ] {
            assert!(!is_temp_name(foreign), "{foreign}");
        }
        // Look-alikes of the narrowed grammar (review of 6fb074e9f): an unknown
        // tag, an empty tag, an unknown or empty fixed kind, a glued sequence;
        // and numbers no writer formats (review of 5582895519, B2).
        for foreign in TEMP_LOOK_ALIKES {
            assert!(!is_temp_name(foreign), "{foreign}");
        }
        // The shapes shipped releases left (review of 5582895519, B1), and the
        // shared table of every current and shipped one.
        for shipped in [
            ".scan.pdf.123.7.import.tmp",
            ".config.edn.123.7.stage.tmp",
            ".config.edn.123.7.publish.tmp",
            ".Page.md.123.7.projection.tmp",
        ] {
            assert!(is_temp_name(shipped), "{shipped}");
        }
        for name in ["A.md", "x.png", ".tine-tx-1-2.tmp"] {
            for temp in tine_temp_names(name) {
                assert!(is_temp_name(&temp), "{temp}");
            }
        }
    }

    #[test]
    fn trash_and_collision_names_fit_and_keep_their_stamp_and_extension() {
        for name in [
            format!("{}.png", "c".repeat(251)),
            format!("{}.md", "漢".repeat(84)),
        ] {
            let trash = prefixed_name("1759000000000-12__tx-old__", &name);
            assert!(trash.len() <= NAME_MAX_BYTES, "{trash}");
            assert!(trash.starts_with("1759000000000-12__tx-old__"));
            assert_eq!(Path::new(&trash).extension(), Path::new(&name).extension());
            let (stem, ext) = split_short_ext(&name);
            let marked = marked_name(stem, "_12", ext);
            assert!(marked.len() <= NAME_MAX_BYTES && marked.ends_with(&format!("_12{ext}")));
        }
        assert_eq!(prefixed_name("s__", "A.md"), "s__A.md");
        assert_eq!(marked_name("A", "_1", ".pdf"), "A_1.pdf");
    }

    /// The guarded publication compares the whole target (a longer file with
    /// the expected prefix differs), keeps the temp on `Changed` so it can
    /// publish again, refuses an occupant for a create, and runs `last` after
    /// the comparison: a write landing there is kept as a conflict copy
    /// where the exchange is honoured, and overwritten on Windows.
    #[test]
    fn publish_if_compares_then_runs_last_then_renames() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("a.md");
        let prepare = || {
            PreparedWrite::prepare(
                &target,
                Source::Bytes(b"mine"),
                Mode::Default,
                TempTag::Replace,
            )
            .unwrap()
        };
        fs::write(&target, b"base plus").unwrap();
        let mut prepared = prepare();
        let unrun = || -> io::Result<()> { panic!("`last` runs only after an equal comparison") };
        assert_eq!(
            prepared.publish_if(Some(b"base"), unrun).unwrap(),
            Published::Changed { absent: false }
        );
        assert_eq!(fs::read(&target).unwrap(), b"base plus");
        assert!(prepared.temporary.exists(), "the temp stays prepared");
        let refused = prepared.publish_if(Some(b"base plus"), || Err(io::Error::other("moved")));
        assert!(refused.is_err());
        assert_eq!(fs::read(&target).unwrap(), b"base plus");
        let late = || fs::write(&target, b"another program");
        let published = prepared.publish_if(Some(b"base plus"), late).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"mine");
        drop(prepared);
        if cfg!(windows) {
            assert_eq!(published, Published::Done);
        } else {
            let Published::Kept { copy: Some(copy) } = published else {
                panic!("{published:?}")
            };
            assert_eq!(fs::read(&copy).unwrap(), b"another program");
            fs::remove_file(copy).unwrap();
        }
        assert_eq!(
            fs::read_dir(dir.path()).unwrap().count(),
            1,
            "no temp is left"
        );

        fs::remove_file(&target).unwrap();
        let mut prepared = prepare();
        assert_eq!(
            prepared.publish_if(Some(b"mine"), || Ok(())).unwrap(),
            Published::Changed { absent: true }
        );
        fs::write(&target, b"occupant").unwrap();
        assert_eq!(
            prepared.publish_if(None, || Ok(())).unwrap(),
            Published::Changed { absent: false }
        );
        assert_eq!(fs::read(&target).unwrap(), b"occupant");
        fs::remove_file(&target).unwrap();
        assert_eq!(
            prepared.publish_if(None, || Ok(())).unwrap(),
            Published::Done
        );
        assert_eq!(fs::read(&target).unwrap(), b"mine");
    }

    #[test]
    fn atomic_update_retries_on_external_change_without_losing_it() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let path = dir.join("config.edn");
        fs::write(&path, "{:base 1}\n").unwrap();
        let lock = std::sync::Mutex::new(());
        let injected = std::sync::atomic::AtomicBool::new(false);
        atomic_update_with_hooks(
            &path,
            &lock,
            |content| Ok(content.replace('}', " :mine 3}")),
            |_| {
                if !injected.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    fs::write(&path, "{:base 1 :external 2}\n").unwrap();
                }
            },
            |_| {},
        )
        .unwrap();
        let final_content = fs::read_to_string(&path).unwrap();
        assert!(final_content.contains(":external 2"));
        assert!(final_content.contains(":mine 3"));
    }

    #[test]
    fn atomic_update_absent_publish_preserves_a_concurrent_creator() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let path = dir.join("config.edn");
        let lock = std::sync::Mutex::new(());
        let injected = std::sync::atomic::AtomicBool::new(false);
        atomic_update_with_hooks(
            &path,
            &lock,
            |content| Ok(content.replace('}', " :mine 3}")),
            |_| {},
            |_| {
                if !injected.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    fs::write(&path, "{:external 2}\n").unwrap();
                }
            },
        )
        .unwrap();
        let final_content = fs::read_to_string(&path).unwrap();
        assert!(final_content.contains(":external 2"));
        assert!(final_content.contains(":mine 3"));
    }
}

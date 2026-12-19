//! One platform-specific no-replace move for graph, restore, and device files.

use std::io;
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use {cap_std::fs::Dir, std::ffi::OsStr};

/// Move an absolute or caller-resolved path atomically if its destination is absent.
pub fn move_file_noreplace(src: &Path, dest: &Path) -> io::Result<()> {
    #[cfg(feature = "test-faults")]
    tine_base::cost_counters::file_rename();
    #[cfg(any(test, feature = "test-faults"))]
    if let Some(kind) = MOVE_ERRORS.with(|errors| errors.borrow_mut().pop_front()) {
        return Err(io::Error::new(kind, "injected no-replace move failure"));
    }
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    ))]
    {
        use std::os::fd::RawFd;
        move_at(libc::AT_FDCWD as RawFd, src, libc::AT_FDCWD as RawFd, dest)
    }
    #[cfg(target_os = "windows")]
    {
        move_windows(src, dest)
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        target_os = "windows"
    )))]
    {
        let _ = (src, dest);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no-replace move is unavailable",
        ))
    }
}

/// Move a name between already-open directory handles without replacing a target.
#[cfg(not(target_arch = "wasm32"))]
pub fn rename_noreplace_dir(
    from_dir: &Dir,
    from: &Path,
    to_dir: &Dir,
    to: &OsStr,
) -> io::Result<()> {
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    ))]
    {
        use std::os::fd::AsRawFd;
        move_at(
            from_dir.as_raw_fd(),
            from,
            to_dir.as_raw_fd(),
            Path::new(to),
        )
    }
    #[cfg(target_os = "windows")]
    {
        let source = directory_path(from_dir)?.join(from);
        let target = directory_path(to_dir)?.join(to);
        move_windows(&source, &target)
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        target_os = "windows"
    )))]
    {
        let _ = (from_dir, from, to_dir, to);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no-replace move is unavailable",
        ))
    }
}

#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
))]
fn move_at(
    from_dir: std::os::fd::RawFd,
    from: &Path,
    to_dir: std::os::fd::RawFd,
    to: &Path,
) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let from = std::ffi::CString::new(from.as_os_str().as_bytes())?;
    let to = std::ffi::CString::new(to.as_os_str().as_bytes())?;
    #[cfg(any(test, feature = "test-faults"))]
    let refused_for_test = REFUSE_NOREPLACE_FLAG.with(std::cell::Cell::get) || refused_by_name(&to);
    #[cfg(not(any(test, feature = "test-faults")))]
    let refused_for_test = false;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let result = if refused_for_test {
        -1
    } else {
        unsafe {
            // Android's renameat2 wrapper is unavailable on older API levels.
            libc::syscall(
                libc::SYS_renameat2,
                from_dir,
                from.as_ptr(),
                to_dir,
                to.as_ptr(),
                libc::RENAME_NOREPLACE as libc::c_uint,
            )
        }
    };
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let result = if refused_for_test {
        -1
    } else {
        unsafe {
            libc::renameatx_np(
                from_dir,
                from.as_ptr(),
                to_dir,
                to.as_ptr(),
                libc::RENAME_EXCL as libc::c_uint,
            ) as libc::c_long
        }
    };
    if result == 0 {
        return Ok(());
    }
    let error = match refused_for_test {
        true => io::Error::from_raw_os_error(libc::EINVAL),
        false => io::Error::last_os_error(),
    };
    #[cfg(any(target_os = "linux", target_os = "android"))]
    const FLAG_STEP: &str = "renameat2(RENAME_NOREPLACE)";
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    const FLAG_STEP: &str = "renameatx_np(RENAME_EXCL)";
    destination_absent_where_the_flag_is_refused(error, to_dir, &to)
        .map_err(super::platform_step::at(FLAG_STEP))?;
    let result = unsafe { libc::renameat(from_dir, from.as_ptr(), to_dir, to.as_ptr()) };
    (result == 0).then_some(()).ok_or_else(|| {
        super::platform_step::at("renameat after the no-replace flag was refused")(
            io::Error::last_os_error(),
        )
    })
}

/// GH #538 (master 1739c5109a72; Martin's decision B1, 2026-09-24): Android
/// 11-14 shared storage (MediaProvider's FUSE daemon) and NFS answer the
/// no-replace flag with `EINVAL` while a plain rename works, so every save,
/// create and page rename failed there. Only a refusal of the flag itself
/// (`EINVAL`, `ENOSYS`, `EOPNOTSUPP`/`ENOTSUP`) lets [`move_at`] fall back to a
/// plain rename, and only after this absence check; an occupied `to` stays
/// `EEXIST` with nothing moved, and every other failure is returned. Given up
/// on such storage only: a file an external writer creates at `to` in the
/// microseconds between the check and the rename is replaced. Windows has no
/// such refusal on record and keeps its single call.
#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
))]
fn destination_absent_where_the_flag_is_refused(
    error: io::Error,
    to_dir: std::os::fd::RawFd,
    to: &std::ffi::CStr,
) -> io::Result<()> {
    if !refuses_flag(&error) {
        return Err(error);
    }
    let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
    let probe = unsafe {
        libc::fstatat(
            to_dir,
            to.as_ptr(),
            stat.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    if probe == 0 {
        return Err(io::Error::from_raw_os_error(libc::EEXIST));
    }
    match io::Error::last_os_error().raw_os_error() == Some(libc::ENOENT) {
        true => Ok(()),
        false => Err(error),
    }
}

/// Whether a rename flag's `error` says the filesystem refuses the flag
/// (`EINVAL`, `ENOSYS`, `EOPNOTSUPP`/`ENOTSUP`): the no-replace flag here, the
/// exchange in `atomic_file`'s swap. The one classification.
#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
))]
pub(crate) fn refuses_flag(error: &io::Error) -> bool {
    let refused = [libc::EINVAL, libc::ENOSYS, libc::EOPNOTSUPP, libc::ENOTSUP];
    error
        .raw_os_error()
        .is_some_and(|errno| refused.contains(&errno))
}

/// A destination leaf with this prefix fails as flag-refusing storage does, on
/// any thread: the page host publishes off its caller's thread.
#[cfg(any(test, feature = "test-faults"))]
pub const REFUSE_NOREPLACE_LEAF: &str = "gh538-flag-refused";
#[cfg(any(test, feature = "test-faults"))]
pub static REFUSED_BY_NAME: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(all(any(test, feature = "test-faults"), unix))]
fn refused_by_name(to: &std::ffi::CStr) -> bool {
    let leaf = to
        .to_bytes()
        .rsplit(|byte| *byte == b'/')
        .next()
        .unwrap_or_default();
    let refused = leaf.starts_with(REFUSE_NOREPLACE_LEAF.as_bytes());
    if refused {
        REFUSED_BY_NAME.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    refused
}

#[cfg(any(test, feature = "test-faults"))]
thread_local! {
    /// Fault the audited move boundary without changing either real path.
    pub static MOVE_ERRORS: std::cell::RefCell<std::collections::VecDeque<io::ErrorKind>> = const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
    /// Make this thread's no-replace moves fail as flag-refusing storage does
    /// (`EINVAL`, GH #538); `no_replace_tests.rs` drives it through the store.
    pub static REFUSE_NOREPLACE_FLAG: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Copy regular files and directories; symlinks and special files are skipped
/// (following one could read outside the source tree). Each copied file goes
/// through [`crate::atomic_file::atomic_write_new`] and keeps its source
/// permissions; each copied directory is synced through
/// [`crate::directory_durability::sync_directory_entry`].
pub fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let kind = std::fs::symlink_metadata(from)?.file_type();
    if kind.is_dir() {
        std::fs::create_dir_all(to)?;
        for child in std::fs::read_dir(from)? {
            let child = child?;
            copy_tree(&child.path(), &to.join(child.file_name()))?;
        }
        crate::directory_durability::sync_directory_entry(to)
    } else if kind.is_file() {
        // Reuse the audited device publication path. A copy is one existing
        // file format, and its source is read-only throughout the operation.
        crate::atomic_file::atomic_write_new(to, &std::fs::read(from)?)?;
        std::fs::set_permissions(to, std::fs::metadata(from)?.permissions())
    } else {
        Ok(())
    }
}

/// Move `from` to `to` without replacing an existing entry, then sync `to`'s
/// parent directory entry.
pub fn publish_directory_entry(from: &Path, to: &Path) -> io::Result<()> {
    move_file_noreplace(from, to)?;
    to.parent()
        .map_or(Ok(()), crate::directory_durability::sync_directory_entry)
}

#[cfg(windows)]
fn move_windows(src: &Path, dest: &Path) -> io::Result<()> {
    // The shared path form: past MAX_PATH as `\\?\` (REVIEW-2b-r2 R2).
    let src = super::atomic_file::native_path(src);
    let dest = super::atomic_file::native_path(dest);
    // Rust std::fs::rename uses MOVEFILE_REPLACE_EXISTING on Windows. This
    // write-through move omits that flag, so an existing target is refused.
    // Windows has no supported directory fsync; this also makes publication
    // wait for the namespace move to reach disk.
    let result = unsafe {
        windows_sys::Win32::Storage::FileSystem::MoveFileExW(
            src.as_ptr(),
            dest.as_ptr(),
            windows_sys::Win32::Storage::FileSystem::MOVEFILE_WRITE_THROUGH,
        )
    };
    (result != 0).then_some(()).ok_or_else(|| {
        super::platform_step::at("MoveFileExW(MOVEFILE_WRITE_THROUGH)")(io::Error::last_os_error())
    })
}

#[cfg(windows)]
fn directory_path(dir: &Dir) -> io::Result<std::path::PathBuf> {
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
    let handle = dir.as_raw_handle();
    let needed = unsafe { GetFinalPathNameByHandleW(handle, std::ptr::null_mut(), 0, 0) };
    if needed == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut wide = vec![0u16; needed as usize + 1];
    let written =
        unsafe { GetFinalPathNameByHandleW(handle, wide.as_mut_ptr(), wide.len() as u32, 0) };
    if written == 0 || written as usize >= wide.len() {
        return Err(io::Error::last_os_error());
    }
    Ok(std::path::PathBuf::from(std::ffi::OsString::from_wide(
        &wide[..written as usize],
    )))
}

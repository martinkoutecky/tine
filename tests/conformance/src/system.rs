//! For tests: what each system does in its own way. Called like the calls of Unix.

use std::io::Result;
use std::path::Path;

/// Windows makes a link only for an administrator, or when its developer mode is on, and has to know whether it leads to
/// a folder.
pub fn symlink(target: impl AsRef<Path>, at: impl AsRef<Path>) -> Result<()> {
    let (target, at) = (target.as_ref(), at.as_ref());
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, at);
    #[cfg(windows)]
    if at.parent().unwrap_or(at).join(target).is_dir() {
        std::os::windows::fs::symlink_dir(target, at)
    } else {
        std::os::windows::fs::symlink_file(target, at)
    }
}

/// Of a mode Windows knows only whether a file may be written. One that nobody may read, and a closed folder, it hasn't.
pub fn set_mode(path: impl AsRef<Path>, mode: u32) -> Result<()> {
    #[cfg(unix)]
    return std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(mode));
    #[cfg(windows)]
    {
        let mut now = std::fs::metadata(&path)?.permissions();
        now.set_readonly(mode & 0o200 == 0);
        std::fs::set_permissions(path, now)
    }
}

/// On Windows only who may write a file may say when it was written.
pub fn set_modified(path: impl AsRef<Path>, time: std::time::SystemTime) -> Result<()> {
    std::fs::OpenOptions::new().write(true).open(path)?.set_modified(time)
}

/// A name that is no text.
pub fn no_text() -> std::ffi::OsString {
    #[cfg(unix)]
    return std::os::unix::ffi::OsStringExt::from_vec(b"caf\xe9.png".to_vec());
    #[cfg(windows)]
    std::os::windows::ffi::OsStringExt::from_wide(&[0xd800, 0x61])
}

//! The one answer to "may this path be opened as a regular file".
//!
//! Threat scenario (sync delivery, external editors, imported content): a
//! graph file, an asset or a caller-selected device path can name a FIFO,
//! socket or device node. A blocking `open` of a FIFO with no writer hangs the
//! caller before any later check runs, and opening a device node can have side
//! effects. Path metadata refuses a non-regular file before the open; the open
//! is nonblocking on Unix, so a path swapped for a FIFO after that check cannot
//! hang either; the opened handle's metadata rechecks the race. `O_NONBLOCK`
//! has no effect on reads of a regular file.
//!
//! Cost: one path `stat` (or `lstat`), one `open`, one `fstat`.

use std::fs::{self, File};
use std::io;
use std::path::Path;

/// What the opener does when the path's final component is a symlink.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinalSymlink {
    /// Open the symlink's target (it must itself be a regular file).
    Follow,
    /// Refuse it as [`OpenRegularError::FinalSymlink`]; on Unix the open also
    /// carries `O_NOFOLLOW`, so a symlink swapped in after the check is refused.
    Refuse,
}

/// Why [`open_regular_file`] refused a path.
#[derive(Debug)]
pub enum OpenRegularError {
    /// The path's metadata or the open itself failed.
    Io(io::Error),
    /// The path names a directory, FIFO, socket or device node.
    NotRegular,
    /// The final component is a symlink and the caller asked to refuse it.
    FinalSymlink,
}

impl From<io::Error> for OpenRegularError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<OpenRegularError> for io::Error {
    fn from(error: OpenRegularError) -> Self {
        match error {
            OpenRegularError::Io(error) => error,
            OpenRegularError::NotRegular => {
                io::Error::new(io::ErrorKind::InvalidInput, "not a file")
            }
            OpenRegularError::FinalSymlink => {
                io::Error::new(io::ErrorKind::InvalidInput, "final symlink refused")
            }
        }
    }
}

/// Open `path` for reading only if it is a regular file; returns the handle
/// and its metadata (from the handle, so callers need no second `fstat`).
pub fn open_regular_file(
    path: &Path,
    final_symlink: FinalSymlink,
) -> Result<(File, fs::Metadata), OpenRegularError> {
    let meta = match final_symlink {
        FinalSymlink::Follow => fs::metadata(path)?,
        FinalSymlink::Refuse => fs::symlink_metadata(path)?,
    };
    if meta.file_type().is_symlink() {
        return Err(OpenRegularError::FinalSymlink);
    }
    if !meta.is_file() {
        return Err(OpenRegularError::NotRegular);
    }
    #[cfg(unix)]
    let file = {
        use std::os::unix::fs::OpenOptionsExt;
        let nofollow = match final_symlink {
            FinalSymlink::Follow => 0,
            FinalSymlink::Refuse => libc::O_NOFOLLOW,
        };
        fs::File::options()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | nofollow)
            .open(path)?
    };
    #[cfg(not(unix))]
    let file = fs::File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(OpenRegularError::NotRegular);
    }
    Ok((file, meta))
}

/// Reads a regular file ([`open_regular_file`], following a final
/// symlink: the caller chose the path) and never more than `max`
/// bytes: the read stops at `max + 1` so a file that grows (or lies about its
/// length) after the check cannot allocate past the limit (I-22). A larger file
/// is `Ok(None)`. The one bounded-read door: plugin files, app-data JSON and
/// caller-selected images all read through it.
pub fn read_bounded(path: &Path, max: u64) -> io::Result<Option<Vec<u8>>> {
    use std::io::Read;
    let (file, meta) = open_regular_file(path, FinalSymlink::Follow)?;
    if meta.len() > max {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= max).then_some(bytes))
}

/// Reads app-data text (settings, session, workspaces) through [`read_bounded`].
/// Threat scenario (disk error / interrupted write / external editor): a
/// damaged or replaced file must not be read whole into memory or hang on a
/// FIFO. Over the limit is `InvalidData`, so callers keep their existing
/// "unreadable" handling.
pub fn read_app_text(path: &Path) -> io::Result<String> {
    /// Far above any real session, far below an allocation hazard.
    const MAX_APP_TEXT_BYTES: u64 = 32 * 1024 * 1024;
    let bytes = read_bounded(path, MAX_APP_TEXT_BYTES)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "file too large"))?;
    String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn a_regular_file_opens_under_either_policy() {
        let dir = crate::test_support::fresh_dir("tine-regular-file-");
        let path = dir.join("a.txt");
        fs::write(&path, b"bytes").unwrap();
        for policy in [FinalSymlink::Follow, FinalSymlink::Refuse] {
            let mut text = String::new();
            open_regular_file(&path, policy)
                .unwrap()
                .0
                .read_to_string(&mut text)
                .unwrap();
            assert_eq!(text, "bytes");
        }
        assert!(matches!(
            open_regular_file(&dir, FinalSymlink::Follow),
            Err(OpenRegularError::NotRegular)
        ));
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_final_symlink_follows_or_is_refused_as_asked() {
        let dir = crate::test_support::fresh_dir("tine-regular-file-link-");
        fs::write(dir.join("target.txt"), b"bytes").unwrap();
        std::os::unix::fs::symlink(dir.join("target.txt"), dir.join("link.txt")).unwrap();
        assert!(open_regular_file(&dir.join("link.txt"), FinalSymlink::Follow).is_ok());
        assert!(matches!(
            open_regular_file(&dir.join("link.txt"), FinalSymlink::Refuse),
            Err(OpenRegularError::FinalSymlink)
        ));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn app_text_read_refuses_an_oversize_file_without_reading_it() {
        // I-22 (disk error / replaced file): a sparse 33 MiB "session" is refused
        // from its length, as InvalidData so callers keep their unreadable path.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        let file = fs::File::create(&path).unwrap();
        file.set_len(33 * 1024 * 1024).unwrap();
        assert_eq!(
            read_app_text(&path).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        fs::write(&path, "{}").unwrap();
        assert_eq!(read_app_text(&path).unwrap(), "{}");
        assert_eq!(
            read_app_text(&dir.path().join("missing"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
    }

    #[cfg(unix)]
    #[test]
    fn app_text_read_refuses_a_fifo_without_waiting_for_a_writer() {
        use std::sync::mpsc;
        use std::time::Duration;
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("tine-settings.json");
        let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        let (tx, rx) = mpsc::channel();
        let reader = fifo.clone();
        let worker = std::thread::spawn(move || {
            tx.send(read_app_text(&reader).map_err(|e| e.to_string()))
                .unwrap();
        });
        let quick = rx.recv_timeout(Duration::from_millis(100));
        if quick.is_err() {
            let _writer = fs::OpenOptions::new().write(true).open(&fifo).unwrap();
        }
        let was_quick = quick.is_ok();
        let result = quick.unwrap_or_else(|_| rx.recv_timeout(Duration::from_secs(2)).unwrap());
        worker.join().unwrap();
        assert_eq!(result.unwrap_err(), "not a file");
        assert!(was_quick, "app-data read waited for a writer");
    }
}

//! Durable writes for the device settings file outside graph roots.

use std::fs;
use std::io;
use std::path::Path;
use tine_files::atomic_file::atomic_write_new;
use tine_files::no_replace::move_file_noreplace;
use tine_files::regular_file::read_bounded;

/// [`read_bounded`] for a caller-selected image; the caller enforces graph scope.
pub(crate) fn read_regular_file_bounded(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    read_bounded(path, max)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "image too large".into())
}

/// Device source errors remain distinct so the command can preserve its wire text.
#[derive(Debug)]
pub(crate) enum DeviceAssetImportError {
    Name(String),
    Io(io::Error),
}

/// Open a caller-selected device file once, then stream it through the graph
/// asset transaction. The asset client owns filename and collision policy.
pub(crate) fn import_asset_from_path(
    store: &tine_store::Store,
    path: &str,
    name: Option<&str>,
) -> Result<String, DeviceAssetImportError> {
    let source_filename = Path::new(path).file_name().and_then(|value| value.to_str());
    let chosen = tine_ops::assets::choose_import_name(source_filename, name)
        .map_err(DeviceAssetImportError::Name)?;
    let (source, _) = tine_files::regular_file::open_regular_file(
        Path::new(path),
        tine_files::regular_file::FinalSymlink::Follow,
    )
    .map_err(|error| DeviceAssetImportError::Io(error.into()))?;
    tine_ops::assets::import_asset(
        store,
        &chosen,
        tine_store::Content::Stream {
            source,
            max_bytes: u64::MAX,
        },
    )
    .map_err(DeviceAssetImportError::Io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tine_files::directory_durability;

    #[test]
    fn namespace_sync_preserves_results_and_uses_the_private_windows_boundary() {
        let dir = tempfile::tempdir().unwrap();
        directory_durability::sync_private_directory(dir.path()).unwrap();
        let missing = dir.path().join("missing");
        #[cfg(target_os = "windows")]
        {
            let (store, ..) = tine_store::Store::open(dir.path(), Default::default()).unwrap();
            let before = store.diagnostics()["storage"]["windowsDirectoryFlush"]["apiFailed"]
                .as_u64()
                .unwrap();
            directory_durability::sync_private_directory(&missing).unwrap();
            let after = store.diagnostics()["storage"]["windowsDirectoryFlush"]["apiFailed"]
                .as_u64()
                .unwrap();
            assert!(
                after >= before + 1,
                "namespace sync must attempt the private flush"
            );
            store.close();
        }
        #[cfg(any(
            target_os = "linux",
            target_os = "android",
            target_os = "macos",
            target_os = "ios"
        ))]
        {
            let expected = directory_durability::sync_directory_witness(&missing).unwrap_err();
            let actual = directory_durability::sync_private_directory(&missing).unwrap_err();
            assert_eq!(actual.kind(), io::ErrorKind::NotFound);
            assert_eq!(actual.kind(), expected.kind());
            assert_eq!(actual.to_string(), expected.to_string());
        }
    }

    #[test]
    fn clipboard_file_import_streams_original_bytes_above_bitmap_budget() {
        use std::io::{Read, Seek, Write};
        let graph = tempfile::tempdir().unwrap();
        let source_dir = tempfile::tempdir().unwrap();
        let source = source_dir.path().join("original.tiff");
        let mut file = std::fs::File::create(&source).unwrap();
        file.write_all(b"original header").unwrap();
        file.set_len(65 * 1024 * 1024).unwrap();
        file.seek(std::io::SeekFrom::End(-4)).unwrap();
        file.write_all(b"tail").unwrap();
        drop(file);
        let (store, ..) = tine_store::Store::open(graph.path(), Default::default()).unwrap();
        let name = import_asset_from_path(&store, source.to_str().unwrap(), None).unwrap();
        let stored = tine_ops::assets::path_for_os_handoff(&store, &name).unwrap();
        assert_eq!(std::fs::metadata(&stored).unwrap().len(), 65 * 1024 * 1024);
        let mut original = std::fs::File::open(&source).unwrap();
        let mut imported = std::fs::File::open(stored).unwrap();
        let mut a = [0; 65536];
        let mut b = [0; 65536];
        loop {
            let count = original.read(&mut a).unwrap();
            if count == 0 {
                break;
            }
            imported.read_exact(&mut b[..count]).unwrap();
            assert_eq!(&a[..count], &b[..count]);
        }
    }

    #[cfg(unix)]
    #[test]
    fn bounded_image_read_refuses_fifo_without_waiting_for_writer() {
        use std::sync::mpsc;
        use std::time::Duration;
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("pipe.png");
        let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        let (tx, rx) = mpsc::channel();
        let reader = fifo.clone();
        let worker = std::thread::spawn(move || {
            tx.send(read_regular_file_bounded(&reader, 16)).unwrap();
        });
        let quick = rx.recv_timeout(Duration::from_millis(100));
        if quick.is_err() {
            let _writer = fs::OpenOptions::new().write(true).open(&fifo).unwrap();
        }
        let was_quick = quick.is_ok();
        let result = quick.unwrap_or_else(|_| rx.recv_timeout(Duration::from_secs(2)).unwrap());
        worker.join().unwrap();
        assert_eq!(result.unwrap_err(), "not a file");
        assert!(was_quick, "FIFO read waited for a writer");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn bounded_image_read_stops_at_the_limit_even_when_metadata_undercounts() {
        // og 15b K09 (I-22): the local-image read stops at the limit itself.
        // A procfs file reports length 0 to metadata but yields more bytes,
        // the deterministic stand-in for a file that grows after the check.
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("grows.png");
        std::os::unix::fs::symlink("/proc/self/status", &image).unwrap();
        assert_eq!(fs::metadata(&image).unwrap().len(), 0);
        assert_eq!(
            read_regular_file_bounded(&image, 16).unwrap_err(),
            "image too large"
        );
        let small = dir.path().join("small.png");
        fs::write(&small, [7u8; 16]).unwrap();
        assert_eq!(read_regular_file_bounded(&small, 16).unwrap(), [7u8; 16]);
        assert_eq!(
            read_regular_file_bounded(dir.path(), 16).unwrap_err(),
            "not a file"
        );
    }

    #[test]
    fn import_path_selects_name_before_open_and_streams_once() {
        let root = std::env::temp_dir().join(format!("tine-device-import-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for area in ["pages", "journals", "assets"] {
            fs::create_dir_all(root.join(area)).unwrap();
        }
        let source = root.with_extension("source.bin");
        fs::write(&source, b"media").unwrap();
        let store = tine_store::Store::open(&root, tine_store::OpenOptions::default())
            .unwrap()
            .0;
        assert!(
            matches!(import_asset_from_path(&store, source.to_str().unwrap(), Some("../bad")),
            Err(DeviceAssetImportError::Name(message)) if message == "bad asset name")
        );
        assert_eq!(
            import_asset_from_path(&store, source.to_str().unwrap(), Some("kept.bin")).unwrap(),
            "kept.bin"
        );
        assert_eq!(fs::read(root.join("assets/kept.bin")).unwrap(), b"media");
        fs::remove_file(source).unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn asset_import_refuses_fifo_without_waiting_for_writer() {
        // og C (I-22): a dropped `capture.png` that is a FIFO with no writer
        // must be refused before a blocking open, and leave no asset.
        use std::sync::mpsc;
        use std::time::Duration;
        let graph = tempfile::tempdir().unwrap();
        for area in ["pages", "journals", "assets"] {
            fs::create_dir_all(graph.path().join(area)).unwrap();
        }
        let outside = tempfile::tempdir().unwrap();
        let fifo = outside.path().join("capture.png");
        let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        let root = graph.path().to_path_buf();
        let path = fifo.to_str().unwrap().to_owned();
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let store = tine_store::Store::open(&root, tine_store::OpenOptions::default())
                .unwrap()
                .0;
            let started = std::time::Instant::now();
            let result = import_asset_from_path(&store, &path, None);
            tx.send((result.map_err(|e| format!("{e:?}")), started.elapsed()))
                .unwrap();
        });
        // Store::open may take a while on a loaded machine; the claim is about
        // the import call itself, which the worker times.
        let outcome = rx.recv_timeout(Duration::from_secs(30));
        if outcome.is_err() {
            // Release a hung open so the test thread can finish and report.
            let _writer = fs::OpenOptions::new().write(true).open(&fifo).unwrap();
        }
        let (result, elapsed) = outcome.expect("asset import hung on a FIFO with no writer");
        worker.join().unwrap();
        assert!(result.unwrap_err().contains("not a file"));
        assert!(
            elapsed < Duration::from_secs(5),
            "import waited {elapsed:?}"
        );
        assert_eq!(
            fs::read_dir(graph.path().join("assets")).unwrap().count(),
            0
        );
    }
}

/// Atomic write: write to a temp file in the same directory, then rename. The
/// temp name is unique per write (pid + sequence) so two concurrent writers to
/// the same path (e.g. an autosave and a highlight/rename rewrite) can't truncate
/// each other's temp; the rename is still atomic. The temp is removed if the
/// write fails, so a unique name never leaks an orphan behind.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    tine_files::atomic_file::atomic_write(path, bytes)
}

/// Copy regular files and directories; symlinks and special files are skipped
/// (none of the allowlisted entries contains one, and following one could read
/// outside the released dir).
pub(crate) fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let kind = fs::symlink_metadata(from)?.file_type();
    if kind.is_dir() {
        fs::create_dir_all(to)?;
        for child in fs::read_dir(from)? {
            let child = child?;
            copy_tree(&child.path(), &to.join(child.file_name()))?;
        }
        sync_dir(to)
    } else if kind.is_file() {
        // Reuse the audited device publication path. A copy is one existing
        // file format, and its source is read-only throughout the operation.
        atomic_write_new(to, &fs::read(from)?)?;
        fs::set_permissions(to, fs::metadata(from)?.permissions())
    } else {
        Ok(())
    }
}

/// The one rename: publish a staged entry, or set a Welcome-only dir aside.
pub(crate) fn publish_directory_entry(from: &Path, to: &Path) -> io::Result<()> {
    move_file_noreplace(from, to)?;
    to.parent().map_or(Ok(()), sync_dir)
}

fn sync_dir(dir: &Path) -> io::Result<()> {
    tine_files::directory_durability::sync_directory_entry(dir)
}

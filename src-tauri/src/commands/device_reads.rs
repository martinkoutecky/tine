//! Device-only reads run wholly on the blocking pool, including settings,
//! canonicalization and bound-graph checks. Graph bytes still use tine-store.
use std::path::Path;

use crate::state::AppState;
use tauri::Manager;
use tine_files::regular_file::read_bounded;
use tine_ops::assets::ASSET_INGRESS_MAX_BYTES;

/// [`read_bounded`] for a caller-selected file; the caller enforces graph scope.
pub(crate) fn read_regular_file_bounded(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    read_bounded(path, max)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "image too large".into())
}

pub(super) fn read_local_image(
    path: &str,
    app: &tauri::AppHandle,
) -> Result<tauri::ipc::Response, String> {
    use crate::settings::{device_bool, file_prefs};
    if !device_bool(app, file_prefs::ALLOW_LOCAL_FILE_IMAGES) {
        return Err("local-file images are disabled".into());
    }
    let p = image_path(path)?;
    let p = super::refuse_bound_graph_path(p, &app.state::<AppState>())?;
    read_regular_file_bounded(&p, ASSET_INGRESS_MAX_BYTES as u64).map(tauri::ipc::Response::new)
}

pub(super) fn image_path(path: &str) -> Result<&std::path::Path, String> {
    if tine_names::link::is_ambiguous_drive(path) {
        return Err("not an image file".into());
    }
    let p = std::path::Path::new(path);
    let ext_ok = p
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| tine_base::media_mime::from_extension(e).starts_with("image/"));
    if !ext_ok {
        return Err("not an image file".into());
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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
}

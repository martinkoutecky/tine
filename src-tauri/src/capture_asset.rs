//! Quick Capture's narrow asset import (GH #835). The capture window has no
//! graph slot of its own and, by design, no `GraphContext` access to the
//! generic asset commands (`capture_binding_never_grants_generic_graphcontext_
//! mutation_access`). These two commands resolve the graph its show was bound
//! to instead (window label and binding generation checked in
//! `capture_asset_slot`, like `capture_quick_switch`) and then run the same
//! asset transaction as `import_asset` / `save_asset`. The capture editor
//! writes the returned name into its block text; the graph window appends that
//! text to the journal or page as before (single writer).
use std::io;
use std::path::Path;

use crate::commands::{decode_asset_b64, feature_asset_error};
use crate::state::{capture_asset_slot, AppState, GraphSlot};
use tauri::{State, WebviewWindow};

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
        tine_engine::Content::Stream {
            source,
            max_bytes: u64::MAX,
        },
    )
    .map_err(DeviceAssetImportError::Io)
}

/// Import the file at `path` into the slot's graph assets (one store-writer
/// transaction). Shared by the graph window's `import_asset` and
/// `capture_import_asset`.
pub(crate) fn import_asset_blocking(
    slot: &GraphSlot,
    path: &str,
    name: Option<&str>,
) -> Result<String, String> {
    import_asset_from_path(&slot.store, path, name).map_err(|error| match error {
        DeviceAssetImportError::Name(message) => message,
        DeviceAssetImportError::Io(error) => feature_asset_error(error, slot),
    })
}

/// Save pasted bytes (base64, bounded) into the slot's graph assets. Shared by
/// `save_asset` and `capture_save_asset`.
pub(crate) fn save_asset_blocking(
    slot: &GraphSlot,
    name: &str,
    bytes_b64: &str,
) -> Result<String, String> {
    let bytes = decode_asset_b64(bytes_b64)?;
    tine_ops::assets::save_asset(&slot.store, name, &bytes)
        .map_err(|error| feature_asset_error(error, slot))
}

#[tine_interface::command]
pub(crate) async fn capture_import_asset(
    path: String,
    name: Option<String>,
    binding_generation: Option<u64>,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let slot = capture_asset_slot(&state, window.label(), binding_generation)?;
    crate::state::off_ui(move || import_asset_blocking(&slot, &path, name.as_deref())).await
}

#[tine_interface::command]
pub(crate) async fn capture_save_asset(
    name: String,
    bytes_b64: String,
    binding_generation: Option<u64>,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let slot = capture_asset_slot(&state, window.label(), binding_generation)?;
    crate::state::off_ui(move || save_asset_blocking(&slot, &name, &bytes_b64)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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
        let outcome = rx.recv_timeout(Duration::from_secs(30));
        if outcome.is_err() {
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

//! Device-only reads run wholly on the blocking pool, including settings,
//! canonicalization and bound-graph checks. Graph bytes still use tine-store.
use crate::state::AppState;
use tauri::Manager;
use tine_ops::assets::ASSET_INGRESS_MAX_BYTES;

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
    crate::device_io::read_regular_file_bounded(&p, ASSET_INGRESS_MAX_BYTES as u64)
        .map(tauri::ipc::Response::new)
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

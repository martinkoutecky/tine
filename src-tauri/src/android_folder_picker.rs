#[cfg(target_os = "android")]
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
#[cfg(target_os = "android")]
use tauri::{
    plugin::{Builder, PluginApi, PluginHandle, TauriPlugin},
    AppHandle, Manager, Runtime, State,
};

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "page.tine.app";

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct GraphFolderPickResult {
    status: String,
    path: Option<String>,
    /// Android deletes this folder when some app is uninstalled, so no new graph goes there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(test, ts(as = "Option<bool>", optional))]
    removed_with_app: bool,
    /// The refused file access is the Storage permission of Android 10 and older,
    /// which has no "All files access" setting.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(test, ts(as = "Option<bool>", optional))]
    ordinary_permission: bool,
}

/// Where Tine proposes to put a new graph on Android.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct NewGraphParent {
    path: String,
    /// File access was refused, so this is the app's private directory: no other
    /// app can read it and Android deletes it with the app.
    in_app_storage: bool,
    /// See [`GraphFolderPickResult::ordinary_permission`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(test, ts(as = "Option<bool>", optional))]
    ordinary_permission: bool,
}

/// Whether Android deletes `path` with the app that owns it: anything at or
/// below `Android/data`, `Android/media` or `Android/obb` of a shared volume. Pure.
pub(crate) fn removed_with_app(path: &str) -> bool {
    let names: Vec<&str> = path.split('/').filter(|name| !name.is_empty()).collect();
    names.windows(2).any(|pair| {
        pair[0].eq_ignore_ascii_case("Android")
            && ["data", "media", "obb"]
                .iter()
                .any(|owned| pair[1].eq_ignore_ascii_case(owned))
    })
}

/// Whether the canonical path `root` is in this app's private directory
/// `app_data`, which Android deletes with the app and no other app can read.
pub(crate) fn in_app_storage(app_data: &std::path::Path, root: &std::path::Path) -> bool {
    let private = app_data.canonicalize();
    root.starts_with(private.as_deref().unwrap_or(app_data))
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub(crate) enum GraphFolderLocation {
    Local,
    Icloud,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "status", rename_all = "lowercase")]
pub(crate) enum PreparedGraphFolder {
    Ready {
        location: GraphFolderLocation,
        // Swift may rebase a remembered path after iOS moves the app container.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(test, ts(optional))]
        path: Option<String>,
    },
    Refused,
}

#[cfg(any(
    target_os = "linux",
    target_os = "macos",
    target_os = "windows",
    target_os = "android"
))]
#[tine_interface::command]
pub(crate) async fn prepare_graph_folder(_path: String) -> Result<PreparedGraphFolder, String> {
    Err("iOS folder preparation is unsupported on this platform".to_string())
}

#[cfg(target_os = "android")]
pub(crate) struct AndroidFolderPicker<R: Runtime>(PluginHandle<R>);

#[cfg(target_os = "android")]
impl<R: Runtime> AndroidFolderPicker<R> {
    fn pick_graph_folder(&self) -> Result<GraphFolderPickResult, String> {
        let mut picked = self.call("pickGraphFolder")?;
        picked.removed_with_app = picked.path.as_deref().is_some_and(removed_with_app);
        Ok(picked)
    }

    fn call(&self, command: &str) -> Result<GraphFolderPickResult, String> {
        self.0
            .run_mobile_plugin(command, ())
            .map_err(|e| e.to_string())
    }
}

/// Ask the user for file access and answer where a new graph goes: the shared
/// Documents folder, or the app's private directory when access is refused.
/// Creates that parent folder when it is missing; waits for the user.
#[cfg(target_os = "android")]
#[tine_interface::command]
pub(crate) async fn request_graph_parent<R: Runtime>(
    app: AppHandle<R>,
    picker: State<'_, AndroidFolderPicker<R>>,
) -> Result<NewGraphParent, String> {
    let answer = picker.call("requestGraphParent")?;
    let shared = answer.path;
    let in_app_storage = shared.is_none();
    let dir = match shared {
        Some(path) => std::path::PathBuf::from(path),
        None => app
            .path()
            .app_data_dir()
            .map_err(|e| format!("couldn't resolve app data dir: {e}"))?,
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("couldn't create {}: {e}", dir.display()))?;
    Ok(NewGraphParent {
        path: dir.display().to_string(),
        in_app_storage,
        ordinary_permission: answer.ordinary_permission,
    })
}

#[cfg(any(
    target_os = "linux",
    target_os = "macos",
    target_os = "windows",
    target_os = "ios"
))]
#[tine_interface::command]
pub(crate) async fn request_graph_parent() -> Result<NewGraphParent, String> {
    Err("Only Android proposes a folder for a new graph".to_string())
}

#[cfg(target_os = "android")]
#[tine_interface::command]
pub(crate) async fn pick_graph_folder<R: Runtime>(
    _app: AppHandle<R>,
    picker: State<'_, AndroidFolderPicker<R>>,
) -> Result<GraphFolderPickResult, String> {
    picker.pick_graph_folder()
}

// iOS must be excluded here, not just at the registration site in lib.rs:
// `#[tauri::command]` emits crate-root `__cmd__*` / `__tauri_command_name_*`
// macros at the point of DEFINITION, so an iOS-compiled stub here collides with
// `ios_folder_picker::pick_graph_folder` (E0428) even though only one of them is
// ever registered (master 963cd2fd0).
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
#[tine_interface::command]
pub(crate) async fn pick_graph_folder() -> Result<GraphFolderPickResult, String> {
    Err("Android folder picker is unsupported on this platform".to_string())
}

#[cfg(target_os = "android")]
fn init_android<R: Runtime, C: DeserializeOwned>(
    _app: &AppHandle<R>,
    api: PluginApi<R, C>,
) -> Result<AndroidFolderPicker<R>, Box<dyn std::error::Error>> {
    let handle = api.register_android_plugin(PLUGIN_IDENTIFIER, "GraphFolderPickerPlugin")?;
    Ok(AndroidFolderPicker(handle))
}

#[cfg(target_os = "android")]
pub(crate) fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("android-folder-picker")
        .setup(|app, api| {
            let picker = init_android(app, api)?;
            app.manage(picker);
            Ok(())
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::{removed_with_app, GraphFolderPickResult};

    #[test]
    fn folders_android_deletes_with_an_app_are_told_from_the_users_own() {
        for app_owned in [
            "/storage/emulated/0/Android/media/page.tine.app",
            "/storage/emulated/0/Android/data/page.tine.app/files/notes",
            "/storage/1A2B-3C4D/android/Media",
            "/storage/emulated/0/Android/obb/",
        ] {
            assert!(removed_with_app(app_owned), "{app_owned}");
        }
        for own in [
            "/storage/emulated/0/",
            "/storage/emulated/0/Documents",
            "/storage/emulated/0/Android",
            "/storage/emulated/0/Notes/Android phones/data",
            "/storage/1A2B-3C4D/media",
        ] {
            assert!(!removed_with_app(own), "{own}");
        }
    }

    #[test]
    fn native_folder_pick_serializes_the_path_key_even_on_cancellation() {
        for (raw, expected_path) in [
            (
                serde_json::json!({ "status": "cancelled" }),
                serde_json::Value::Null,
            ),
            (
                serde_json::json!({ "status": "picked", "path": "/graph" }),
                serde_json::json!("/graph"),
            ),
        ] {
            let result: GraphFolderPickResult = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(
                serde_json::to_value(result).unwrap(),
                serde_json::json!({ "status": raw["status"], "path": expected_path })
            );
        }
    }
}

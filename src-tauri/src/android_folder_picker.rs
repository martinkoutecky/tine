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
        self.0
            .run_mobile_plugin("pickGraphFolder", ())
            .map_err(|e| e.to_string())
    }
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
    use super::GraphFolderPickResult;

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

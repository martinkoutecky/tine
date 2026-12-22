//! The file list Linux programs put on the clipboard.

/// The local paths in a `text/uri-list`; other lines are left out. O(input bytes).
pub(crate) fn file_uri_paths(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter_map(|line| tauri::Url::parse(line).ok()?.to_file_path().ok())
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

//! Handing a file or folder to the system: its program for it, or its file manager.

#[cfg(all(desktop, not(target_os = "windows")))]
use crate::platform::{opener_command, spawn_reaped};

/// The path as the Windows shell takes it: `canonicalize` answers `\\?\C:\...`.
#[cfg(target_os = "windows")]
fn shell_path(path: &std::path::Path) -> String {
    tine_base::graph_paths::normalize_graph_path(&path.to_string_lossy())
}

/// Opens in the system's program. Windows' own shell says when there is none.
#[cfg(desktop)]
pub(crate) fn shell_open(path: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    return tauri_plugin_opener::open_path(shell_path(path), None::<&str>)
        .map_err(|e| e.to_string());

    #[cfg(target_os = "macos")]
    return spawn_reaped(opener_command("open").arg(path));

    #[cfg(target_os = "linux")]
    return spawn_reaped(opener_command("xdg-open").arg(path));
}

#[cfg(desktop)]
pub(crate) fn shell_reveal(path: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return spawn_reaped(opener_command("open").arg("-R").arg(path));

    #[cfg(target_os = "windows")]
    return tauri_plugin_opener::reveal_item_in_dir(shell_path(path)).map_err(|e| e.to_string());

    #[cfg(target_os = "linux")]
    {
        // Freedesktop's file-manager interface selects the exact file. If the
        // desktop has no implementation, opening the containing folder is still
        // a useful and portable fallback.
        if let Ok(uri) = tauri::Url::from_file_path(path) {
            let status = opener_command("dbus-send")
                .args([
                    "--session",
                    "--print-reply",
                    "--dest=org.freedesktop.FileManager1",
                    "/org/freedesktop/FileManager1",
                    "org.freedesktop.FileManager1.ShowItems",
                    &format!("array:string:{uri}"),
                    "string:",
                ])
                .status();
            if status.is_ok_and(|status| status.success()) {
                return Ok(());
            }
        }
        let parent = path
            .parent()
            .ok_or_else(|| "page source has no parent directory".to_string())?;
        spawn_reaped(opener_command("xdg-open").arg(parent))
    }
}

#[cfg(test)]
mod tests {
    /// The body of `fn name` in `source`, from its signature to the next
    /// top-level item. Test-only source slicing; O(source bytes).
    fn body<'a>(source: &'a str, name: &str) -> &'a str {
        let start = source
            .find(&format!("fn {name}("))
            .unwrap_or_else(|| panic!("fn {name} not found"));
        let rest = &source[start..];
        let end = rest.find("\n}\n").map_or(rest.len(), |end| end + 3);
        &rest[..end]
    }

    /// A started `explorer` says nothing about the file, and does not take the
    /// spelling `canonicalize` gives: Windows' shell is asked through the plugin.
    #[test]
    fn no_file_is_handed_to_explorer() {
        for source in [
            include_str!("shell_handoff.rs"),
            include_str!("commands.rs"),
        ] {
            assert!(!source.contains(concat!("\"explo", "rer\"")));
        }
    }

    /// Run on hosted Windows: a folder with a space and a letter outside ASCII.
    #[cfg(target_os = "windows")]
    #[test]
    fn the_windows_shell_gets_a_plain_path_and_reports_a_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let graph = dir.path().join("my gr\u{fc}aph");
        std::fs::create_dir(&graph).unwrap();
        let canonical = graph.canonicalize().unwrap();
        assert!(!super::shell_path(&canonical).starts_with(r"\\?\"));
        assert!(super::shell_open(&canonical.join("gone.md")).is_err());
        assert!(super::shell_reveal(&canonical.join("gone.md")).is_err());
    }

    /// I-16 (GH #447): "show the graph folder" names all five shipped targets.
    /// tauri-build defines `desktop` as "target_os is neither ios nor android"
    /// (tauri-build 2.6 `cfg_alias("desktop", !mobile)`), so Linux, Windows and
    /// macOS each need their own reveal arm, and iOS/Android must reach the
    /// `not(desktop)` refusal that the frontend's `canRevealInFileManager`
    /// hides. Dropping any arm, or the refusal, fails here.
    #[test]
    fn reveal_names_linux_windows_macos_and_refuses_ios_android() {
        let handoff = include_str!("shell_handoff.rs");
        let reveal = body(handoff, "shell_reveal");
        for os in ["linux", "windows", "macos"] {
            assert_eq!(
                reveal
                    .matches(&format!("#[cfg(target_os = \"{os}\")]"))
                    .count(),
                1,
                "I-16: shell_reveal needs exactly one {os} arm; exemplar shell_handoff.rs"
            );
        }
        let settings = include_str!("settings.rs");
        let command = body(settings, "reveal_known_graph");
        assert!(command.contains("#[cfg(desktop)]"));
        assert!(
            command.contains("#[cfg(not(desktop))]"),
            "I-16: iOS/Android must get reveal_known_graph's explicit refusal"
        );
    }
}

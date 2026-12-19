//! tine-files: the one safe file-write recipe (temp file, fsync, rename) and
//! directory durability, for graph files and Tine's private app data alike.
//! The caller owns the base-revision check (`PreparedWrite::publish_if` makes
//! it between the synced temp and the rename) and any lock.

use std::{borrow::Cow, path::Path};

#[cfg(test)]
#[path = "../../test-support/temp_dir.rs"]
mod test_support;

pub mod asset_watch;
pub mod atomic_file;
#[cfg(not(target_arch = "wasm32"))]
pub mod destination_alias;
pub mod directory_durability;
// The platform lock primitive refuses unnamed targets, and the wasm build of
// the store reaches this crate.
#[cfg(not(target_family = "wasm"))]
pub mod file_lock;
pub mod file_source;
pub mod no_replace;
pub mod path_identity;
pub mod platform_step;
pub mod regular_file;
pub mod root_binding;
pub mod stamp;
pub mod storage_diag;

/// A native suffix and its slash-separated spelling. Lexical only: no I/O
/// and no statement about whether the name is admitted for a read or write.
pub struct GraphPath<'a>(&'a Path);

impl<'a> GraphPath<'a> {
    /// Borrow the native suffix under `root`, or return `None` if it is
    /// outside the prefix. Cost is proportional to the path components.
    pub fn relative(root: &Path, native: &'a Path) -> Option<Self> {
        native.strip_prefix(root).ok().map(Self)
    }

    /// Use the native path itself when there is no relative spelling.
    pub fn relative_or_native(root: &Path, native: &'a Path) -> Self {
        Self::relative(root, native).unwrap_or(Self(native))
    }

    pub fn as_path(&self) -> &'a Path {
        self.0
    }

    pub fn to_str(&self) -> Option<Cow<'a, str>> {
        self.0.to_str().map(|text| Self::slash(Cow::Borrowed(text)))
    }

    pub fn to_string_lossy(&self) -> Cow<'a, str> {
        Self::slash(self.0.to_string_lossy())
    }

    fn slash(text: Cow<'a, str>) -> Cow<'a, str> {
        #[cfg(windows)]
        {
            Cow::Owned(text.replace('\\', "/"))
        }
        #[cfg(not(windows))]
        text
    }
}

#[cfg(test)]
mod graph_path_tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn relative_spelling_distinguishes_invalid_utf8_from_a_literal_backslash() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

        let root = Path::new("/graph");
        let literal = GraphPath::relative(root, Path::new(r"/graph/a\b")).unwrap();
        assert_eq!(literal.to_str().unwrap(), r"a\b");
        let invalid = Path::new(OsStr::from_bytes(b"/graph/a\\\xff"));
        let invalid = GraphPath::relative(root, invalid).unwrap();
        assert!(invalid.to_str().is_none());
        assert_eq!(invalid.to_string_lossy(), "a\\�");
        assert!(GraphPath::relative(root, Path::new("/graph-other/a")).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn native_windows_spellings_match_the_previous_conversion() {
        for (root, native, expected) in [
            (r"C:\graph", r"C:\graph\pages\a.md", Some("pages/a.md")),
            (r"C:\graph", r"C:/graph/pages\a.md", Some("pages/a.md")),
            (
                r"\\server\share\graph",
                r"\\server\share\graph\pages/a.md",
                Some("pages/a.md"),
            ),
            (
                r"\\?\C:\graph",
                r"\\?\C:\graph\pages\a.md",
                Some("pages/a.md"),
            ),
            (r"C:\graph", r"D:\graph\pages\a.md", None),
        ] {
            let (root, native) = (Path::new(root), Path::new(native));
            let before = native
                .strip_prefix(root)
                .ok()
                .map(|rel| rel.to_str().unwrap().replace('\\', "/"));
            let path = GraphPath::relative(root, native);
            assert_eq!(
                path.as_ref().and_then(GraphPath::to_str).as_deref(),
                expected
            );
            assert_eq!(path.map(|rel| rel.to_string_lossy().into_owned()), before);
        }
    }
}

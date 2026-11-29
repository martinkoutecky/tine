//! Where a new graph root may be created. The path resolution itself is
//! `tine_files::path_identity`.

use std::path::{Path, PathBuf};

/// Refuse Windows-created files in WSL1's backing rootfs: those writes bypass
/// Linux metadata and can corrupt it. Inspect the resolved parent too, so a
/// directory junction cannot bypass the refusal. Existing graphs stay openable.
pub(crate) fn new_graph_root(parent: &Path, name: &str) -> Result<PathBuf, crate::OpenError> {
    #[cfg(windows)]
    {
        use std::io;
        let resolved = tine_files::path_identity::canonical_existing_path(parent)
            .map_err(|error| crate::OpenError::Io(error.into()))?;
        if tine_base::graph_paths::is_windows_wsl_rootfs(&parent.to_string_lossy())
            || tine_base::graph_paths::is_windows_wsl_rootfs(&resolved.to_string_lossy())
        {
            return Err(crate::OpenError::CreateFailed {
                path: parent.to_path_buf(),
                cause: io::Error::new(io::ErrorKind::InvalidInput, "wsl-rootfs").into(),
            });
        }
    }
    Ok(parent.join(name))
}

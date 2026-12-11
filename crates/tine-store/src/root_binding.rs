//! The graph root's identity witness ([`RootBinding`], `tine_files`) as the
//! store and the app's repository-metadata writers use it.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use tine_files::root_binding::RootBinding;

/// Process-local directory witness for application writers of repository
/// metadata. Uses the same root identity and target-containment policy as graph
/// writes. Checks remain sequential: a check-to-syscall race is not eliminated.
pub struct BoundDirectory {
    root: PathBuf,
    binding: RootBinding,
}

impl BoundDirectory {
    /// Capture an existing directory without retaining a directory descriptor.
    pub fn new(root: &Path) -> io::Result<Self> {
        // Preserve an absolute caller spelling (libgit2 may use a non-verbatim
        // Windows path); the shared containment check canonicalizes both sides.
        let root = if root.is_absolute() {
            root.to_path_buf()
        } else {
            fs::canonicalize(root)?
        };
        let binding = RootBinding::new(&root);
        binding.check()?;
        Ok(Self { root, binding })
    }

    /// The absolute directory spelling used for its mutation targets.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Recheck the captured directory identity.
    pub fn check(&self) -> io::Result<()> {
        self.binding.check()
    }

    /// Recheck root identity and the target's lexical and resolved containment.
    pub fn check_path(&self, path: &Path) -> io::Result<()> {
        crate::model::checked_write_target(
            &self.root,
            path,
            "repository metadata",
            Some(&self.binding),
        )
        .map(drop)
    }
}

impl crate::Store {
    /// Check the directory witness taken at open before reusing a retiring
    /// Store at the same path. Graph writes also check the witness at their
    /// existing guarded boundaries. One metadata probe on Unix; one identity
    /// open/query on Windows. No persisted identity or new path is exposed.
    pub fn check_graph_root(&self) -> Result<(), tine_base::io_error::IoError> {
        self.graph.root_binding.check().map_err(Into::into)
    }
}

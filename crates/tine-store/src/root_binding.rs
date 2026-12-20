//! The graph root's identity witness ([`RootBinding`], `tine_files`) as the
//! store and the app's repository-metadata writers use it.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tine_files::root_binding::RootBinding;

/// Process-local directory witness for application writers of repository
/// metadata. Uses the same root identity and target-containment policy as graph
/// writes. Checks remain sequential: a check-to-syscall race is not eliminated.
pub struct BoundDirectory {
    root: PathBuf,
    binding: Arc<RootBinding>,
    label: &'static str,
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
        Ok(Self {
            root,
            binding: Arc::new(binding),
            label: "repository metadata",
        })
    }

    pub(crate) fn graph(root: PathBuf, binding: Arc<RootBinding>) -> Self {
        Self {
            root,
            binding,
            label: "graph root",
        }
    }

    /// An approved external assets folder, vouched for by the graph root's witness.
    pub(crate) fn assets(root: PathBuf, binding: Arc<RootBinding>) -> Self {
        Self {
            root,
            binding,
            label: "approved assets root",
        }
    }

    /// Bind the root identity witness for host physical writes.
    pub fn binding(&self) -> &RootBinding {
        &self.binding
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
        self.write_target(path).map(drop)
    }

    /// Recheck root identity and return a checked write target inside this bound directory.
    pub fn write_target(&self, path: &Path) -> io::Result<crate::model::WriteTarget> {
        crate::model::checked_write_target(&self.root, path, self.label, Some(&self.binding))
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

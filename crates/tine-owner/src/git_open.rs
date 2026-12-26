//! Opening the graph's repository: libgit2's process options, git's own
//! discovery of the repository and its work tree, and where the graph sits in
//! that work tree.

use std::path::Path;
use std::sync::Once;

use git2::{ErrorCode, Repository};
use libgit2_sys::init as libgit2_init;

/// Whether libgit2 checks that a repository belongs to this OS user (its
/// `safe.directory` rule, CVE-2022-24765), per shipped target: Linux, macOS,
/// Windows and iOS yes; Android no. Android shared storage answers `stat`
/// with the backing file's owner, never the app's uid (MediaProvider's FUSE
/// daemon, `pf_getattr`; CI `android-git-storage`), so the check refuses
/// every repository there. The check guards against a repository another
/// user planted; on Android any app with storage access can rewrite the
/// graph itself, which Tine's trust model leaves out of scope
/// (`specs/notes/2026-08-07-trust-model-and-threat-model-decision.md`).
pub(crate) const VERIFY_OWNER: bool = !cfg!(target_os = "android");

/// libgit2's process-wide options, set once before this process opens a
/// repository: fsync on (D-20261019-G8) and [`VERIFY_OWNER`]. Production
/// opens go through [`discover`].
pub fn configure_libgit2() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        libgit2_init();
        // SAFETY: process-global libgit2 options set once, before any
        // repository is opened; each takes one int argument.
        unsafe {
            libgit2_sys::git_libgit2_opts(
                libgit2_sys::GIT_OPT_ENABLE_FSYNC_GITDIR as std::os::raw::c_int,
                1 as std::os::raw::c_int,
            );
            libgit2_sys::git_libgit2_opts(
                libgit2_sys::GIT_OPT_SET_OWNER_VALIDATION as std::os::raw::c_int,
                VERIFY_OWNER as std::os::raw::c_int,
            );
        }
    });
}

#[cfg(test)]
thread_local! {
    pub(crate) static DISCOVERIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The repository holding `path`, found as git finds it, after
/// [`configure_libgit2`] (so no open depends on another having configured
/// libgit2 first: Android's owner check). The search goes upward from `path`
/// and keeps the `.git` file it went through, so the work tree of a separate
/// git directory (`git init --separate-git-dir`, which Logseq's version
/// control runs) is the folder holding that file, as `git rev-parse
/// --show-toplevel` says (GH #872). `Repository::discover` reopened the git
/// directory it found and answered that directory's parent instead.
/// A `.git` file at `path` naming no repository is an error, as in git
/// ("not a git repository"), never "no repository here".
pub fn discover(path: &Path) -> Result<Repository, git2::Error> {
    configure_libgit2();
    #[cfg(test)]
    DISCOVERIES.set(DISCOVERIES.get() + 1);
    let found = Repository::open_ext(
        path,
        git2::RepositoryOpenFlags::CROSS_FS,
        std::iter::empty::<&std::ffi::OsStr>(),
    );
    match found {
        Err(error) if error.code() == ErrorCode::NotFound => {
            let gitfile = path.join(".git");
            if std::fs::symlink_metadata(&gitfile).is_ok_and(|m| m.is_file()) {
                return Err(git2::Error::new(
                    ErrorCode::GenericError,
                    git2::ErrorClass::Repository,
                    format!(
                        "{} names a git directory that is not a git repository (missing or moved); repair or remove that file",
                        gitfile.display()
                    ),
                ));
            }
            Err(error)
        }
        other => other,
    }
}

/// The graph's folder, and which Git paths name a file of it.
pub struct GraphFolder {
    /// The disk's spelling, `/`-separated; "" is the work tree's top folder.
    pub name: String,
    /// `core.ignorecase`: names that differ in the case of ASCII letters are one.
    pub fold: bool,
}

fn join(folder: &str, rest: &str) -> String {
    match (folder, rest) {
        ("", only) | (only, "") => only.to_owned(),
        _ => format!("{folder}/{rest}"),
    }
}

impl GraphFolder {
    /// The page (graph-relative) a Git path is, if it lies in the graph.
    pub fn page_of<'a>(&self, path: &'a [u8]) -> Option<&'a [u8]> {
        let (name, n) = (self.name.as_bytes(), self.name.len());
        if n == 0 {
            return Some(path);
        }
        let (folder, page) = (path.get(..n)?, path.get(n..)?.strip_prefix(b"/")?);
        (folder == name || self.fold && folder.eq_ignore_ascii_case(name)).then_some(page)
    }

    /// `page` under the disk's spelling: for what the disk decides.
    pub fn on_disk(&self, page: &str) -> String {
        join(&self.name, page)
    }

    /// The path under which `tree` holds the file `path`: at each level the
    /// exact name first, else one Git takes for the same. A file it does not
    /// hold goes into the folders it does hold, then the name as given.
    pub fn path_in_tree(
        &self,
        repo: &Repository,
        tree: Option<&git2::Tree<'_>>,
        path: &str,
    ) -> Result<String, git2::Error> {
        let Some(tree) = tree.filter(|t| self.fold && t.get_path(Path::new(path)).is_err()) else {
            return Ok(path.to_owned());
        };
        let parts: Vec<&str> = path.split('/').collect();
        let (held, at) = held_in(repo, tree, &parts)?;
        Ok(join(&at, &parts[held..].join("/")))
    }
}

/// How many of `parts` `tree` holds at the most, and under which path.
fn held_in(
    repo: &Repository,
    tree: &git2::Tree<'_>,
    parts: &[&str],
) -> Result<(usize, String), git2::Error> {
    let mut best = (0, String::new());
    let Some((part, rest)) = parts.split_first() else {
        return Ok(best);
    };
    let same = |name: &[u8]| name.eq_ignore_ascii_case(part.as_bytes());
    let mut entries: Vec<_> = tree.iter().filter(|e| same(e.name_bytes())).collect();
    entries.sort_by_key(|e| e.name_bytes() != part.as_bytes());
    for entry in entries {
        let below = match entry.kind() {
            _ if rest.is_empty() => (0, String::new()),
            Some(git2::ObjectType::Tree) => held_in(repo, &repo.find_tree(entry.id())?, rest)?,
            _ => continue,
        };
        if below.0 + 1 > best.0 {
            let name = String::from_utf8_lossy(entry.name_bytes());
            best = (below.0 + 1, join(&name, &below.1));
        }
    }
    Ok(best)
}

/// The graph's folder in the work tree: the one answer to "is the graph inside
/// this repository's work tree", compared canonically. The work tree is git's
/// ([`discover`]).
pub fn graph_folder(repo: &Repository, graph_root: &Path) -> Result<GraphFolder, String> {
    let workdir = repo.workdir().ok_or("the graph's repository is bare")?;
    let root = std::fs::canonicalize(graph_root).map_err(|e| e.to_string())?;
    let workdir = std::fs::canonicalize(workdir).map_err(|e| e.to_string())?;
    let disk = root.strip_prefix(&workdir).map_err(|_| {
        format!(
            "the graph is not inside its repository's work tree ({})",
            workdir.display()
        )
    })?;
    let name = disk.to_string_lossy().replace('\\', "/");
    let ignorecase = |c: git2::Config| c.get_bool("core.ignorecase").unwrap_or(false);
    let fold = repo.config().is_ok_and(ignorecase);
    Ok(GraphFolder { name, fold })
}

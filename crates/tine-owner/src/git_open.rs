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

/// The graph's folder as Git paths name it; nothing else joins or strips it.
/// Under `core.ignorecase` an index or a tree may hold it in other spellings
/// (`Notes`, `notes`), some pages in each, so each is asked page by page.
pub struct GraphFolder {
    /// The disk's spelling, `/`-separated; "" is the work tree's top folder.
    pub name: String,
    fold: bool,
}

pub(crate) fn join(folder: &str, rest: &str) -> String {
    if folder.is_empty() {
        rest.to_owned()
    } else {
        format!("{folder}/{rest}")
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

    /// The folder's spellings in `index`, the disk's first.
    pub fn in_index(&self, index: &git2::Index) -> Vec<String> {
        if !self.fold {
            return vec![self.name.clone()];
        }
        let mut found: Vec<String> = Vec::new();
        for entry in index.iter().filter(|e| self.page_of(&e.path).is_some()) {
            let folder = &entry.path[..self.name.len()];
            if !found.iter().any(|s| s.as_bytes() == folder) {
                found.push(String::from_utf8_lossy(folder).into_owned());
            }
        }
        found.sort_by_key(|s| *s != self.name);
        found
    }

    /// The folder's spellings in `tree`, the disk's first.
    pub fn in_tree(
        &self,
        repo: &Repository,
        tree: Option<&git2::Tree<'_>>,
    ) -> Result<Vec<String>, git2::Error> {
        if !self.fold {
            return Ok(vec![self.name.clone()]);
        }
        let parts: Vec<&str> = self.name.split('/').collect();
        let mut found = Vec::new();
        if let Some(tree) = tree {
            spellings_below(repo, tree, &parts, "", &mut found)?;
        }
        found.sort_by_key(|s| *s != self.name);
        Ok(found)
    }

    /// Every path under which `index` holds `page` (`spellings` are its
    /// [`Self::in_index`]), the disk's first; for a page it lacks, the one
    /// path it goes to.
    pub fn paths_in_index(
        &self,
        index: &git2::Index,
        spellings: &[String],
        page: &str,
    ) -> Vec<String> {
        let mut paths: Vec<String> = spellings
            .iter()
            .map(|s| join(s, page))
            .filter(|p| index.get_path(Path::new(p), 0).is_some())
            .collect();
        if paths.is_empty() {
            paths.push(join(spellings.first().unwrap_or(&self.name), page));
        }
        paths
    }

    /// The path under which a commit's `tree` holds `page`, or would get it:
    /// the disk's spelling first.
    pub fn path_in_tree(
        &self,
        repo: &Repository,
        tree: Option<&git2::Tree<'_>>,
        page: &str,
    ) -> Result<String, git2::Error> {
        let disk = self.on_disk(page);
        // Any error but "not there" is left for the caller's read to report.
        let held = |p: &str| {
            tree.is_some_and(|t| {
                !matches!(t.get_path(Path::new(p)), Err(e) if e.code() == ErrorCode::NotFound)
            })
        };
        if !self.fold || held(&disk) {
            return Ok(disk);
        }
        let spellings = self.in_tree(repo, tree)?;
        let found = spellings.iter().map(|s| join(s, page)).find(|p| held(p));
        Ok(found
            .or_else(|| spellings.first().map(|s| join(s, page)))
            .unwrap_or(disk))
    }
}

fn spellings_below(
    repo: &Repository,
    tree: &git2::Tree<'_>,
    parts: &[&str],
    at: &str,
    found: &mut Vec<String>,
) -> Result<(), git2::Error> {
    let Some((part, rest)) = parts.split_first() else {
        found.push(at.to_owned());
        return Ok(());
    };
    for entry in tree.iter() {
        let name = entry.name_bytes();
        if entry.kind() != Some(git2::ObjectType::Tree)
            || !name.eq_ignore_ascii_case(part.as_bytes())
        {
            continue;
        }
        let path = join(at, &String::from_utf8_lossy(name));
        if rest.is_empty() {
            found.push(path);
        } else {
            spellings_below(repo, &repo.find_tree(entry.id())?, rest, &path, found)?;
        }
    }
    Ok(())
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
    let fold = !name.is_empty() && repo.config().is_ok_and(ignorecase);
    Ok(GraphFolder { name, fold })
}

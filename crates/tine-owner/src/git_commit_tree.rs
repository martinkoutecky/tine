//! The tree of an autocommit: chosen changes of a diff applied to a tree.

use git2::build::TreeUpdateBuilder;
use git2::Oid;

use crate::git_run::Repo;

/// `tree` with those of `diff`'s changes that `take` wants (of the path, and
/// whether it is gone), each file under the path `diff` names it.
pub(super) fn with_changes(
    repo: &Repo,
    tree: Option<&git2::Tree<'_>>,
    diff: &git2::Diff<'_>,
    take: impl Fn(&[u8], bool) -> bool,
) -> Result<Oid, git2::Error> {
    let (mut gone, mut set) = (TreeUpdateBuilder::new(), TreeUpdateBuilder::new());
    for delta in diff.deltas() {
        let file = delta.new_file();
        let Some(path) = file.path_bytes() else {
            continue;
        };
        let removed = delta.status() == git2::Delta::Deleted;
        if !take(path, removed) {
            continue;
        }
        if removed {
            gone.remove(path);
        } else {
            set.upsert(path, file.id(), file.mode());
        }
    }
    // Removals first: a file may have become a folder, or the reverse.
    repo.guard.check_git(&repo.repo, &repo.branch)?;
    let tree = match tree {
        Some(tree) => tree.clone(),
        None => repo.repo.find_tree(repo.repo.treebuilder(None)?.write()?)?,
    };
    let left = repo
        .repo
        .find_tree(gone.create_updated(&repo.repo, &tree)?)?;
    set.create_updated(&repo.repo, &left)
}

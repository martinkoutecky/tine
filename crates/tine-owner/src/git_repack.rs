//! Incremental maintenance of the Git worker's loose objects.

use std::path::Path;

#[cfg(any(test, feature = "test-hooks"))]
use super::{open_checked, GitEnvironment};
use crate::git_open::configure_libgit2;
use crate::git_run::{GitMutationGuard, Repo};

use super::pack_index::{idx_oids, loose_objects};

/// Pack the loose objects into one new pack, then delete only the loose
/// objects that pack holds (git's `repack -d` without `-a`, then
/// `prune-packed`). Existing packs are never rewritten, so a repack costs
/// what was added since the last one, not the history (review N1).
/// Unreachable loose objects are packed too, not dropped. Returns how many
/// were deleted; `Ok(None)` when skipped (a `git gc` is running, or the
/// repository is not SHA-1).
#[cfg(any(test, feature = "test-hooks"))]
pub fn repack(
    repo: &git2::Repository,
    git: &'static GitEnvironment,
) -> Result<Option<usize>, String> {
    let checked = open_checked(repo.workdir().unwrap(), git).map_err(|e| e.message())?;
    repack_guarded(&checked)
}

pub(super) fn repack_guarded(checked: &Repo) -> Result<Option<usize>, String> {
    let repo = &checked.repo;
    let guard = &checked.guard;
    let gitdir = repo.path();
    if gitdir.join("gc.pid").exists() {
        return Ok(None);
    }
    if repo
        .config()
        .ok()
        .and_then(|c| c.get_string("extensions.objectformat").ok())
        .is_some_and(|f| !f.eq_ignore_ascii_case("sha1"))
    {
        return Ok(None);
    }
    let objects = gitdir.join("objects");
    let pack_dir = objects.join("pack");
    #[cfg(test)]
    repack_test_hook::at("pack-create");
    guard.check_path(&pack_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&pack_dir).map_err(|e| e.to_string())?;
    let loose = loose_objects(&objects);
    if loose.is_empty() {
        return Ok(Some(0));
    }
    // libgit2 1.9.7's indexer fsyncs both files on their writable creation
    // handles, unmaps/closes the pack, then renames it into place. Enable
    // that guarantee here too, including for callers outside open_repo_at.
    configure_libgit2();
    let mut builder = repo.packbuilder().map_err(|e| e.to_string())?;
    for oid in &loose {
        builder
            .insert_object(*oid, None)
            .map_err(|e| e.to_string())?;
    }
    #[cfg(test)]
    repack_test_hook::at("pack-write");
    guard.check_path(&pack_dir).map_err(|e| e.to_string())?;
    builder.write(&pack_dir, 0o444).map_err(|e| e.to_string())?;
    let name = builder
        .name()
        .map_err(|e| e.to_string())?
        .ok_or("the pack has no name")?
        .to_string();
    let idx = pack_dir.join(format!("pack-{name}.idx"));
    // Do not reopen the final read-only files for sync_all: on Windows
    // FlushFileBuffers requires GENERIC_WRITE and fails with Access denied.
    // builder.write already made their contents durable before publishing.
    #[cfg(test)]
    repack_test_hook::at("pack-sync");
    sync_dir(&pack_dir, guard)?;
    let packed = idx_oids(&std::fs::read(&idx).map_err(|e| e.to_string())?)?;
    let mut removed = 0;
    for oid in loose.iter().filter(|oid| packed.contains(oid.as_bytes())) {
        let hex = oid.to_string();
        let file = objects.join(&hex[..2]).join(&hex[2..]);
        #[cfg(test)]
        repack_test_hook::at("object-unlink");
        if remove_object(&file, guard).is_ok() {
            removed += 1;
        }
    }
    for byte in 0..=255u8 {
        let dir = objects.join(format!("{byte:02x}"));
        #[cfg(test)]
        repack_test_hook::at("fanout-remove");
        guard.check_path(&dir).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_dir(dir);
    }
    Ok(Some(removed))
}

#[cfg(test)]
#[path = "git_repack_hook_tests.rs"]
pub(super) mod repack_test_hook;

/// Delete a loose object file. git writes them read-only, which on Windows
/// refuses the unlink until the attribute is cleared (as git-for-windows
/// does).
fn remove_object(file: &Path, guard: &GitMutationGuard) -> std::io::Result<()> {
    guard.check_path(file)?;
    #[cfg(windows)]
    {
        let mut permissions = std::fs::metadata(file)?.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        guard.check_path(file)?;
        std::fs::set_permissions(file, permissions)?;
    }
    guard.check_path(file)?;
    std::fs::remove_file(file)
}

fn sync_dir(dir: &Path, guard: &GitMutationGuard) -> Result<(), String> {
    guard.check_path(dir).map_err(|e| e.to_string())?;
    tine_files::directory_durability::sync_directory_entry(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))
}

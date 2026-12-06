use git2::{Repository, Signature};
use std::fs;
use std::path::{Path, PathBuf};

pub(super) struct Fixture {
    pub(super) _dir: tempfile::TempDir,
    pub(super) work: PathBuf,
    pub(super) repo: Repository,
}

/// A repository at `work` holding `files`, all committed by the user.
pub(super) fn fixture(files: &[(&str, &str)]) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    fs::create_dir_all(&work).unwrap();
    let repo = Repository::init(&work).unwrap();
    {
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Martin").unwrap();
        config.set_str("user.email", "martin@example.org").unwrap();
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        config.set_bool("core.precomposeunicode", true).unwrap();
    }
    for (path, text) in files {
        write(&work, path, text);
    }
    let mut index = repo.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let me = Signature::now("Martin", "martin@example.org").unwrap();
    repo.commit(Some("HEAD"), &me, &me, "initial", &tree, &[])
        .unwrap();
    drop(tree);
    Fixture {
        _dir: dir,
        work,
        repo,
    }
}

pub(super) fn write(work: &Path, path: &str, text: &str) {
    let full = work.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, text).unwrap();
}

pub(super) fn head(repo: &Repository) -> git2::Commit<'_> {
    repo.head().unwrap().peel_to_commit().unwrap()
}

pub(super) fn at_head(repo: &Repository, path: &str) -> Option<String> {
    let entry = head(repo).tree().unwrap().get_path(Path::new(path)).ok()?;
    let blob = repo.find_blob(entry.id()).ok()?;
    Some(String::from_utf8(blob.content().to_vec()).unwrap())
}

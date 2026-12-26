//! User-requested repository setup; automatic commits/sync remain off.
use crate::git_autocommit::{self as autocommit, GitEnvironment};
use crate::git_ignore_setup::prepare_git_ignore;
use crate::git_status::report_setup;
use crate::git_sync::{self, credentials::Tokens};
use crate::register::GraphKey;
use crate::{git_open, git_run};
use std::path::Path;
use std::sync::{atomic::AtomicBool, Arc};

/// A new repository holding the graph, with Tine's ignore lines and its
/// first commit; `data` is the app-data folder that remembers the ignore setup.
pub fn init_graph(
    store: &tine_store::Store,
    root: &Path,
    graph: &GraphKey,
    data: &Path,
    git: &'static GitEnvironment,
) -> Result<(), String> {
    git_run::serialized(|| {
        store.check_graph_root().map_err(|e| format!("{e:?}"))?;
        let directory =
            tine_store::root_binding::BoundDirectory::new(root).map_err(|e| e.to_string())?;
        directory
            .check_path(&root.join(".git"))
            .map_err(|e| e.to_string())?;
        git_open::configure_libgit2();
        match git_open::discover(root) {
            Ok(_) => return Err("This graph is already in a git repository.".into()),
            Err(e) if e.code() == git2::ErrorCode::NotFound => {}
            Err(e) => return Err(e.message().into()),
        }
        match std::fs::symlink_metadata(root.join(".git")) {
            Ok(_) => return Err("The graph already contains a .git entry. Move or repair it before creating a repository.".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
            Err(e) => return Err(e.to_string()),
        }
        let mut options = git2::RepositoryInitOptions::new();
        options
            .initial_head("main")
            .external_template(false)
            .no_reinit(true);
        let repo =
            git2::Repository::init_opts(root, &options).map_err(|e| e.message().to_owned())?;
        let metadata = tine_store::root_binding::BoundDirectory::new(repo.path())
            .map_err(|e| e.to_string())?;
        for file in ["config", "config.lock"] {
            metadata
                .check_path(&repo.path().join(file))
                .map_err(|e| e.to_string())?;
        }
        let mut config = repo
            .config()
            .and_then(|config| config.open_level(git2::ConfigLevel::Local))
            .map_err(|e| e.message().to_owned())?;
        config
            .set_bool("core.autocrlf", false)
            .map_err(|e| e.message().to_owned())?;
        config
            .set_bool("core.precomposeunicode", true)
            .map_err(|e| e.message().to_owned())?;
        // The same Store revision check, atomic write and staging exclusions
        // used when autocommit is enabled. No page bytes are written here.
        let setup = prepare_git_ignore(store, root, graph, Some(data), git);
        if let Err((_, message)) = &setup {
            return Err(message.clone());
        }
        autocommit::report_ignore_setup(root, setup, git);
        autocommit::commit_locked(root, autocommit::INITIAL_MESSAGE, git)
            .map_err(|e| e.message())?;
        Ok(())
    })
}

pub(crate) fn configure_remote(
    root: &Path,
    url: &str,
    git: &'static GitEnvironment,
) -> Result<(), String> {
    git_sync::configure_initial_remote(root, url, git).map_err(|why| match why {
        git_sync::Outcome::Refused(message) => message,
        _ => "Couldn't configure the initial remote.".into(),
    })
}

/// Configure the first commit's remote (an empty `url` keeps the graph
/// local), then publish that commit with the tokens kept in `data`.
pub fn finish_setup(
    root: &Path,
    url: &str,
    data: Option<&Path>,
    git: &'static GitEnvironment,
) -> Result<(), String> {
    configure_remote(root, url, git)?;
    if url.trim().is_empty() {
        return Ok(());
    }
    let data = data.ok_or("Tine has no app data folder")?;
    let op = git_sync::Operation::new(
        Arc::new(Tokens::new(data)),
        Arc::new(AtomicBool::new(false)),
        &git_sync::TransportOptions::default(),
        git,
    )
    .map_err(|_| "Couldn't start git transport.")?;
    report_setup(root, op.push_initial(root));
    Ok(())
}

#[cfg(test)]
#[path = "git_setup_tests.rs"]
pub(crate) mod tests;

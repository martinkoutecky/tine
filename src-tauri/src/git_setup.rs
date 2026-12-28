//! User-requested repository setup; automatic commits/sync remain off.
//! The decisions are [`tine_owner::git_setup`]'s; here the commands.
use crate::owner::GIT;
use std::path::Path;
use std::sync::{atomic::AtomicBool, Arc};
use tine_owner::git_autocommit as autocommit;
use tine_owner::git_status::GitStatus;
use tine_owner::git_sync;
use tine_owner::register::Folder;

#[cfg_attr(test, derive(ts_rs::TS))]
#[derive(serde::Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(crate) enum CloneResult {
    Cloned { root: String },
    AuthRequired,
}

fn outcome(result: git_sync::Outcome) -> Result<bool, String> {
    match result {
        git_sync::Outcome::UpToDate => Ok(true),
        git_sync::Outcome::AuthRequired => Ok(false),
        git_sync::Outcome::Refused(message) | git_sync::Outcome::Network(message) => Err(message),
        _ => Err("Git setup could not finish. Try again.".into()),
    }
}

/// No graph binding is needed: this token goes through sync's private store.
#[tine_interface::command]
pub(crate) async fn git_setup_sign_in(
    url: String,
    username: String,
    token: String,
    app: tauri::AppHandle,
) -> Result<(), String> {
    crate::state::off_ui(move || {
        git_sync::clone::repository_name(&url)
            .map_err(|_| "Enter an HTTPS repository URL.".to_owned())?;
        let origin = git_sync::https_origin(&url).ok_or("Enter an HTTPS repository URL.")?;
        let data = crate::graph::checkpoint_app_data(&app).ok_or("Tine has no app data folder")?;
        git_sync::credentials::Tokens::new(data).sign_in(&origin, &username, &token)
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn git_clone_graph(
    dir: String,
    url: String,
    app: tauri::AppHandle,
) -> Result<CloneResult, String> {
    crate::state::off_ui(move || {
        let name = git_sync::clone::repository_name(&url).map_err(|e| match e {
            git_sync::Outcome::Refused(m) => m,
            _ => "Enter an HTTPS repository URL.".into(),
        })?;
        let parent = Path::new(&dir)
            .canonicalize()
            .map_err(|_| "Choose an existing parent folder.")?;
        let root = parent.join(name);
        let data = crate::graph::checkpoint_app_data(&app).ok_or("Tine has no app data folder")?;
        let operation = git_sync::Operation::new(
            Arc::new(git_sync::credentials::Tokens::new(data)),
            Arc::new(AtomicBool::new(false)),
            &git_sync::TransportOptions::default(),
            &GIT,
        )
        .map_err(|_| "Couldn't start git transport.")?;
        if !outcome(operation.clone_graph(&url, &root))? {
            return Ok(CloneResult::AuthRequired);
        }
        // A remembered policy for a folder previously removed must not enable
        // background writes in a newly cloned graph.
        let folder = Folder::read(&root);
        crate::settings::update_settings(&app, |json| {
            let (graph, _) = folder.graph(json);
            autocommit::settings_into_json(json, &graph, autocommit::GitSettings::default())
        })?;
        Ok(CloneResult::Cloned {
            root: root.display().to_string(),
        })
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn git_init_graph(
    remote_url: Option<String>,
    app: tauri::AppHandle,
    state: crate::state::GraphContext<'_>,
) -> Result<GitStatus, String> {
    let slot = crate::state::slot_for_context(&state)?;
    crate::state::off_ui(move || {
        let data = crate::graph::checkpoint_app_data(&app).ok_or("Tine has no app data folder")?;
        let remote_url = remote_url.filter(|url| !url.trim().is_empty());
        if let Some(url) = &remote_url {
            git_sync::clone::repository_name(url)
                .map_err(|_| "Enter an HTTPS repository URL without credentials.")?;
        }
        crate::git_settings::set_autocommit(
            &app,
            &slot,
            autocommit::Policy::Off,
            autocommit::DEFAULT_INTERVAL_MINUTES,
        )?;
        tine_owner::git_setup::init_graph(&slot.store, &slot.root_key, &slot.key, &data, &GIT)?;
        if let Some(url) = remote_url {
            finish_setup(&app, &slot, &url)?;
        }
        Ok(crate::git_settings::autocommit_status(&app, &slot))
    })
    .await
}

fn finish_setup(
    app: &tauri::AppHandle,
    slot: &crate::state::GraphSlot,
    url: &str,
) -> Result<(), String> {
    slot.store
        .check_graph_root()
        .map_err(|e| format!("{e:?}"))?;
    let data = crate::graph::checkpoint_app_data(app);
    tine_owner::git_setup::finish_setup(&slot.root_key, url, data.as_deref(), &GIT)
}

#[tine_interface::command]
pub(crate) async fn git_finish_setup(
    remote_url: String,
    app: tauri::AppHandle,
    state: crate::state::GraphContext<'_>,
) -> Result<GitStatus, String> {
    let slot = crate::state::slot_for_context(&state)?;
    crate::state::off_ui(move || {
        if !git_sync::initial_push_pending(&slot.root_key, &GIT) {
            return Err("No first commit is awaiting repository setup.".into());
        }
        if !remote_url.trim().is_empty() {
            git_sync::clone::repository_name(&remote_url)
                .map_err(|_| "Enter an HTTPS repository URL without credentials.")?;
        }
        finish_setup(&app, &slot, &remote_url)?;
        Ok(crate::git_settings::autocommit_status(&app, &slot))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, to_value};
    use tine_owner::{git_stale_lock::StaleLock, git_worker_sync::SyncStatus};

    #[test]
    fn git_command_results_follow_serde_wire_shapes() {
        let root = tempfile::tempdir().unwrap();
        let status = tine_owner::git_status::git_status(root.path(), Default::default(), &GIT);
        let status = to_value(status).unwrap();
        assert_eq!(status["available"], json!(true));
        assert_eq!(status["branch"], json!(null));
        assert!(status.as_object().unwrap().contains_key("branch"));
        let sync = status["last"]["sync"].as_object().unwrap();
        assert_eq!(sync.get("line_endings"), Some(&json!(null)));
        assert!(!sync.contains_key("stale_lock"));

        let lock = json!({"path": ".git/index.lock", "modified": 123, "token": "lock"});
        let notice = SyncStatus {
            stale_lock: Some(StaleLock {
                path: ".git/index.lock".into(),
                modified: 123,
                token: "lock".into(),
            }),
            ..Default::default()
        };
        assert_eq!(to_value(Some(notice)).unwrap()["stale_lock"], lock);
        assert_eq!(to_value(None::<SyncStatus>).unwrap(), json!(null));
        assert_eq!(
            to_value(CloneResult::AuthRequired).unwrap(),
            json!({"kind": "auth-required"})
        );
        assert_eq!(
            to_value(CloneResult::Cloned {
                root: "/fixture".into()
            })
            .unwrap(),
            json!({"kind": "cloned", "root": "/fixture"}),
        );
    }
}

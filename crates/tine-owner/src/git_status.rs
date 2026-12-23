//! Shared Settings status and the explicit repository-setup result.
use crate::git_autocommit::{
    last_attempt, record_setup, repository_status, GitEnvironment, GitSettings, Policy,
};
use crate::git_sync::{self, credentials::Tokens};
use crate::git_sync_cycle;
use crate::git_worker_sync::{LineEndingsProbe, SyncStatus};
use serde::Serialize;
use std::path::Path;

/// What Settings → Graph → Git shows.
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GitStatus {
    /// Git features exist here: always in the app (all five targets, slice 3);
    /// the browser mock and a published graph send `false`.
    #[cfg_attr(feature = "ts", ts(type = "true"))]
    pub available: bool,
    /// The graph is inside a git work tree.
    pub repository: bool,
    pub branch: Option<String>,
    /// Why autocommit cannot run, when it cannot (`code`, message).
    pub unusable: Option<(String, String)>,
    pub policy: Policy,
    pub interval_minutes: u32,
    pub last: LastAttempt,
    /// The tracked remote (read from the repository config), when sync can
    /// run here.
    pub remote: Option<git_sync::Remote>,
    /// Why the sync options are refused (`code`, message), when they are.
    pub sync_unusable: Option<(String, String)>,
    pub line_endings: Option<LineEndingsProbe>,
    /// The username this device signed in with for the remote's host.
    pub signed_in: Option<String>,
    pub setup_pending: bool,
}

/// What Settings shows about the last attempt.
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct LastAttempt {
    /// One `.gitignore` setup event, retained for this worker's lifetime so
    /// Settings can disclose the changed file even when opened after the
    /// initial bind: the file, the lines added (or attempted, on failure).
    pub gitignore_added: Option<String>,
    pub gitignore_lines: Vec<String>,
    pub gitignore_failed: bool,
    /// Maintenance waits for retry; this is separate from a commit refusal.
    pub repack_deferred: bool,
    /// Unix seconds of the last autocommit this process made.
    pub committed_at: Option<i64>,
    pub commit: Option<String>,
    /// The last refusal (`Unusable::code`) and its message.
    pub refused: Option<(String, String)>,
    /// A lock stayed held through several cycles: probably
    /// left by a crash. Settings names it.
    pub stale_lock: Option<String>,
    /// The held `index.lock` looks stale ([`super::git_stale_lock`]): Settings
    /// and the app's notice offer to remove it. Tine never removes it unasked.
    pub stale_lock_offer: Option<super::git_stale_lock::StaleLock>,
    pub sync: SyncStatus,
}

/// The status with the username `tokens` keep for the remote's host.
pub fn status(
    root: &Path,
    settings: GitSettings,
    tokens: Option<&Tokens>,
    git: &'static GitEnvironment,
) -> GitStatus {
    let mut status = git_status(root, settings, git);
    let origin = status.remote.as_ref().and_then(|r| r.https_origin.clone());
    status.signed_in = origin.and_then(|o| tokens?.signed_in(&o));
    status
}

pub fn git_status(root: &Path, settings: GitSettings, git: &'static GitEnvironment) -> GitStatus {
    let (repository, branch, unusable) = repository_status(root, git);
    let (remote, sync_unusable) = match (&unusable, repository) {
        (Some(why), _) => (None, Some(why.clone())),
        (None, false) => (None, None),
        (None, true) => match git_sync::remote(root, git) {
            Ok(remote) => (Some(remote), None),
            Err(git_sync::Outcome::Refused(why)) => (None, Some(("refused".into(), why))),
            Err(git_sync::Outcome::SshAddress) => {
                (None, Some(("ssh-address".into(), String::new())))
            }
            Err(other) => (None, Some(("refused".into(), format!("{other:?}")))),
        },
    };
    let line_endings = sync_unusable
        .as_ref()
        .filter(|(code, why)| code == "conversion" || why.contains("conversion"))
        .map(|_| git_sync::line_endings::probe(root, git));
    GitStatus {
        available: true,
        repository,
        branch,
        unusable,
        policy: settings.policy,
        interval_minutes: (settings.interval.as_secs() / 60) as u32,
        last: last_attempt(root),
        remote,
        sync_unusable,
        line_endings,
        signed_in: None,
        setup_pending: git_sync::initial_push_pending(root, git),
    }
}

pub(crate) fn report_setup(root: &Path, result: git_sync::Outcome) {
    record_setup(root, || git_sync_cycle::network_outcome(result));
}

/// The sync problem the app shows outside Settings for `policy`: only one
/// that persists, and only while a sync option is chosen. Reads the worker's
/// state, never the repository, so every window may poll it. A stale
/// `index.lock` Tine offers to remove (row `stale-lock`) shows under every
/// committing policy, since commits wait on it too, and before any sync row
/// (a `busy` row has the same cause).
pub fn notice_for(policy: Policy, root: &Path) -> Option<SyncStatus> {
    let last = last_attempt(root);
    if policy.commits() {
        if let Some(offer) = last.stale_lock_offer {
            return Some(SyncStatus {
                code: Some("stale-lock".into()),
                message: None,
                path: Some(offer.path.clone()),
                persistent: true,
                line_endings: None,
                stale_lock: Some(offer),
                ..last.sync
            });
        }
    }
    if !policy.syncs() {
        return None;
    }
    Some(last.sync).filter(|s| s.persistent)
}

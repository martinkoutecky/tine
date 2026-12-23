//! Sync transport (ADR 0078 §5), on all five shipped targets. Call only on the graph's dedicated
//! blocking git thread. This layer never applies a pull or changes graph files.
//! The apply lane can hold git_run::serialized across fetch/apply/push and
//! use the `_locked` entry points. Public entry points take that lock themselves.
//!
//! Tokens come from [`credentials`] (one small module, so a keychain could
//! replace its file). Providers receive the original HTTPS repository URL only
//! after a 401. Tokens never enter repository config or libgit2 callbacks.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use git2::{AutotagOption, FetchOptions, FetchPrune, Oid, PushOptions, RemoteCallbacks};

use crate::git_autocommit::{check_config, GitEnvironment, INITIAL_MESSAGE, SAMPLE_PATHS};
use crate::git_run::{attribute_files_apply, checkout_conversion, open_repo_at, Repo, RUN_LOCK};

use crate::git_worker_sync::Credentials;

pub mod clone;
pub mod credentials;
mod http;
pub mod line_endings;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Fetched objects and this remote-tracking tip are durable. Ahead/behind
    /// compare the captured local tip to upstream. The apply lane must recheck
    /// `head` before writing, since fetch has not advanced the local branch.
    Fetched {
        head: Oid,
        upstream: Oid,
        tracking_ref: String,
        ahead: usize,
        behind: usize,
    },
    /// Fetch: identical tips. Push: the remote accepted the current local tip.
    UpToDate,
    Diverged,
    AuthRequired,
    /// The stored address is an SSH one; Tine syncs over HTTPS.
    SshAddress,
    Network(String),
    Refused(String),
    /// Retryable lock contention, following autocommit's busy convention.
    Busy,
    /// An interrupted push may already have reached the server. Fetch again
    /// before retrying; libgit2 pack construction itself is not cancellable.
    Cancelled,
}

pub struct TransportOptions {
    pub connect_timeout: Duration,
    pub read_timeout: Duration,
    pub request_timeout: Duration,
    pub max_request_body: usize,
    #[cfg(test)]
    pub(super) test_root_pem: Option<Vec<u8>>,
}

impl Default for TransportOptions {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(15),
            read_timeout: Duration::from_secs(60),
            request_timeout: Duration::from_secs(300),
            max_request_body: 1 << 30,
            #[cfg(test)]
            test_root_pem: None,
        }
    }
}

/// Per-operation handle. Construct a fresh one for each fetch or push. It owns
/// the cancellation flag and transient credential/session state, never storage.
pub struct Operation {
    session: Arc<http::Session>,
    git: &'static GitEnvironment,
}

impl Operation {
    pub fn new(
        credentials: Arc<dyn Credentials>,
        cancel: Arc<AtomicBool>,
        options: &TransportOptions,
        git: &'static GitEnvironment,
    ) -> Result<Self, Outcome> {
        Ok(Self {
            session: http::Session::new(credentials, cancel, options)?,
            git,
        })
    }

    pub fn fetch(self, root: &Path) -> Outcome {
        let _run = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        self.fetch_locked(root)
    }

    pub fn push_upstream(self, root: &Path) -> Outcome {
        let _run = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        self.push_upstream_locked(root)
    }

    /// Explicit setup only: admit an empty remote (or our exact first commit
    /// after an interrupted push), then use the ordinary non-forcing push.
    pub fn push_initial(self, root: &Path) -> Outcome {
        let _run = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let git = self.git;
        let mut first_tip = None;
        let admitted = self.execute(|| {
            let repo = checked(root, self.git)?;
            let target = Target::read(&repo)?;
            let head = repo.tip().map_err(|e| refused(&e.message))?.ok_or_else(|| refused("Make the first commit before publishing."))?;
            if head.parent_count() != 0 || head.message_bytes() != INITIAL_MESSAGE.as_bytes() {
                return Err(refused("Repository setup can publish only Tine's first graph commit."));
            }
            let mut remote = remote_at(&repo.repo, None, &target.push_url).map_err(git_error)?;
            let connection = remote.connect_auth(git2::Direction::Push, Some(self.callbacks()), None)
                .map_err(|e| self.session.outcome(e))?;
            for entry in connection.list().map_err(git_error)? {
                if entry.oid().is_zero() { continue; }
                if entry.oid() != head.id() || (entry.name() != "HEAD" && entry.name() != target.merge) {
                    return Err(refused("The remote repository is not empty. Use an empty remote for repository setup; your local graph and first commit are safe."));
                }
            }
            first_tip = Some(head.id());
            Ok(Outcome::UpToDate)
        });
        if admitted != Outcome::UpToDate {
            return admitted;
        }
        let pushed = self.push_upstream_expected(root, first_tip);
        if pushed != Outcome::UpToDate {
            return pushed;
        }
        // Anonymous push intentionally writes no tracking ref. Publish the
        // accepted first tip once, so the next normal fetch/sync starts ready.
        match (|| {
            let repo = checked(root, git)?;
            let target = Target::read(&repo)?;
            target.check_ref(&repo)?;
            let head = repo
                .tip()
                .map_err(|e| refused(&e.message))?
                .ok_or_else(|| refused("The branch changed during setup."))?;
            if Some(head.id()) != first_tip {
                return Err(Outcome::Busy);
            }
            match repo.repo.find_reference(&target.tracking) {
                Ok(reference) if reference.target() == Some(head.id()) => return Ok(()),
                Ok(_) => return Err(Outcome::Busy),
                Err(e) if e.code() == git2::ErrorCode::NotFound => {}
                Err(e) => return Err(git_error(e)),
            }
            repo.repo
                .reference(
                    &target.tracking,
                    head.id(),
                    false,
                    "tine: publish initial graph",
                )
                .map_err(git_error)?;
            Ok(())
        })() {
            Ok(()) => Outcome::UpToDate,
            Err(error) => error,
        }
    }

    /// Caller holds RUN_LOCK, including across any pre-pull autocommit/apply.
    pub fn fetch_locked(self, root: &Path) -> Outcome {
        self.execute(|| {
            let repo = checked(root, self.git)?;
            let _index = repo.lock_index(false).map_err(lock_error)?;
            let target = Target::read(&repo)?;
            let head = repo
                .tip()
                .map_err(|e| Outcome::Refused(e.message))?
                .ok_or_else(|| refused("commit the branch before syncing"))?
                .id();
            target.check_ref(&repo)?;
            let previous = match repo.repo.find_reference(&target.tracking) {
                Ok(reference) => reference.target(),
                Err(error) if error.code() == git2::ErrorCode::NotFound => None,
                Err(error) => return Err(git_error(error)),
            };
            // Anonymous remote discards configured wildcard/mirror refspecs,
            // tag rules, pruning and local branch destinations. Fetch exactly
            // the tracked branch, allowing only its remote-tracking ref to move.
            let mut remote = remote_at(&repo.repo, None, &target.fetch_url).map_err(git_error)?;
            let mut options = FetchOptions::new();
            options
                .download_tags(AutotagOption::None)
                .prune(FetchPrune::Off)
                .update_fetchhead(false)
                .remote_callbacks(self.callbacks());
            remote
                .download(&[&target.merge], Some(&mut options))
                .map_err(|e| self.session.outcome(e))?;
            let upstream = remote
                .list()
                .map_err(git_error)?
                .iter()
                .find(|head| head.name() == target.merge)
                .ok_or_else(|| refused("the tracked upstream branch is absent from the remote"))?
                .oid();
            remote.disconnect().map_err(|e| self.session.outcome(e))?;
            self.check_cancel()?;
            // Recheck containment after network IO, before remote ref/reflog
            // writes. No FETCH_HEAD, tags, HEAD, index or worktree updates.
            target.check_ref(&repo)?;
            let current = match repo.repo.find_reference(&target.tracking) {
                Ok(reference) => reference.target(),
                Err(error) if error.code() == git2::ErrorCode::NotFound => None,
                Err(error) => return Err(git_error(error)),
            };
            if current != previous {
                return Err(Outcome::Busy);
            }
            repo.repo.find_commit(upstream).map_err(git_error)?;
            // libgit2 update_tips unconditionally truncates FETCH_HEAD, even
            // without UPDATE_FETCHHEAD. Publish exactly one ref ourselves,
            // using Git's ref lock and old-oid comparison (including absence).
            if previous != Some(upstream) {
                let result = match previous {
                    Some(previous) => repo.repo.reference_matching(
                        &target.tracking,
                        upstream,
                        true,
                        previous,
                        "tine: fetch upstream",
                    ),
                    None => repo.repo.reference(
                        &target.tracking,
                        upstream,
                        false,
                        "tine: fetch upstream",
                    ),
                };
                result.map_err(|error| match error.code() {
                    git2::ErrorCode::Modified
                    | git2::ErrorCode::Exists
                    | git2::ErrorCode::Locked => Outcome::Busy,
                    _ => git_error(error),
                })?;
            }
            if head == upstream {
                return Ok(Outcome::UpToDate);
            }
            let (ahead, behind) = match repo.repo.graph_ahead_behind(head, upstream) {
                Ok(counts) => counts,
                // Unrelated or shallow histories cannot prove a fast-forward.
                Err(e) if e.code() == git2::ErrorCode::NotFound => return Ok(Outcome::Diverged),
                Err(e) => return Err(git_error(e)),
            };
            if ahead > 0 && behind > 0 {
                return Ok(Outcome::Diverged);
            }
            Ok(Outcome::Fetched {
                head,
                upstream,
                tracking_ref: target.tracking,
                ahead,
                behind,
            })
        })
    }

    /// Push current branch to its tracked upstream, even when the upstream's
    /// name differs. Configured push refspecs/mirrors are never executed.
    ///
    /// `index.lock` is held for the local checks only, not the transfer: a
    /// push reads objects and writes nothing here (an anonymous remote moves
    /// no remote-tracking ref), and the negotiation re-checks the branch, its
    /// ref and the repository before anything is sent. So the OS ending the app
    /// during a slow upload leaves no `index.lock` behind (ADR 0078 slice 3).
    pub fn push_upstream_locked(self, root: &Path) -> Outcome {
        self.push_upstream_expected(root, None)
    }

    fn push_upstream_expected(self, root: &Path, expected: Option<Oid>) -> Outcome {
        self.execute(|| {
            let repo = checked(root, self.git)?;
            let (target, head) = {
                let _index = repo.lock_index(false).map_err(lock_error)?;
                let target = Target::read(&repo)?;
                let head = repo
                    .tip()
                    .map_err(|e| Outcome::Refused(e.message))?
                    .ok_or_else(|| refused("commit the branch before syncing"))?
                    .id();
                if expected.is_some_and(|tip| tip != head) {
                    return Err(Outcome::Busy);
                }
                target.check_ref(&repo)?;
                (target, head)
            };
            let mut remote = remote_at(&repo.repo, None, &target.push_url).map_err(git_error)?;
            let mut rejection = None;
            let mut local_refusal = None;
            let mut callbacks = self.callbacks();
            callbacks.push_negotiation(|updates| {
                if updates.iter().any(|u| u.dst() != head) {
                    local_refusal = Some(refused("local branch changed before push"));
                    return Err(git2::Error::from_str("local branch changed before push"));
                }
                if let Err(outcome) = target.check_ref(&repo) {
                    local_refusal = Some(outcome);
                    return Err(git2::Error::from_str("repository changed before push"));
                }
                if let Err(error) = repo.guard.check_git(&repo.repo, &repo.branch) {
                    local_refusal = Some(git_error(error));
                    return Err(git2::Error::from_str("repository changed before push"));
                }
                if self.session.cancelled() {
                    return Err(git2::Error::from_str("cancelled"));
                }
                Ok(())
            });
            callbacks.push_update_reference(|_, status| {
                if let Some(status) = status {
                    rejection = Some(
                        if status.contains("non-fast-forward") || status.contains("fetch first") {
                            Outcome::Diverged
                        } else {
                            refused("the remote rejected the push")
                        },
                    );
                }
                Ok(())
            });
            let mut options = PushOptions::new();
            options.remote_callbacks(callbacks);
            // No '+' under any circumstances; libgit2 checks fast-forward and
            // the server enforces its old-oid comparison atomically as well.
            let result = remote.push(
                &[format!("{}:{}", repo.branch, target.merge)],
                Some(&mut options),
            );
            drop(options);
            if let Some(refusal) = local_refusal {
                return Err(refusal);
            }
            if let Some(rejection) = rejection {
                return Ok(rejection);
            }
            result.map_err(|e| self.session.outcome(e))?;
            Ok(Outcome::UpToDate)
        })
    }

    fn execute(&self, f: impl FnOnce() -> Result<Outcome, Outcome>) -> Outcome {
        if let Err(outcome) = self.check_cancel() {
            return outcome;
        }
        match self.session.run(f) {
            Ok(Ok(outcome)) | Ok(Err(outcome)) | Err(outcome) => outcome,
        }
    }

    fn check_cancel(&self) -> Result<(), Outcome> {
        if self.session.cancelled() {
            Err(Outcome::Cancelled)
        } else {
            Ok(())
        }
    }

    fn callbacks(&self) -> RemoteCallbacks<'_> {
        let mut callbacks = RemoteCallbacks::new();
        callbacks.transfer_progress(|_| !self.session.cancelled());
        callbacks.sideband_progress(|_| !self.session.cancelled());
        callbacks
    }
}

fn refused(message: &str) -> Outcome {
    Outcome::Refused(message.into())
}
fn git_error(error: git2::Error) -> Outcome {
    refused(&format!("git: {}", error.message()))
}
fn lock_error(error: crate::git_run::LockRefusal) -> Outcome {
    if matches!(error, crate::git_run::LockRefusal::Held) {
        Outcome::Busy
    } else {
        refused(&error.message())
    }
}

/// A remote at exactly `url`: anonymous, or `name` written to the repository's
/// own config (a clone's origin). `url.<base>.insteadOf` and `pushInsteadOf`
/// are the user's rules for the `git` command. libgit2 applies them whenever
/// it makes a remote, and git2 does not offer its option to skip them, so the
/// remote is made while `repo` reads a config without the user's: an empty
/// one, or for a named remote the repository's file alone (a clone's, which
/// libgit2 has just written).
fn remote_at<'a>(
    repo: &'a git2::Repository,
    name: Option<&str>,
    url: &str,
) -> Result<git2::Remote<'a>, git2::Error> {
    let user = repo.config()?;
    let own = match name {
        Some(_) => user.open_level(git2::ConfigLevel::Local)?,
        None => git2::Config::new()?,
    };
    repo.set_config(&own)?;
    let remote = match name {
        Some(name) => repo.remote(name, url),
        None => repo.remote_anonymous(url),
    };
    repo.set_config(&user)?;
    only_at(remote?, url)
}

/// The last guard before a transport: `remote` fetches from and pushes to
/// `url` and nowhere else, so no token or push leaves the checked address.
fn only_at<'a>(remote: git2::Remote<'a>, url: &str) -> Result<git2::Remote<'a>, git2::Error> {
    if remote.url()? != url || remote.pushurl()?.is_some_and(|push| push != url) {
        return Err(git2::Error::from_str(
            "a url.<base>.insteadOf or pushInsteadOf setting changes the remote's address, so nothing was sent; remove that setting to sync",
        ));
    }
    Ok(remote)
}

/// Whether git reads a stored address as SSH: an SSH scheme, or `host:path`.
fn is_ssh(url: &str) -> bool {
    match url.split_once("://") {
        Some((scheme, _)) => matches!(scheme, "ssh" | "git+ssh" | "ssh+git"),
        // One letter before the colon is a Windows drive.
        None => url
            .split_once(':')
            .is_some_and(|(host, _)| host.len() > 1 && !host.contains(['/', '\\'])),
    }
}

/// What Settings shows before sync is chosen: the tracked remote, or why sync
/// cannot run. Reads configuration only; each cycle's [`checked`] also checks
/// every tracked path's attributes.
pub fn remote(root: &Path, git: &'static GitEnvironment) -> Result<Remote, Outcome> {
    let repo = config_checked(root, git)?;
    let target = Target::read(&repo)?;
    Ok(Remote {
        https_origin: https_origin(&target.fetch_url),
        name: target.remote,
        // Target refuses an HTTPS URL carrying credentials; a file URL holds none.
        url: target.fetch_url,
    })
}

/// Whether the branch has commits its remote-tracking ref (the last fetch)
/// lacks, and that ref has none the branch lacks: what a background push
/// sends (slice 3). Reads refs only; the push itself checks again under the
/// runs' lock.
pub fn push_pending(root: &Path, git: &'static GitEnvironment) -> bool {
    let Ok(repo) = config_checked(root, git) else {
        return false;
    };
    let Ok(target) = Target::read(&repo) else {
        return false;
    };
    let (Ok(Some(head)), Ok(tracking)) = (repo.tip(), repo.repo.refname_to_id(&target.tracking))
    else {
        return false;
    };
    head.id() != tracking
        && repo
            .repo
            .graph_descendant_of(head.id(), tracking)
            .unwrap_or(false)
}

/// Existing git metadata is the resume record: our sole first commit, a
/// configured upstream, and no tracking ref yet. No additional durable format.
pub fn initial_push_pending(root: &Path, git: &'static GitEnvironment) -> bool {
    let Ok(repo) = config_checked(root, git) else {
        return false;
    };
    let Ok(target) = Target::read(&repo) else {
        return false;
    };
    let Ok(Some(head)) = repo.tip() else {
        return false;
    };
    head.parent_count() == 0
        && head.message_bytes() == INITIAL_MESSAGE.as_bytes()
        && repo
            .repo
            .find_reference(&target.tracking)
            .is_err_and(|e| e.code() == git2::ErrorCode::NotFound)
}

/// Only during explicit first-commit setup: one optional origin, never a
/// remote manager. Empty URL abandons publication while keeping local history.
pub(crate) fn configure_initial_remote(
    root: &Path,
    url: &str,
    git: &'static GitEnvironment,
) -> Result<(), Outcome> {
    let _run = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let repo = config_checked(root, git)?;
    let head = repo
        .tip()
        .map_err(|e| refused(&e.message))?
        .ok_or_else(|| refused("Make the first graph commit first."))?;
    if head.parent_count() != 0 || head.message_bytes() != INITIAL_MESSAGE.as_bytes() {
        return Err(refused(
            "Only the initial graph commit can finish repository setup.",
        ));
    }
    repo.guard
        .check_git(&repo.repo, &repo.branch)
        .map_err(git_error)?;
    for file in ["config", "config.lock"] {
        repo.guard
            .check_path(&repo.repo.commondir().join(file))
            .map_err(|e| refused(&format!("git config: {e}")))?;
    }
    let branch = repo
        .branch
        .strip_prefix("refs/heads/")
        .ok_or_else(|| refused("HEAD must name a local branch."))?;
    let mut config = repo
        .repo
        .config()
        .map_err(git_error)?
        .open_level(git2::ConfigLevel::Local)
        .map_err(git_error)?;
    if url.trim().is_empty() {
        for key in [
            "remote.origin.url".to_owned(),
            "remote.origin.fetch".to_owned(),
            "remote.origin.pushurl".to_owned(),
            format!("branch.{branch}.remote"),
            format!("branch.{branch}.merge"),
        ] {
            match config.remove(&key) {
                Ok(()) => {}
                Err(e) if e.code() == git2::ErrorCode::NotFound => {}
                Err(e) => return Err(git_error(e)),
            }
        }
        return Ok(());
    }
    clone::repository_name(url)?;
    config
        .set_str("remote.origin.url", url)
        .map_err(git_error)?;
    config
        .set_str("remote.origin.pushurl", url)
        .map_err(git_error)?;
    config
        .set_str("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*")
        .map_err(git_error)?;
    config
        .set_str(&format!("branch.{branch}.remote"), "origin")
        .map_err(git_error)?;
    config
        .set_str(&format!("branch.{branch}.merge"), &repo.branch)
        .map_err(git_error)?;
    Ok(())
}

/// The tracked remote Settings names (Tine never changes remote configuration).
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Remote {
    pub name: String,
    pub url: String,
    /// `https://host[:port]` for an HTTPS remote: what a token is kept for.
    pub https_origin: Option<String>,
}

/// `https://host[:port]` of an HTTPS remote URL, `None` for any other.
pub fn https_origin(url: &str) -> Option<String> {
    http::https_url(url)
        .ok()
        .map(|u| u.origin().ascii_serialization())
}

/// The HTTPS host the graph's remote is on, for a sign-in.
pub fn sign_in_origin(root: &Path, git: &'static GitEnvironment) -> Result<String, String> {
    match remote(root, git) {
        Ok(remote) => remote
            .https_origin
            .ok_or_else(|| "This remote needs no sign-in.".to_owned()),
        Err(_) => Err("Tine can't sync this graph, so it has nothing to sign in to.".into()),
    }
}

fn checked(root: &Path, git: &'static GitEnvironment) -> Result<Repo, Outcome> {
    checked_paths(config_checked(root, git)?)
}

fn config_checked(root: &Path, git: &'static GitEnvironment) -> Result<Repo, Outcome> {
    let repo = open_repo_at(root, git).map_err(|e| Outcome::Refused(e.message))?;
    repo.check_top_folder().map_err(refused)?;
    check_config(&repo).map_err(|e| Outcome::Refused(format!("{}: {}", e.code(), e.message())))?;
    let config = repo.repo.config().map_err(git_error)?;
    if autocrlf_conversion(&config).map_err(git_error)?.is_some() {
        return Err(refused("sync refuses core.autocrlf content conversion"));
    }
    Ok(repo)
}

/// Whether `core.autocrlf` refuses sync, and its value when it does: set to
/// anything but `false` (G5: a checkout under it may rewrite line endings;
/// spellings git also reads as false refuse too). The transport, the pull and
/// the line-endings escape ask this.
pub(crate) fn autocrlf_conversion(config: &git2::Config) -> Result<Option<String>, git2::Error> {
    autocrlf(config).map(|(conversion, _)| conversion)
}

#[cfg(test)]
thread_local! {
    static AUTOCRLF_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn autocrlf(config: &git2::Config) -> Result<(Option<String>, bool), git2::Error> {
    use git2::ConfigLevel::{App, Worktree};
    #[cfg(test)]
    AUTOCRLF_READS.set(AUTOCRLF_READS.get() + 1);
    let entry = match config.get_entry("core.autocrlf") {
        Err(e) if e.code() == git2::ErrorCode::NotFound => return Ok((None, false)),
        result => result?,
    };
    let value = if entry.has_value() {
        entry.value().unwrap_or_default()
    } else {
        ""
    };
    let conversion = (!value.eq_ignore_ascii_case("false")).then(|| value.to_owned());
    Ok((conversion, matches!(entry.level(), Worktree | App)))
}

fn require_replaceable_autocrlf(config: &git2::Config) -> Result<(), String> {
    match autocrlf(config).map_err(|e| e.message().to_owned())? {
        (_, true) => Err("core.autocrlf is overridden above the repository-local config; turn it off there first".into()),
        (None, false) => Err("core.autocrlf is not enabled; check the current sync refusal".into()),
        (Some(_), false) => Ok(()),
    }
}

fn checked_paths(repo: Repo) -> Result<Repo, Outcome> {
    check_paths(&repo)?;
    Ok(repo)
}

fn check_paths(repo: &Repo) -> Result<(), Outcome> {
    let index = repo.repo.index().map_err(git_error)?;
    if index.iter().any(|e| e.flags_extended & (1 << 14) != 0) {
        return Err(refused("sync refuses sparse/skip-worktree entries"));
    }
    let tracked = index
        .iter()
        .map(|e| String::from_utf8(e.path))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| refused("sync requires UTF-8 repository paths"))?;
    // Check every tracked path, not only representative page names. This also
    // catches a conversion rule scoped to one asset or an unusual extension.
    let paths = tracked.iter().map(String::as_str).chain(SAMPLE_PATHS);
    // With no attribute file, no path can convert: skip the lookups (#1034).
    if !attribute_files_apply(&repo.repo, paths.clone()) {
        return Ok(());
    }
    for path in paths {
        if let Some(attr) = checkout_conversion(&repo.repo, Path::new(path)).map_err(git_error)? {
            return Err(refused(&format!(
                "sync refuses {attr} conversion for {path}"
            )));
        }
    }
    Ok(())
}

struct Target {
    remote: String,
    merge: String,
    tracking: String,
    fetch_url: String,
    push_url: String,
}

impl Target {
    fn read(repo: &Repo) -> Result<Self, Outcome> {
        let config = repo.repo.config().map_err(git_error)?;
        let branch = repo
            .branch
            .strip_prefix("refs/heads/")
            .ok_or_else(|| refused("HEAD must name a local branch"))?;
        let one = |key: &str| -> Result<String, Outcome> {
            let mut entries = config
                .multivar(key, None)
                .map_err(|_| refused("configure one tracked upstream before syncing"))?;
            let entry = entries
                .next()
                .transpose()
                .map_err(git_error)?
                .ok_or_else(|| refused("configure one tracked upstream before syncing"))?
                .value()
                .map_err(git_error)?
                .to_owned();
            if entries.next().is_some() {
                return Err(refused("sync requires a single upstream and remote URL"));
            }
            Ok(entry)
        };
        let remote_name = one(&format!("branch.{branch}.remote"))?;
        if remote_name == "." {
            return Err(refused("sync needs an external upstream remote"));
        }
        let merge = one(&format!("branch.{branch}.merge"))?;
        if !merge.starts_with("refs/heads/") || !git2::Reference::is_valid_name(&merge) {
            return Err(refused("sync requires an upstream branch"));
        }
        let tracking = repo
            .repo
            .branch_upstream_name(&repo.branch)
            .map_err(git_error)?;
        let tracking = tracking.as_str().map_err(git_error)?.to_owned();
        if !tracking.starts_with(&format!("refs/remotes/{remote_name}/"))
            || tracking.ends_with("/HEAD")
        {
            return Err(refused("upstream must map to a remote-tracking branch"));
        }
        let fetch_url = one(&format!("remote.{remote_name}.url"))?;
        let push_key = format!("remote.{remote_name}.pushurl");
        let push_url = match config.get_entry(&push_key) {
            Ok(_) => one(&push_key)?,
            Err(error) if error.code() == git2::ErrorCode::NotFound => fetch_url.clone(),
            Err(error) => return Err(git_error(error)),
        };
        // A separate push endpoint is supported, but a push-remote override or
        // mirror could express an intent different from the tracked upstream.
        for key in [
            format!("branch.{branch}.pushRemote"),
            "remote.pushDefault".into(),
        ] {
            if config.get_string(&key).is_ok_and(|v| v != remote_name) {
                return Err(refused("sync refuses a different push remote"));
            }
        }
        if config
            .get_bool(&format!("remote.{remote_name}.mirror"))
            .unwrap_or(false)
        {
            return Err(refused("sync refuses mirror remotes"));
        }
        for url in [&fetch_url, &push_url] {
            if url.starts_with("file://") {
                let parsed =
                    reqwest::Url::parse(url).map_err(|_| refused("invalid file remote"))?;
                if parsed.to_file_path().is_err()
                    || parsed.query().is_some()
                    || parsed.fragment().is_some()
                {
                    return Err(refused("sync requires a local file remote"));
                }
            } else if is_ssh(url) {
                return Err(Outcome::SshAddress);
            } else {
                http::https_url(url)?;
            }
        }
        Ok(Self {
            remote: remote_name,
            merge,
            tracking,
            fetch_url,
            push_url,
        })
    }

    fn check_ref(&self, repo: &Repo) -> Result<(), Outcome> {
        repo.guard
            .check_git(&repo.repo, &self.tracking)
            .map_err(git_error)?;
        if let Ok(reference) = repo.repo.find_reference(&self.tracking) {
            if reference.symbolic_target_bytes().is_some() {
                return Err(refused("upstream remote-tracking ref must not be symbolic"));
            }
        }
        let head = repo.repo.find_reference("HEAD").map_err(git_error)?;
        if head.symbolic_target_bytes() != Some(repo.branch.as_bytes()) {
            return Err(refused("the checked-out branch changed during sync"));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "git_sync/transport_tests.rs"]
mod tests;

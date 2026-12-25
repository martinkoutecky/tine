//! The graph's owner protocol, verbs and block handles. A process becomes or
//! reaches the one owner of a graph's page host, the app or a headless
//! `tine serve`, holding the graph's owner lock and answering the command
//! line on a per-user endpoint. The app's lease dispatches through [`Answer`].
//!
//! - `namespace`: where the lock and endpoint live, derived from the account;
//! - `lock`: the owner lock;
//! - `wire`: framing and messages;
//! - `endpoint`: the listener, its connections and its admission gate;
//! - `lease`: lock plus endpoint, kept with the host;
//! - `client`: the command line's side (desktop only): discovery and handover;
//! - `seen`: the device-local seen baseline and bullet dates, read from the graph's git
//!   history (`git_open`, `git_identity`);
//! - `git_run`, `git_autocommit` and `git_stale_lock`: serialized Git writes and the
//!   worker's cadence. The binding supplies the device identity and diagnostics;
//! - `git_sync`, `git_pull` and `git_sync_cycle`: the remote transport, the
//!   fast-forward pull and one sync cycle on the worker; `git_way_out`: what
//!   a diverged branch moves to when the server's version is taken;
//!   `git_status`,
//!   `git_ignore_setup` and `git_setup`: what Git settings show and set up.

mod add;
mod arena;
mod claimants;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod client;
mod command_name;
pub use command_name::command_name;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use command_name::set_command_name;
macro_rules! test_mod {
    ($($m:ident),+) => {
        $(#[cfg(any(test, feature = "test-hooks"))] pub mod $m; #[cfg(not(any(test, feature = "test-hooks")))] mod $m;)+
    };
}
pub mod endpoint;
pub mod git_autocommit;
pub mod git_ignore_setup;
pub mod git_pull;
pub mod git_setup;
pub mod git_stale_lock;
pub mod git_status;
pub mod git_sync;
pub mod git_way_out;
pub mod git_worker_sync;
test_mod! { git_identity, git_open, git_run, git_sync_cycle, handles, op_counts }
pub mod lease;
pub mod lock;
pub mod namespace;
#[cfg(any(test, feature = "test-hooks"))]
pub mod pages;
#[cfg(not(any(test, feature = "test-hooks")))]
mod pages;
mod properties;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod query_export;
pub mod seen;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod serve;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod terminal;
pub mod verbs;
#[cfg(windows)]
pub mod windows;
#[cfg(windows)]
pub mod windows_security;
pub mod wire;
pub mod write;

use serde_json::Value;

/// What the app's lease asks of the binding that holds the graph's host now.
pub trait Answer: Send + Sync {
    fn answer_verb(&self, request: &wire::Request) -> Result<Value, wire::ErrorBody>;
}

/// The graph's fixed-width key: a stable FNV-1a over the canonical root.
/// It names the graph's session and drafts and its command-line owner lock
/// and endpoint (CLI PROTOCOL §1).
pub fn graph_hash(root: &std::path::Path) -> u64 {
    tine_base::hash::fnv1a64(root.to_string_lossy().as_bytes())
}

/// The graph's per-device file name: a readable basename plus [`graph_hash`]
/// (its session, its seen record, and without `.json` its drafts' id).
pub fn session_id(root: &std::path::Path) -> String {
    // The readable basename is cosmetic; the hash prevents two same-named
    // graphs in different folders colliding.
    let hash = graph_hash(root);
    let name = root
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("graph")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>();
    format!("{name}-{hash:016x}.json")
}

/// A failure to reach or become the owner (PROTOCOL §2.3, client-side codes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnerError {
    /// The namespace directory or endpoint path is not safe to use (§1).
    Unsafe(String),
    /// The lock call itself failed; not contention (§3.5).
    Lock(String),
    /// `tine serve` did not come up, or the owner's endpoint does not answer.
    Start(String),
    /// The owner speaks another protocol, or is not this graph's owner.
    Protocol(String),
    Mismatch(String),
    /// No command line (iOS, Android), or an unshipped target.
    Unsupported,
}

impl OwnerError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unsafe(_) => "owner-unsafe",
            Self::Lock(_) => "owner-lock",
            Self::Start(_) => "owner-start",
            Self::Protocol(_) => "protocol",
            Self::Mismatch(_) => "owner-mismatch",
            Self::Unsupported => "unsupported",
        }
    }
}

impl std::fmt::Display for OwnerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsafe(m)
            | Self::Lock(m)
            | Self::Start(m)
            | Self::Protocol(m)
            | Self::Mismatch(m) => f.write_str(m),
            Self::Unsupported => {
                f.write_str("the command line cannot reach a graph's owner on this platform")
            }
        }
    }
}

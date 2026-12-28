//! One git sync cycle (ADR 0078 §3–§5, slice 2 on desktop): fetch, then the
//! §4 fast-forward, then push, on the binding's git thread (the autocommit
//! worker's; no new thread, no async worker). Each step takes the runs' lock
//! itself ([`crate::git_run::RUN_LOCK`]), so an autocommit, a run commit or a
//! structural bracket never falls inside one, and the worker never runs two at
//! once. A cycle changes the graph only through the pull ([`git_pull::pull`]),
//! which also finishes an interrupted way out ([`way_out`]).
//!
//! When nothing changed on either side a cycle costs one fetch negotiation
//! (the remote's ref advertisement; no pack, no push). Push runs only when the
//! fetch found local commits the remote lacks, and never forces.
//!
//! Each outcome is one refusal-table row (ADR §4) that Settings and the
//! app's notice name. Rows that need the user (diverged, sign-in, a refused
//! path or configuration) are shown at once; rows that may pass by
//! themselves (held, busy, network, incomplete) after [`PERSIST_AFTER`]
//! cycles in a row. Failures back off; held and busy retry next cycle.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use tine_store::Store;

use crate::git_autocommit::{commit_now, MESSAGE, GitEnvironment, Unusable, WorkerBinding};
use crate::git_pull::{self, Held, PullOutcome};
use crate::git_sync::{line_endings, Operation, Outcome as Net, TransportOptions};
use crate::git_way_out::{self, WayOut};
use crate::git_worker_sync::{Class, Credentials, Cycle, LineEndingsProbe};

fn cycle_of(class: Class, code: &'static str, message: impl Into<String>) -> Cycle {
    Cycle {
        class,
        code,
        message: message.into(),
        path: None,
    }
}

fn ok(code: &'static str) -> Cycle {
    cycle_of(Class::Ok, code, "")
}

// ---- quitting ----------------------------------------------------------------

static STOPPED: AtomicBool = AtomicBool::new(false);

fn cancel() -> Arc<AtomicBool> {
    static CANCEL: OnceLock<Arc<AtomicBool>> = OnceLock::new();
    CANCEL
        .get_or_init(|| Arc::new(AtomicBool::new(false)))
        .clone()
}

/// The app is quitting: no new network step starts, and one in flight is
/// cancelled at its next transfer callback (a cancelled push may already
/// have reached the server; the next start fetches first). The exit flush
/// then waits only for the local quit autocommit.
pub fn stop_network() {
    STOPPED.store(true, Ordering::Release);
    cancel().store(true, Ordering::Release);
}

fn stopped() -> bool {
    STOPPED.load(Ordering::Acquire)
}

// ---- the cycle ------------------------------------------------------------------

fn operation(
    credentials: &Arc<dyn Credentials>,
    git: &'static GitEnvironment,
) -> Result<Operation, Net> {
    Operation::new(
        credentials.clone(),
        cancel(),
        &TransportOptions::default(),
        git,
    )
}

/// One cycle for the worker, or with `background` only the push of what the
/// remote lacks (`None`: nothing to push), with the line-endings probe when
/// the cycle was refused for a conversion.
pub(crate) fn on_worker(
    slot: &dyn WorkerBinding,
    credentials: &Arc<dyn Credentials>,
    background: bool,
    git: &'static GitEnvironment,
) -> Option<(Cycle, Option<LineEndingsProbe>)> {
    let id = || Store::read_link_identity_at(slot.root_key());
    let known = id();
    let mut done = if background {
        push_pending(slot, credentials, git)?
    } else {
        cycle(slot, credentials, git)
    };
    let now = id();
    if now != known && matches!(now, Ok(Some(_))) {
        slot.identify();
    }
    // The graph's id is made only once this device has what the others pushed, and
    // pushed at once: two that each committed one would have to be merged by hand.
    // A folder that takes no file stays without one.
    if !background
        && done.class == Class::Ok
        && done.path.is_none()
        && now == Ok(None)
        && slot.identify()
        && commit_now(slot.root_key(), MESSAGE, git).is_ok()
    {
        done = cycle(slot, credentials, git);
    }
    // Transport reports the conversion refusal in words, pull as a code.
    let line_endings = (done.code == "conversion" || done.message.contains("conversion"))
        .then(|| line_endings::probe(slot.root_key(), git));
    Some((done, line_endings))
}

/// Fetch, fast-forward, push. The pull's own pre-pull autocommit (ADR §3)
/// runs inside [`git_pull::pull`].
pub fn cycle(
    slot: &dyn WorkerBinding,
    credentials: &Arc<dyn Credentials>,
    git: &'static GitEnvironment,
) -> Cycle {
    let root = slot.root_key();
    if stopped() {
        return cycle_of(Class::Quit, "cancelled", "");
    }
    // The graph may be half joined: that comes before the
    // network, which may be gone.
    match git_way_out::finish_pending(slot, git) {
        None | Some(PullOutcome::Landed { .. }) => {}
        Some(other) => return pull_outcome(other),
    }
    let (ahead, behind) = match operation(credentials, git).map(|op| op.fetch(root)) {
        Ok(Net::UpToDate) => return ok("up-to-date"),
        Ok(Net::Fetched { ahead, behind, .. }) => (ahead, behind),
        Ok(other) | Err(other) => return network_outcome(other),
    };
    if behind > 0 {
        let done = pull_outcome(git_pull::pull(slot, git));
        // A fetch that saw both sides move answers `Diverged`, so a branch
        // that was behind has nothing of its own to push.
        if done.class != Class::Ok || ahead == 0 {
            return done;
        }
    }
    if ahead == 0 {
        return ok("up-to-date");
    }
    push_branch(root, credentials, git)
}

/// What a press of the way out came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WayOutAnswer {
    /// Nothing was changed. This is what it would do now: the first answer,
    /// or a new one because either side moved since `agreed`.
    Ask(WayOut),
    /// How it went, as a cycle: after the two sides are joined an
    /// ordinary one runs, which sends the result.
    Went(Cycle),
}

/// Both sides have new commits: join them, with a conflict copy of this
/// device's version where both changed a file ([`git_way_out`]). Without `agreed`, or when
/// the server or this device moved since, it only answers what it would do.
/// Always fetches first; without the network nothing is changed.
pub fn way_out(
    slot: &dyn WorkerBinding,
    credentials: &Arc<dyn Credentials>,
    agreed: Option<&WayOut>,
    git: &'static GitEnvironment,
) -> WayOutAnswer {
    if stopped() {
        return WayOutAnswer::Went(cycle_of(Class::Quit, "cancelled", ""));
    }
    let went = match operation(credentials, git).map(|op| op.fetch(slot.root_key())) {
        // Text not committed yet can still make the two sides part.
        Ok(Net::Diverged | Net::UpToDate | Net::Fetched { .. }) => match git_way_out::finish_pending(slot, git) {
            None => match git_way_out::join_sides(slot, agreed, git) {
                Ok(Some(way_out)) => return WayOutAnswer::Ask(way_out),
                Ok(None) | Err(PullOutcome::UpToDate) => cycle(slot, credentials, git),
                Err(outcome) => pull_outcome(outcome),
            },
            Some(PullOutcome::Landed { .. }) => cycle(slot, credentials, git),
            Some(outcome) => pull_outcome(outcome),
        },
        Ok(other) | Err(other) => network_outcome(other),
    };
    WayOutAnswer::Went(went)
}

fn push_branch(
    root: &std::path::Path,
    credentials: &Arc<dyn Credentials>,
    git: &'static GitEnvironment,
) -> Cycle {
    if stopped() {
        return cycle_of(Class::Quit, "cancelled", "");
    }
    match operation(credentials, git).map(|op| op.push_upstream(root)) {
        Ok(Net::UpToDate) => ok("pushed"),
        Ok(other) | Err(other) => network_outcome(other),
    }
}

/// The app went to the background (slice 3): push the commits the last
/// fetch shows the remote lacks; `None` when there are none. No fetch and no
/// pull: a push changes nothing in this repository (it sends to an
/// anonymous remote, which moves no remote-tracking ref), so one the OS
/// freezes or ends leaves the repository as it was; the server takes the
/// ref only with the whole pack. A remote that moved meanwhile rejects it
/// as `diverged`, as a fetch would have found.
fn push_pending(
    slot: &dyn WorkerBinding,
    credentials: &Arc<dyn Credentials>,
    git: &'static GitEnvironment,
) -> Option<Cycle> {
    let root = slot.root_key();
    (!stopped() && crate::git_sync::push_pending(root, git))
        .then(|| push_branch(root, credentials, git))
}

pub(crate) fn network_outcome(outcome: Net) -> Cycle {
    match outcome {
        Net::UpToDate => ok("up-to-date"),
        Net::Fetched { .. } => ok("up-to-date"),
        Net::Diverged => cycle_of(
            Class::NeedsUser,
            "diverged",
            "this device and the remote both have new commits",
        ),
        Net::AuthRequired => cycle_of(Class::NeedsUser, "auth-required", ""),
        Net::SshAddress => cycle_of(Class::NeedsUser, "ssh-address", ""),
        Net::Network(message) => cycle_of(Class::Network, "network", message),
        Net::Refused(message) => cycle_of(Class::NeedsUser, "refused", message),
        Net::Busy => cycle_of(Class::Held, "busy", "index.lock"),
        Net::Cancelled => cycle_of(Class::Quit, "cancelled", ""),
    }
}

fn pull_outcome(outcome: PullOutcome) -> Cycle {
    // The pull names its own refusal-table rows; `landed` reads `pulled` here.
    let code = outcome.code();
    let held = |message: &str, path: Option<String>| Cycle {
        class: Class::Held,
        code,
        message: message.to_string(),
        path,
    };
    match outcome {
        // The path names what another program wrote as the pull did.
        PullOutcome::Landed { overtaken, .. } => Cycle {
            path: (!overtaken.is_empty()).then(|| overtaken.join(", ")),
            ..ok("pulled")
        },
        PullOutcome::UpToDate => ok("pulled"),
        PullOutcome::Diverged(message) => cycle_of(Class::NeedsUser, code, message),
        PullOutcome::Held(Held::Unsaved(page)) => held("", Some(page)),
        PullOutcome::Held(Held::Changed(path)) => held("", Some(path).filter(|p| !p.is_empty())),
        PullOutcome::Held(Held::Busy(what)) => held(&what, None),
        PullOutcome::Incomplete(why) => held(&why, None),
        PullOutcome::Refused { path, reason } => Cycle {
            class: Class::NeedsUser,
            code,
            message: reason,
            path: Some(path),
        },
        // Files were already updated: the named path needs the user in git, then a Sync.
        PullOutcome::StoppedPartway { path, reason } => Cycle {
            class: Class::NeedsUser,
            code,
            message: reason,
            path: Some(path),
        },
        PullOutcome::NoUpstream => cycle_of(Class::NeedsUser, code, ""),
        PullOutcome::Unusable(Unusable::Busy) => Cycle {
            code: "busy",
            ..held("index.lock", None)
        },
        PullOutcome::Unusable(Unusable::Quitting) => cycle_of(Class::Quit, "cancelled", ""),
        PullOutcome::Unusable(error) => cycle_of(Class::NeedsUser, code, error.message()),
    }
}

// ---- what Settings and the notice show ------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pull_and_transport_outcome_names_its_row() {
        let rows = [
            (
                pull_outcome(PullOutcome::Diverged("x".into())).code,
                "diverged",
            ),
            (
                pull_outcome(PullOutcome::Held(Held::Changed(String::new()))).code,
                "pull-held-changed",
            ),
            (
                pull_outcome(PullOutcome::Held(Held::Busy("gc.pid".into()))).code,
                "pull-held-busy",
            ),
            (
                pull_outcome(PullOutcome::Incomplete("disk".into())).code,
                "pull-incomplete",
            ),
            (pull_outcome(PullOutcome::NoUpstream).code, "no-upstream"),
            (
                pull_outcome(PullOutcome::Unusable(Unusable::Busy)).code,
                "busy",
            ),
            (
                pull_outcome(PullOutcome::Unusable(Unusable::Sparse)).code,
                "refused",
            ),
            (network_outcome(Net::AuthRequired).code, "auth-required"),
            (network_outcome(Net::SshAddress).code, "ssh-address"),
            (network_outcome(Net::Diverged).code, "diverged"),
            (network_outcome(Net::Busy).code, "busy"),
            (network_outcome(Net::Network("x".into())).code, "network"),
            (network_outcome(Net::Refused("x".into())).code, "refused"),
        ];
        for (got, want) in rows {
            assert_eq!(got, want);
        }
        let refused = pull_outcome(PullOutcome::Refused {
            path: "pages/link.md".into(),
            reason: "a symbolic link".into(),
        });
        assert_eq!(
            (
                refused.class,
                refused.path.as_deref(),
                refused.message.as_str()
            ),
            (Class::NeedsUser, Some("pages/link.md"), "a symbolic link")
        );
        let stopped = pull_outcome(PullOutcome::StoppedPartway {
            path: "pages/b.md".into(),
            reason: "a staged change".into(),
        });
        assert_eq!(
            (stopped.class, stopped.code, stopped.path.as_deref()),
            (Class::NeedsUser, "pull-stopped", Some("pages/b.md"))
        );
        assert_eq!(network_outcome(Net::Cancelled).class, Class::Quit);
        assert_eq!(
            pull_outcome(PullOutcome::Unusable(Unusable::Quitting)).class,
            Class::Quit
        );
    }
}

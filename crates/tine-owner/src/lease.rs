//! The owner lease (CLI PROTOCOL §3.1): the owner lock and the endpoint,
//! created with a page host and kept with it. In the app it lives with the
//! binding that holds the host: retirement keeps it while the host stops, an
//! adoption moves it with the host (and never reacquires, §3.2), and
//! retirement releases it once the host has stopped.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock, Weak};

use serde_json::{json, Value};

use crate::endpoint::{busy, After, Endpoint, Gate, Handler, YieldRequest};
use crate::lock::OwnerLock;
use crate::namespace::{GraphPaths, Namespace};
use crate::wire::{ok, Drafts, ErrorBody, Hello, Request, PROTOCOL};
use crate::{Answer, OwnerError};

/// A held lease. Field order is drop order (§3.2): the endpoint closes
/// (admitted requests settle, connections close, the socket path goes)
/// while the lock is still held; then the lock is released.
pub struct Lease {
    endpoint: Option<Endpoint>,
    endpoint_error: Option<OwnerError>,
    gate: Arc<Gate>,
    route: Option<Arc<Route>>,
    _lock: OwnerLock,
}

/// The graph's lock, taken before its host starts.
pub struct Claimed {
    lock: OwnerLock,
    pub(crate) paths: GraphPaths,
}

pub enum Claim {
    Taken(Claimed),
    /// Another process owns the graph.
    Held(GraphPaths),
    /// No arbitration: the namespace or the lock call failed (§3.5).
    Failed(OwnerError),
}

/// Take `root`'s owner lock as `owner` ("app" or "serve").
pub fn claim(root: &Path, owner: &str) -> Claim {
    let paths = match Namespace::resolve().and_then(|ns| ns.graph(root)) {
        Ok(paths) => paths,
        Err(error) => return Claim::Failed(error),
    };
    match OwnerLock::try_take(&paths.lock, owner) {
        Ok(Some(lock)) => Claim::Taken(Claimed { lock, paths }),
        Ok(None) => Claim::Held(paths),
        Err(error) => Claim::Failed(error),
    }
}

/// The handshake an owner of `root` answers with.
pub fn hello(root: &Path, owner: &str) -> Hello {
    Hello {
        tine: "owner".into(),
        protocol: PROTOCOL,
        version: env!("CARGO_PKG_VERSION").into(),
        graph: root.display().to_string(),
        owner: Some(owner.into()),
    }
}

impl Claimed {
    /// Open the endpoint, after the host started. A bind failure keeps the
    /// lock (still the owner, so no second host) and opens no endpoint:
    /// no endpoint, no serving (§3.5).
    pub fn serve(self, hello: Hello, gate: Arc<Gate>, handler: Arc<dyn Handler>) -> Lease {
        let (endpoint, endpoint_error) =
            match crate::namespace::check_socket_path(&self.paths.socket)
                .and_then(|()| Endpoint::bind(&self.paths.socket, hello, gate.clone(), handler))
            {
                Ok(endpoint) => (Some(endpoint), None),
                Err(error) => (None, Some(error)),
            };
        Lease {
            endpoint,
            endpoint_error,
            gate,
            route: None,
            _lock: self.lock,
        }
    }

    /// The app's lease for `root`, answered by `binding`, whose host just started.
    pub fn serve_app<B: Answer + 'static>(self, binding: &Arc<B>, root: &Path) -> Lease {
        let binding: Weak<dyn Answer> = Arc::<B>::downgrade(binding);
        let route = Arc::new(Route(RwLock::new(binding)));
        let handler = Arc::new(AppOwner {
            route: route.clone(),
            root: root.to_owned(),
        });
        let mut lease = self.serve(hello(root, "app"), Gate::new(), handler);
        lease.route = Some(route);
        lease
    }
}

impl Lease {
    #[cfg(all(any(test, feature = "test-hooks"), any(unix, windows)))]
    pub fn pause_yielder_close(
        &self,
    ) -> (std::sync::mpsc::Receiver<()>, std::sync::mpsc::Sender<()>) {
        self.endpoint.as_ref().unwrap().pause_yielder_close()
    }
    #[cfg(all(any(test, feature = "test-hooks"), any(unix, windows)))]
    pub fn pause_next_accept(
        &self,
    ) -> (std::sync::mpsc::Receiver<()>, std::sync::mpsc::Sender<()>) {
        self.endpoint.as_ref().unwrap().pause_next_accept()
    }
    pub fn gate(&self) -> &Arc<Gate> {
        &self.gate
    }

    pub fn has_endpoint(&self) -> bool {
        self.endpoint.is_some()
    }

    pub fn endpoint_error(&self) -> Option<&OwnerError> {
        self.endpoint_error.as_ref()
    }

    pub fn seal(&self, except: Option<u64>) {
        if let Some(endpoint) = &self.endpoint {
            endpoint.seal(except);
        }
    }

    /// Requests now go to `binding` (an adoption moved the host there), and
    /// are admitted again after the retirement paused them.
    pub fn adopted_by<B: Answer + 'static>(&self, binding: &Arc<B>) {
        if let Some(route) = &self.route {
            let binding: Weak<dyn Answer> = Arc::<B>::downgrade(binding);
            *route.0.write().unwrap_or_else(|e| e.into_inner()) = binding;
        }
        self.gate.resume();
    }
}

/// Which binding an app lease's requests reach: the one holding the host
/// now. Weak, because the binding holds the lease.
struct Route(RwLock<Weak<dyn Answer>>);

/// The app as owner. It never yields: a window is open on the graph.
struct AppOwner {
    route: Arc<Route>,
    root: PathBuf,
}

impl Handler for AppOwner {
    fn answer_request(
        &self,
        request: &Request,
        _yielder: &mut YieldRequest,
    ) -> (Result<Value, ErrorBody>, After) {
        if request.verb == "owner.yield" {
            let mut body = ErrorBody::new(
                "refused",
                "the graph is open in the Tine app, which stays its owner",
                false,
            );
            body.detail = Some(json!({ "admitted": false, "reason": "app-owner" }));
            return (Err(body), After::Continue);
        }
        let binding = self
            .route
            .0
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .upgrade();
        let Some(binding) = binding else {
            return (Err(busy()), After::Continue);
        };
        (binding.answer_verb(request), After::Continue)
    }

    fn status(&self, gate: &Gate) -> Value {
        ok(
            "status",
            json!({
                "owner": "app",
                "graph": self.root.display().to_string(),
                "pid": std::process::id(),
                "version": env!("CARGO_PKG_VERSION"),
                "state": gate.state(),
            }),
        )
    }
}

/// The app's claim at a fresh open (§3.5, §4): `Some` when it holds the
/// lock, `None` to open without an endpoint (no arbitration available).
/// When `tine serve` owns the graph, the app asks it to yield and waits up
/// to `bound` for the lock, reporting serve's progress through `waiting`;
/// past the bound the open fails, and serve stays the owner (a timeout
/// never authorises a takeover).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn claim_for_app(
    root: &Path,
    drafts: Drafts,
    bound: std::time::Duration,
    waiting: impl FnMut(&str),
    unavailable: impl FnMut(&OwnerError),
) -> Result<Option<Claimed>, String> {
    app_claim_result(
        claim(root, "app"),
        root,
        drafts,
        bound,
        waiting,
        unavailable,
    )
}

/// Keep the app's open policy separate from namespace discovery so refusals can
/// be tested with disposable paths, without changing the account namespace.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn app_claim_result(
    claim: Claim,
    root: &Path,
    drafts: Drafts,
    bound: std::time::Duration,
    waiting: impl FnMut(&str),
    mut unavailable: impl FnMut(&OwnerError),
) -> Result<Option<Claimed>, String> {
    match claim {
        Claim::Taken(claimed) => Ok(Some(claimed)),
        Claim::Failed(OwnerError::Unsupported) => Ok(None),
        Claim::Failed(error) => {
            unavailable(&error);
            Ok(None)
        }
        Claim::Held(paths) => {
            crate::client::take_over(root, &paths, drafts, bound, waiting, unavailable)
        }
    }
}

/// Mobile has no command line, so no owner arbitration.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn claim_for_app(
    _root: &Path,
    _drafts: Drafts,
    _bound: std::time::Duration,
    _waiting: impl FnMut(&str),
    _unavailable: impl FnMut(&OwnerError),
) -> Result<Option<Claimed>, String> {
    Ok(None)
}

/// The one answer to "does this host own the graph's draft namespace"
/// (call 21): the owner lock is its only serializer. On desktop a host owns
/// its drafts exactly when the claim holds the lock; with no lease (the lock
/// call failed or is unsupported) it starts with drafts unowned: no draft
/// writes and no paired destructive step, page saves unchanged. Every start
/// (the window binding, `tine serve`) passes this answer, none recomputes it.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn draft_ownership(claimed: Option<&Claimed>) -> tine_pagehost::DraftOwnership {
    match claimed {
        Some(_) => tine_pagehost::DraftOwnership::Owned,
        None => tine_pagehost::DraftOwnership::Unowned,
    }
}

/// Mobile runs one app process per graph container and has no command-line
/// owner, so the app is the only driver of its drafts and owns them.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn draft_ownership(_claimed: Option<&Claimed>) -> tine_pagehost::DraftOwnership {
    tine_pagehost::DraftOwnership::Owned
}

impl Claimed {
    /// Wrap a lock the handover took (`client::take_over`).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn from_lock(lock: OwnerLock, paths: GraphPaths) -> Self {
        Self { lock, paths }
    }
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use super::*;

    #[test]
    fn namespace_refusal_still_allows_the_app_to_open_without_a_lease() {
        let data = tempfile::tempdir().unwrap();
        let owners = data.path().join("owners-file");
        std::fs::write(&owners, b"not a directory").unwrap();
        let error = match Namespace::at(owners) {
            Err(error @ OwnerError::Unsafe(_)) => error,
            _ => panic!("a file cannot be an owner namespace"),
        };
        let diagnosis = error.to_string();
        let mut reason = None;
        let result = app_claim_result(
            Claim::Failed(error),
            data.path(),
            Drafts {
                app_data: data.path().display().to_string(),
                graph_id: "test-graph".into(),
            },
            std::time::Duration::ZERO,
            |_| panic!("a namespace refusal must not enter handover"),
            |error| reason = Some(error.to_string()),
        );
        assert_eq!(
            reason.as_deref(),
            Some(diagnosis.as_str()),
            "editable fallback must retain its actionable diagnosis"
        );
        assert!(
            matches!(result, Ok(None)),
            "the app must still open the graph"
        );
    }
}

//! `tine serve <graph>` (CLI PROTOCOL §3–4): the graph's headless owner
//! while no app has it open. It takes the owner lock, opens the Store and
//! starts the page host through the app's binding (same app-data home, launch
//! checkpoint, watch mode and draft namespace), and answers the command line
//! until an app asks it to yield, `tine serve --stop`, or 30 idle minutes.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tine_store::Store;

use crate::endpoint::{After, Gate, Handler, Stop, YieldHandle, YieldRequest};
use crate::lease::{self, Claim};
use crate::verbs::{Binding, Verb};
use crate::wire::{ok, status_payload, Drafts, ErrorBody, ReplyKind, Request};
use crate::OwnerError;

/// An owner with no request for this long exits (§4).
const IDLE_EXIT: Duration = Duration::from_secs(30 * 60);
/// The start log's bound while serve runs (§3.4).
const START_LOG_CAP: u64 = 1 << 20;

/// What `tine serve` asks of the app's graph binding beyond [`Binding`].
pub trait ServeBinding: Binding + Send + Sync + 'static {
    /// Start launch background work (warm-up and launch backup) once the endpoint answers.
    fn start_background(self: &Arc<Self>, app_data: &Path) -> Option<std::thread::JoinHandle<()>>;
    /// Cancel background work before stopping the host and Store.
    fn cancel_background(&self);
    /// One pass of stopping the page host: `None` once stopped, else the pause before retrying.
    fn stop_host_pass(&self, backoff: &mut Duration) -> Option<Duration>;
}

/// Keep this run's start log (the detached serve's stderr, opened for
/// append by `client::spawn_serve`) under `START_LOG_CAP` by emptying it when
/// it grows past: a long draft-failure retry cannot fill the disk, and serve
/// keeps custody (review CODE-1 F9). A terminal or pipe is left alone.
fn bound_start_log() {
    #[cfg(unix)]
    {
        use std::os::fd::AsFd;
        let Ok(owned) = std::io::stderr().as_fd().try_clone_to_owned() else {
            return;
        };
        bound_log(&std::fs::File::from(owned), START_LOG_CAP);
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsHandle;
        if let Ok(owned) = std::io::stderr().as_handle().try_clone_to_owned() {
            bound_log(&std::fs::File::from(owned), START_LOG_CAP);
        }
    }
}

/// Empty `log` if it is a regular file longer than `cap`.
pub fn bound_log(log: &std::fs::File, cap: u64) {
    if log
        .metadata()
        .is_ok_and(|meta| meta.is_file() && meta.len() > cap)
    {
        #[cfg(unix)]
        let _ = log.set_len(0);
        #[cfg(windows)]
        let _ = crate::windows::truncate_start_log(log);
    }
}

/// Why `tine serve` stopped with an error: a failed owner claim keeps its
/// typed code (it exits like the other owner-discovery failures, PROTOCOL
/// §2.3, §3.5); anything else is internal.
#[derive(Debug)]
pub enum ServeFailure {
    Claim(OwnerError),
    Other(String),
}

impl std::fmt::Display for ServeFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Claim(error) => write!(f, "{}: {error}", error.code()),
            Self::Other(message) => f.write_str(message),
        }
    }
}

/// Run the owner of `graph` until it yields or idles out.
pub fn serve_graph<B: ServeBinding>(
    graph: &Path,
    open: impl FnOnce(&Path, tine_pagehost::DraftOwnership) -> Result<(Arc<B>, PathBuf, Drafts), String>,
) -> Result<(), ServeFailure> {
    let root =
        Store::canonical_root(graph).map_err(|error| ServeFailure::Other(error.to_string()))?;
    let claimed = match lease::claim(&root, "serve") {
        Claim::Taken(claimed) => claimed,
        // Lost the race: the client's retry reaches the winner (§3.4).
        Claim::Held(_) => {
            eprintln!("tine serve: {} already has an owner", root.display());
            return Ok(());
        }
        Claim::Failed(error) => return Err(ServeFailure::Claim(error)),
    };
    let drafts_owned = lease::draft_ownership(Some(&claimed));
    let (slot, app_data, drafts) = open(&root, drafts_owned).map_err(ServeFailure::Other)?;
    let gate = Gate::new();
    let (stops, stopped) = mpsc::channel();
    let owner = Arc::new(ServeOwner {
        slot: slot.clone(),
        gate: gate.clone(),
        root: root.clone(),
        drafts,
        stops,
    });
    let lease = claimed.serve(lease::hello(&root, "serve"), gate.clone(), owner);
    if let Some(error) = lease.endpoint_error() {
        slot.log()("owner-endpoint-unavailable", &error.to_string());
    }
    if !lease.has_endpoint() {
        stop_host(&*slot, &gate);
        slot.store().close();
        if let Some(error) = lease.endpoint_error() {
            return Err(ServeFailure::Claim(error.clone()));
        }
        return Err(ServeFailure::Other(
            "cannot open the command endpoint".into(),
        ));
    }
    eprintln!("tine serve: owning {}", root.display());
    serve_until_stop(&slot, &gate, lease, stopped, IDLE_EXIT, &app_data);
    eprintln!("tine serve: released {}", root.display());
    Ok(())
}

/// Answer until a stop. The launch backup the app takes (journal
/// D-20261019-QC item 3) starts once the endpoint answers, after the same
/// warm and quiet; the stop cancels it, and once the lease is released (the
/// app that asked for the graph does not wait) the worker is joined, so the
/// process never exits in the middle of a publication.
pub fn serve_until_stop<B: ServeBinding>(
    slot: &Arc<B>,
    gate: &Gate,
    lease: lease::Lease,
    stopped: mpsc::Receiver<Stop>,
    idle: Duration,
    app_data: &Path,
) {
    let backup = slot.start_background(app_data);
    let yielder = loop {
        match stopped.recv_timeout(Duration::from_secs(5)) {
            Ok(stop) => break stop.yielder,
            Err(RecvTimeoutError::Disconnected) => {
                if gate.claim_stop() {
                    break None;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                bound_start_log();
                // Claimed only with nothing admitted, in one step: no
                // request runs past this, and a yield's stop is never
                // reopened (review CODE-2 #2).
                if gate.claim_idle_stop(idle) {
                    break None;
                }
            }
        }
    };
    stop_sequence(&**slot, gate, lease, yielder);
    if let Some(backup) = backup {
        let _ = backup.join();
    }
}

fn stop_sequence<B: ServeBinding>(
    slot: &B,
    gate: &Gate,
    lease: lease::Lease,
    yielder: Option<YieldHandle>,
) {
    gate.set_progress("finishing requests");
    gate.settle(usize::from(yielder.is_some()));
    // Admitted requests have settled: stop the launch backup (and any
    // other background work) before the host and the Store go.
    slot.cancel_background();
    stop_host(slot, gate);
    lease.seal(yielder.as_ref().map(|yielder| yielder.id));
    if let Some(yielder) = yielder {
        #[cfg(any(test, feature = "test-hooks"))]
        gate.lifecycle_boundary(crate::endpoint::LifecycleBoundary::ReplyReady);
        let _ = yielder
            .verdict
            .send(Ok(ok(ReplyKind::Yield, json!({ "yielded": true }))));
        // The worker's bounded write, explicit shutdown, registry removal
        // and admission release precede this acknowledgement.
        #[cfg(any(test, feature = "test-hooks"))]
        gate.yielder_close_wait(&yielder.closed);
        let _ = yielder.closed.recv();
    }
    #[cfg(any(test, feature = "test-hooks"))]
    gate.lifecycle_boundary(crate::endpoint::LifecycleBoundary::BeforeLeaseRelease);
    slot.store().close();
    drop(lease);
}

/// Stop the host as retirement does, retrying while a draft cannot be
/// written; the stop's progress is what `owner.status` reports. No bound:
/// a stuck stop keeps this process the owner (§4.5).
fn stop_host<B: ServeBinding>(slot: &B, gate: &Gate) {
    gate.set_progress("stopping");
    let mut backoff = Duration::from_secs(1);
    loop {
        let Some(pause) = slot.stop_host_pass(&mut backoff) else {
            return;
        };
        if pause >= Duration::from_secs(1) {
            gate.set_progress("retrying: a crash draft could not be written");
        }
        bound_start_log();
        std::thread::sleep(pause);
    }
}

pub struct ServeOwner<B> {
    pub slot: Arc<B>,
    pub gate: Arc<Gate>,
    pub root: PathBuf,
    pub drafts: Drafts,
    pub stops: mpsc::Sender<Stop>,
}

#[derive(serde::Deserialize)]
struct YieldArgs {
    #[serde(default)]
    drafts: Option<Drafts>,
}

impl<B: ServeBinding> Handler for ServeOwner<B> {
    fn answer_request(
        &self,
        request: &Request,
        yielder: &mut YieldRequest,
    ) -> (Result<Value, ErrorBody>, After) {
        if request.verb != Verb::OwnerYield.name() {
            return (
                crate::verbs::answer_owner_verb(&*self.slot, request),
                After::Continue,
            );
        }
        let YieldArgs { drafts } = match crate::wire::read_object(request.args.clone()) {
            Ok(args) => args,
            Err(e) => return (Err(ErrorBody::new("bad-args", e, false)), After::Continue),
        };
        // Custody first: never yield into a namespace that cannot recover
        // this host's drafts (§3.5).
        if drafts.as_ref().is_some_and(|drafts| *drafts != self.drafts) {
            let mut body = ErrorBody::new(
                "refused",
                "the opening app keeps its crash drafts elsewhere",
                false,
            );
            body.detail = Some(json!({ "admitted": false, "reason": "draft-namespace" }));
            return (Err(body), After::Continue);
        }
        // One stop at a time: a second yield (or one racing the idle exit)
        // answers busy and ends its own admission, so the stop it would
        // wait for can settle (review CODE-2 #1).
        if !self.gate.claim_stop() {
            return (Err(crate::endpoint::busy()), After::Continue);
        }
        (yielder.stop(&self.stops), After::Close)
    }

    fn status(&self, gate: &Gate) -> Value {
        status_payload("serve", &self.root, gate.state())
    }
}

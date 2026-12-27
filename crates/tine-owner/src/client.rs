//! The command line's side of the owner protocol (CLI PROTOCOL §3.4, §4):
//! reaching the graph's owner (starting `tine serve` when nobody owns it),
//! and the app's handover from a `tine serve` that owns a graph it opens.

use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::lease::Claimed;
use crate::lock::OwnerLock;
use crate::namespace::{GraphPaths, Namespace};
use crate::verbs::Verb;
use crate::wire::{Drafts, ErrorBody};
use crate::OwnerError;

/// How long discovery waits for a started `tine serve` to answer.
const START_WAIT: Duration = Duration::from_secs(10);

/// A wedged owner must not hold a CLI process forever. Expiring this wait
/// never cancels admitted work, retries a write, or grants the owner lease.
pub(crate) const REPLY_WAIT: Duration = Duration::from_secs(60);

/// Why a call got no answer from the owner.
#[derive(Debug)]
pub enum Failure {
    /// The owner answered with an error.
    Owner(ErrorBody),
    /// No owner could be reached or became the owner.
    Reach(OwnerError),
    /// The connection broke after the request was sent: for a read, ask
    /// again; a write would be `uncertain` (§2.3).
    Lost(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Owner(body) => f.write_str(&body.message),
            Self::Reach(error) => error.fmt(f),
            Self::Lost(message) => f.write_str(message),
        }
    }
}

#[cfg(any(unix, windows))]
use local::dial_with;
#[cfg(any(unix, windows))]
pub use local::{dial, Conn};

#[cfg(any(unix, windows))]
mod local {
    use super::*;
    #[cfg(windows)]
    use crate::windows::Stream;
    use std::io::{self, BufRead, BufReader, Read};
    #[cfg(unix)]
    use std::os::unix::net::UnixStream as Stream;

    use crate::endpoint::IO_TIMEOUT;
    use crate::wire::{self, Hello, Reply, Request, PROTOCOL, REPLY_CAP, REQUEST_CAP};

    /// A connection to a graph's owner, past the handshake.
    pub struct Conn {
        reader: BufReader<Stream>,
        writer: Stream,
        next: u64,
        reply_wait: Duration,
    }

    /// Bound the whole frame, even when a peer keeps trickling partial data.
    /// A socket's read timeout alone restarts on every read.
    struct FrameReader<'a> {
        inner: &'a mut BufReader<Stream>,
        deadline: Instant,
    }

    impl FrameReader<'_> {
        fn set_remaining_frame_timeout(&self) -> io::Result<()> {
            let remaining = self.deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            self.inner.get_ref().set_read_timeout(Some(remaining))
        }
    }

    impl Read for FrameReader<'_> {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            self.set_remaining_frame_timeout()?;
            self.inner.read(bytes)
        }
    }

    impl BufRead for FrameReader<'_> {
        fn fill_buf(&mut self) -> io::Result<&[u8]> {
            self.set_remaining_frame_timeout()?;
            self.inner.fill_buf()
        }

        fn consume(&mut self, bytes: usize) {
            self.inner.consume(bytes);
        }
    }

    fn read_frame(
        reader: &mut BufReader<Stream>,
        cap: usize,
        bound: Duration,
    ) -> Result<Option<Vec<u8>>, wire::FrameError> {
        wire::read_frame(
            &mut FrameReader {
                inner: reader,
                deadline: Instant::now() + bound,
            },
            cap,
        )
    }

    /// The owner's hello names this protocol, this graph and an owner kind
    /// (§2.2); anything else is not the owner this client asked for.
    fn owner_hello_matches(hello: &Hello, root: &Path) -> Result<(), OwnerError> {
        if hello.protocol != PROTOCOL {
            return Err(OwnerError::Protocol(format!(
                "the graph's owner speaks protocol {}, this tine speaks {PROTOCOL}",
                hello.protocol
            )));
        }
        if hello.graph != root.display().to_string() {
            return Err(OwnerError::Mismatch(format!(
                "the endpoint serves {}, not {}",
                hello.graph,
                root.display()
            )));
        }
        if !matches!(hello.owner.as_deref(), Some("app" | "serve")) {
            return Err(OwnerError::Protocol(
                "the endpoint did not say what kind of owner it is".into(),
            ));
        }
        Ok(())
    }

    /// `Ok(None)`: no endpoint listens there (none, or a dead one's path).
    pub fn dial(socket: &Path, root: &Path) -> Result<Option<Conn>, OwnerError> {
        dial_with(socket, root, IO_TIMEOUT, None)
    }

    /// [`dial`] with the handshake bounded by `io` and each reply by
    /// `replies` (`None`: the ordinary 60 s reply deadline).
    pub(crate) fn dial_with(
        socket: &Path,
        root: &Path,
        io: Duration,
        replies: Option<Duration>,
    ) -> Result<Option<Conn>, OwnerError> {
        #[cfg(windows)]
        let stream = match Stream::connect_checked(socket, io)? {
            Some(stream) => stream,
            None => return Ok(None),
        };
        #[cfg(unix)]
        let stream = match Stream::connect(socket) {
            Ok(stream) => stream,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                ) =>
            {
                return Ok(None)
            }
            Err(e) => {
                return Err(OwnerError::Start(format!(
                    "cannot connect to {}: {e}",
                    socket.display()
                )))
            }
        };
        let bound = io;
        let io = |e: std::io::Error| OwnerError::Start(format!("the owner's endpoint failed: {e}"));
        stream.set_read_timeout(Some(bound)).map_err(io)?;
        stream.set_write_timeout(Some(bound)).map_err(io)?;
        let mut reader = BufReader::new(stream.try_clone().map_err(io)?);
        let mut writer = stream;
        let hello = Hello {
            tine: "cli".into(),
            protocol: PROTOCOL,
            version: env!("CARGO_PKG_VERSION").into(),
            graph: root.display().to_string(),
            owner: None,
        };
        wire::write_frame(&mut writer, &hello).map_err(io)?;
        let line = match read_frame(&mut reader, REQUEST_CAP, bound) {
            Ok(Some(line)) => line,
            // An owner that closed at once is stopping: like no endpoint.
            Ok(None) | Err(_) => return Ok(None),
        };
        if let Ok(hello) = wire::read_line::<Hello>(&line) {
            if hello.tine == "owner" {
                owner_hello_matches(&hello, root)?;
                return Ok(Some(Conn {
                    reader,
                    writer,
                    next: 1,
                    reply_wait: replies.unwrap_or(REPLY_WAIT),
                }));
            }
        }
        let reply = wire::read_line::<Reply>(&line).ok();
        let error = reply.and_then(|reply| reply.error);
        Err(match error {
            Some(body) if body.code == "owner-mismatch" => OwnerError::Mismatch(body.message),
            Some(body) => OwnerError::Protocol(body.message),
            None => OwnerError::Protocol("the endpoint did not answer as a Tine owner".into()),
        })
    }

    impl Conn {
        /// One request and its reply.
        pub fn call(&mut self, verb: &str, args: Value) -> Result<Value, Failure> {
            let id = self.next;
            self.next += 1;
            let request = Request {
                id,
                verb: verb.into(),
                args,
            };
            wire::write_frame(&mut self.writer, &request)
                .map_err(|e| Failure::Lost(e.to_string()))?;
            let line = match read_frame(&mut self.reader, REPLY_CAP, self.reply_wait) {
                Ok(Some(line)) => line,
                Ok(None) => return Err(Failure::Lost("the owner closed the connection".into())),
                Err(e) => return Err(Failure::Lost(format!("{e:?}"))),
            };
            let reply: Reply = wire::read_line(&line)
                .map_err(|e| Failure::Lost(format!("unreadable reply: {e}")))?;
            // One request at a time per connection (§2.3): the reply is this
            // request's, or the connection is not the protocol's.
            if reply.id != id {
                return Err(Failure::Lost(format!(
                    "a reply to request {} arrived for request {id}",
                    reply.id
                )));
            }
            match (reply.ok, reply.error) {
                (_, Some(error)) => Err(Failure::Owner(error)),
                (Some(ok), None) => Ok(ok),
                (None, None) => Err(Failure::Lost("an empty reply".into())),
            }
        }

        pub(crate) fn shutdown(&self) {
            let _ = self.writer.shutdown(std::net::Shutdown::Both);
        }
    }

    #[cfg(all(test, unix))]
    mod tests {
        use super::*;
        use std::io::Write;

        #[test]
        fn reply_deadline_covers_silence_and_a_trickling_partial_frame() {
            for trickle in [false, true] {
                let (reader, mut writer) = Stream::pair().unwrap();
                let (stop, stopped) = std::sync::mpsc::channel();
                let (done, finished) = std::sync::mpsc::channel();
                let worker = std::thread::spawn(move || {
                    writer
                        .set_write_timeout(Some(Duration::from_secs(1)))
                        .unwrap();
                    while matches!(
                        stopped.recv_timeout(Duration::from_millis(20)),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                    ) {
                        if trickle && writer.write_all(b" ").is_err() {
                            break;
                        }
                    }
                    done.send(()).unwrap();
                });
                let start = Instant::now();
                let mut reader = BufReader::new(reader);
                assert!(matches!(
                    read_frame(&mut reader, REPLY_CAP, Duration::from_millis(100)),
                    Err(wire::FrameError::Io(_))
                ));
                stop.send(()).unwrap();
                finished.recv_timeout(Duration::from_secs(2)).unwrap();
                worker.join().unwrap();
                assert!(start.elapsed() < Duration::from_secs(2));
            }
        }
    }
}

/// Reach `root`'s owner, starting `tine serve` when nobody answers (§3.4).
pub fn connect(root: &Path) -> Result<Conn, OwnerError> {
    let paths = Namespace::resolve()?.graph(root)?;
    crate::namespace::check_socket_path(&paths.socket)?;
    if let Some(conn) = dial(&paths.socket, root)? {
        return Ok(conn);
    }
    spawn_serve(root, &paths)?;
    let deadline = Instant::now() + START_WAIT;
    let mut pause = Duration::from_millis(100);
    loop {
        std::thread::sleep(pause);
        if let Some(conn) = dial(&paths.socket, root)? {
            return Ok(conn);
        }
        if Instant::now() >= deadline {
            break;
        }
        pause = (pause * 2).min(Duration::from_secs(2));
    }
    // Who holds the graph decides what went wrong (§3.4 step 4).
    match OwnerLock::try_take(&paths.lock, "probe")? {
        Some(_free) => Err(OwnerError::Start(format!(
            "`tine serve` did not start; its log is {}",
            paths.start_log.display()
        ))),
        None => Err(OwnerError::Start(
            "the graph is open in Tine but its command endpoint is unavailable".into(),
        )),
    }
}

/// Reach `root`'s owner if one answers; never starts one.
pub(crate) fn connect_existing(root: &Path) -> Result<Option<Conn>, OwnerError> {
    let paths = Namespace::resolve()?.graph(root)?;
    crate::namespace::check_socket_path(&paths.socket)?;
    dial(&paths.socket, root)
}

/// Start `tine serve <root>` detached from this terminal, its output to the
/// graph's bounded start log (last run only).
fn spawn_serve(root: &Path, paths: &GraphPaths) -> Result<(), OwnerError> {
    let start = |e: std::io::Error| OwnerError::Start(format!("cannot start `tine serve`: {e}"));
    let exe = std::env::current_exe().map_err(start)?;
    // Emptied (last run only), then appended to, so serve can bound it while
    // it runs by truncating it (`serve::bound_start_log`, §3.4).
    std::fs::File::create(&paths.start_log).map_err(start)?;
    let log = std::fs::OpenOptions::new()
        .append(true)
        .open(&paths.start_log)
        .map_err(start)?;
    let mut command = std::process::Command::new(exe);
    command
        .arg("serve")
        .arg(root)
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone().map_err(start)?)
        .stderr(log);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own session: closing the terminal does not stop the owner.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
        crate::windows::detach_stdio().map_err(start)?;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    command.spawn().map_err(start)?;
    Ok(())
}

// A deadline stops the caller's wait, but cannot stop a Unix connect blocked
// behind a wedged listener. Keep this endpoint reserved until BOTH the attempt
// and every detached yield/status worker have finished. Repeated fallback
// retries (including a replacement binding) cannot accumulate I/O workers.
static HANDOVER_FLIGHTS: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();

struct HandoverFlight(PathBuf);

impl HandoverFlight {
    fn reserve(socket: &Path) -> Option<Arc<Self>> {
        let mut flights = HANDOVER_FLIGHTS.get_or_init(Mutex::default).lock().unwrap();
        flights
            .insert(socket.to_owned())
            .then(|| Arc::new(Self(socket.to_owned())))
    }
}

impl Drop for HandoverFlight {
    fn drop(&mut self) {
        HANDOVER_FLIGHTS
            .get()
            .unwrap()
            .lock()
            .unwrap()
            .remove(&self.0);
    }
}

/// The app's handover (§4): ask the `tine serve` owning `root` to yield,
/// then take the lock itself once serve has exited (the reply is never
/// permission). Waits up to `bound`, reporting serve's progress.
pub fn take_over(
    root: &Path,
    paths: &GraphPaths,
    drafts: Drafts,
    bound: Duration,
    mut waiting: impl FnMut(&str),
    mut unavailable: impl FnMut(&OwnerError),
) -> Result<Option<Claimed>, String> {
    let flight = HandoverFlight::reserve(&paths.socket).ok_or_else(|| {
        "The previous owner handover is still waiting for the command line to respond. Try again in a moment.".to_owned()
    })?;
    let deadline = Instant::now() + bound;
    let (answer, answered) = std::sync::mpsc::channel();
    {
        let socket = paths.socket.clone();
        let root = root.to_owned();
        let flight = flight.clone();
        let spawned = std::thread::Builder::new()
            .name("tine-owner-yield".into())
            .spawn(move || {
                let _flight = flight;
                let result = match dial(&socket, &root) {
                    Ok(Some(mut conn)) => conn
                        .call(Verb::OwnerYield.name(), json!({ "drafts": drafts }))
                        .map(|_| ()),
                    Ok(None) => Ok(()),
                    Err(error) => Err(Failure::Reach(error)),
                };
                let _ = answer.send(result);
            });
        if spawned.is_err() {
            return Err("cannot ask the command line's owner to yield".into());
        }
    }
    let mut progress = String::from("stopping");
    let mut reported = Instant::now() - Duration::from_secs(1);
    // At most one status probe in flight, off this loop: a serve wedged
    // before `accept` can hold even `connect`, never the deadline (§4.5,
    // review CODE-2 #5).
    let mut probe: Option<std::sync::mpsc::Receiver<Option<String>>> = None;
    loop {
        match OwnerLock::try_take(&paths.lock, "app") {
            Ok(Some(lock)) => return Ok(Some(Claimed::from_lock(lock, paths.clone()))),
            Ok(None) => {}
            Err(error) => {
                unavailable(&error);
                return Ok(None);
            }
        }
        if let Ok(Err(failure)) = answered.try_recv() {
            match failure {
                Failure::Owner(body) if body.code == "refused" => {
                    return Err(refusal_text(&body));
                }
                // Lost or unreachable: serve may be exiting; keep polling.
                _ => {}
            }
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "Tine's command line is still finishing its work on this graph ({progress}). \
                 Try again in a moment, or stop it with `{} serve --stop {}`.",
                crate::command_name(),
                root.display()
            ));
        }
        if let Some(pending) = &probe {
            match pending.try_recv() {
                Ok(state) => {
                    progress = state.unwrap_or(progress);
                    probe = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => probe = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if reported.elapsed() >= Duration::from_secs(1) {
            reported = Instant::now();
            if probe.is_none() {
                probe = probe_status(&paths.socket, root, &flight);
            }
            waiting(&progress);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn refusal_text(body: &ErrorBody) -> String {
    let reason = body
        .detail
        .as_ref()
        .and_then(|detail| detail.get("reason"))
        .and_then(Value::as_str)
        .unwrap_or("");
    match reason {
        "draft-namespace" => format!(
            "Tine's command line owns this graph with a different \
            application-data directory, so its unsaved work could not be recovered here. \
            Stop it with `{} serve --stop`, then open the graph again.",
            crate::command_name()
        ),
        "app-owner" => app_owner_refusal(),
        _ => body.message.clone(),
    }
}

pub(crate) fn app_owner_refusal() -> String {
    "graph-app-owner".into()
}

/// Probe the owner's state on a thread of its own; its answer (or `None`)
/// arrives on the returned channel. A probe stuck in `connect` stays stuck
/// only until the owner closes its listener.
fn probe_status(
    socket: &Path,
    root: &Path,
    flight: &Arc<HandoverFlight>,
) -> Option<std::sync::mpsc::Receiver<Option<String>>> {
    let (answer, answered) = std::sync::mpsc::channel();
    let (socket, root) = (socket.to_owned(), root.to_owned());
    let flight = flight.clone();
    std::thread::Builder::new()
        .name("tine-owner-status".into())
        .spawn(move || {
            let _flight = flight;
            let _ = answer.send(status(&socket, &root, Duration::from_secs(2)));
        })
        .ok()
        .map(|_| answered)
}

#[cfg(test)]
mod handover_flight_tests {
    use super::*;

    #[test]
    fn owner_reservation_outlives_the_attempt_and_each_worker() {
        let data = tempfile::tempdir().unwrap();
        let socket = data.path().join("owner.sock");
        let attempt = HandoverFlight::reserve(&socket).unwrap();
        let yield_worker = attempt.clone();
        let status_worker = attempt.clone();
        drop(attempt);
        assert!(HandoverFlight::reserve(&socket).is_none());
        drop(yield_worker);
        assert!(
            HandoverFlight::reserve(&socket).is_none(),
            "status alone still blocks another attempt"
        );
        drop(status_worker);
        assert!(HandoverFlight::reserve(&socket).is_some());
        assert!(!HANDOVER_FLIGHTS
            .get()
            .unwrap()
            .lock()
            .unwrap()
            .contains(&socket));
    }
}

/// The owner's `owner.status` state, if one answers within `bound` (each
/// of the handshake and the reply).
fn status(socket: &Path, root: &Path, bound: Duration) -> Option<String> {
    let mut conn = dial_with(socket, root, bound, Some(bound)).ok()??;
    let status = conn.call(Verb::OwnerStatus.name(), Value::Null).ok()?;
    conn.shutdown();
    status
        .get("state")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

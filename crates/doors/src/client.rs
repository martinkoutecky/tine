//! The command line as a client: finds who holds the graph, starts `tine serve` if nobody does, asks (N2).
use crate::commands::{self, Call};
use crate::holder::{PATIENCE, READY, drawers};
use crate::socket::{self, Stream};
use crate::wire::{Answer, Begun, Code, Failure, Reply, Request, hear, say};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{self, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// So many holders may take a wish and go without an answer. It may be the wish that breaks them down.
const HOLDERS: u32 = 3;

/// A holder that goes while it works is followed by another (N3): the same wish is sent to that one, so it is done once.
pub(crate) fn ask(graph: &Path, call: Call) -> Answer {
    if let Some(answer) = commands::if_nobody_has(graph, &call) {
        return ask_if_there(graph, &call)?.unwrap_or(Ok(answer));
    }
    let (mut begun, mut taken) = (None, 0);
    let mut until = Instant::now() + PATIENCE;
    loop {
        let stream = match find(graph) {
            Ok(Some(stream)) => stream,
            Ok(None) if Instant::now() < until => {
                sleep(Duration::from_millis(10));
                continue;
            }
            Ok(None) => return not_done(begun, Failure::new(Code::Busy, "whoever has the graph does not answer")),
            Err(failure) => return not_done(begun, failure),
        };
        let answer = talk(stream, &call, begun.clone(), |now| {
            begun = Some(now);
            taken += 1;
        });
        match answer {
            Some(answer) => return answer,
            None if taken < HOLDERS && Instant::now() < until => sleep(Duration::from_millis(10)),
            None => return not_done(begun, Failure::new(Code::Busy, "whoever has the graph ends again and again")),
        }
        until = until.max(Instant::now() + PATIENCE / 2);
    }
}

/// Once a wish was sent, "nothing was changed" can't be said any more.
fn not_done(begun: Option<Begun>, failure: Failure) -> Answer {
    Err(match begun {
        None => failure,
        Some(_) => {
            Failure::new(Code::Uncertain, "the connection was lost after it was sent; read before you try again")
        }
    })
}

/// `None`: the connection has ended without an answer. `begun`: the holder takes the wish now.
fn talk(mut stream: Stream, call: &Call, again: Option<Begun>, mut begun: impl FnMut(Begun)) -> Option<Answer> {
    let call = call.clone();
    let request = match again {
        Some(begun) => Request::Again { begun, call },
        None => Request::Do(call),
    };
    say(&mut stream, &request).ok()?;
    let mut replies = BufReader::new(stream);
    loop {
        match hear(&mut replies).ok()?? {
            Reply::Begun(now) => begun(now),
            Reply::Done(answer) => return Some(answer),
            Reply::Opened | Reply::Yours | Reply::Stopped(_) => return None,
        }
    }
}

/// `None`: somebody has it but does not listen yet, or no longer.
fn find(graph: &Path) -> Result<Option<Stream>, Failure> {
    let there =
        || drawers().map(|drawers| store::outside::address(graph, &drawers).as_deref().and_then(socket::connect));
    if let Some(stream) = there()? {
        return Ok(Some(stream));
    }
    start_serve(graph)?;
    there()
}

/// `tine serve --stop`: answers when everything is saved and the graph let go.
pub(crate) fn stop(graph: &Path) -> Result<(), Failure> {
    let there = store::outside::address(graph, &drawers()?).as_deref().and_then(socket::connect);
    let Some(mut stream) = there else { return Ok(()) };
    let asked = say(&mut stream, &Request::Stop);
    match asked.and_then(|()| hear(&mut BufReader::new(stream))) {
        Ok(Some(Reply::Stopped(false))) => {
            Err(Failure::new(Code::Busy, "the app has this graph; it lets it go when its last window is closed"))
        }
        _ => Ok(()), // also if it has ended meanwhile
    }
}

/// Asks whoever has the graph; if nobody has it, nobody is started.
fn ask_if_there(graph: &Path, call: &Call) -> Result<Option<Answer>, Failure> {
    let address = store::outside::address(graph, &drawers()?);
    let there = address.as_deref().and_then(socket::connect);
    Ok(there.and_then(|stream| talk(stream, call, None, |_| {})))
}

/// Answers when it listens, or has found that somebody else has the graph.
fn start_serve(graph: &Path) -> Result<(), Failure> {
    let failed = |e: std::io::Error| Failure::new(Code::NotReached, format!("tine serve: {e}"));
    let mut serve = process::Command::new(match std::env::var_os("TINE_STARTED_AS").filter(|file| !file.is_empty()) {
        Some(file) => file.into(), // the single file for Linux: what lies in it is there only as long as this start (tools/package/AppRun)
        None => std::env::current_exe().map_err(failed)?,
    });
    serve.arg("serve").arg(graph).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut serve, 0); // Ctrl+C ends the command, not `serve`
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut serve, 0x0800_0200); // the same, and no window of its own
    let mut serve = serve.spawn().map_err(failed)?;
    let mut line = String::new();
    if let Some(out) = serve.stdout.take() {
        BufReader::new(out).read_line(&mut line).map_err(failed)?;
    }
    if line.trim() == READY {
        return Ok(());
    }
    let ended = serve.wait_with_output().map_err(failed)?;
    match ended.status.code() {
        Some(4) => Ok(()), // busy: somebody else was quicker
        code => {
            let said = String::from_utf8_lossy(&ended.stderr);
            let message = said.trim().strip_prefix("tine: internal: ").unwrap_or(said.trim());
            Err(Failure::new(if code == Some(7) { Code::NotSafe } else { Code::NotReached }, message))
        }
    }
}

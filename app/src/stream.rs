//! Sound and video for WebKitGTK. Its media backend opens http, https and blob and nothing else (`webKitWebSrcGetProtocols`, 2.50.6),
//! so what plays can't come by `tine-file:`, as pictures and PDFs do; a blob would hold the whole file in memory. So on Linux, from the
//! first recording shown, the app listens on 127.0.0.1. Whoever asks there must name
//! - a way of 192 random bits, made by the window for one version of one recording that it shows, and gone with it (24-pdf.md, "Players");
//! - the origin of our own pages, which no page in a browser can say of itself; and this very host, against a name that leads here.
//!
//! The page that holds a player of another site comes from here, too: a site may ask which page it is held by (YouTube plays for none
//! that doesn't say), and only one with an address of the web says so. It is the same for everybody, and nobody's words are in it.
//!
//! What is sent goes by the same door as every file of the graph, in pieces, each only if the file is still that version.
use crate::graphs::Own;
use doors::{File, NoFile, Stretch, Windows};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::Duration;
use tauri::{AppHandle, Manager, State, Webview};

/// Bytes read at once: a player that waits holds as much.
const PIECE: u64 = 256 << 10;
/// Whoever comes when so many are served is turned away: the web view asks again, and nobody else fills the memory.
const MOST: usize = 64;
const PLAYER: &str = "/player.html";

#[derive(Clone)]
struct Way {
    window: String,
    /// Those of the graph whose file it is; held by nobody here, as it may close while something plays.
    windows: Weak<Windows>,
    /// As `Windows::file` takes it.
    address: String,
}

#[derive(Default)]
struct Ways(Mutex<HashMap<String, Way>>);

impl Ways {
    fn with<T>(&self, does: impl FnOnce(&mut HashMap<String, Way>) -> T) -> T {
        does(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
    fn get(&self, key: &str) -> Option<Way> {
        self.with(|ways| ways.get(key).cloned())
    }
}

struct Server {
    ways: Arc<Ways>,
    port: u16,
}

/// `None` in it: this computer lets nobody listen. Then nothing plays here, and the system's player is offered.
#[derive(Default)]
pub(crate) struct Streams(OnceLock<Option<Server>>);

impl Streams {
    /// `None` in a system whose web view gives our own pages an address of the web, or where nobody may listen.
    pub(crate) fn player_page(&self, app: &AppHandle) -> Option<tauri::Url> {
        let server = self.server(app).filter(|_| crate::OURS.starts_with("tauri:"))?;
        format!("http://127.0.0.1:{}{PLAYER}", server.port).parse().ok()
    }

    fn server(&self, app: &AppHandle) -> Option<&Server> {
        self.0.get_or_init(|| listen(app).ok()).as_ref()
    }

    pub(crate) fn closed(&self, window: &str) {
        if let Some(Some(server)) = self.0.get() {
            server.ways.with(|ways| ways.retain(|_, way| way.window != window));
        }
    }
}

/// Where the player gets this from. `address`: of `core.file`; `None`: `key` is no longer needed.
#[tauri::command]
pub(crate) fn media_route(
    webview: Webview,
    windows: Own,
    streams: State<'_, Streams>,
    key: String,
    address: Option<String>,
) -> Result<Option<String>, String> {
    if !cfg!(target_os = "linux") {
        return Ok(address);
    }
    let Some(server) = streams.server(webview.app_handle()) else {
        return Ok(address);
    };
    let window = webview.label().to_owned();
    let Some(address) = address else {
        server.ways.with(|ways| ways.retain(|name, way| *name != key || way.window != window));
        return Ok(None);
    };
    let url = tauri::Url::parse(&address).map_err(|e| e.to_string())?;
    if url.scheme() != "tine-file" {
        return Err("no file of the graph".into());
    }
    let address = format!("{}?{}", url.path(), url.query().ok_or("no version")?);
    server.ways.with(|ways| ways.insert(key.clone(), Way { window, windows: Arc::downgrade(&windows), address }));
    Ok(Some(format!("http://127.0.0.1:{}/{key}", server.port)))
}

fn listen(app: &AppHandle) -> io::Result<Server> {
    let socket = TcpListener::bind(("127.0.0.1", 0))?;
    let port = socket.local_addr()?.port();
    let ways = Arc::new(Ways::default());
    let (known, app) = (ways.clone(), app.clone());
    std::thread::spawn(move || {
        let served = Arc::new(AtomicUsize::new(0));
        for client in socket.incoming() {
            let Ok(client) = client else {
                std::thread::sleep(Duration::from_millis(100)); // no more files may be open: not a loop that burns
                continue;
            };
            if served.load(Relaxed) >= MOST {
                continue;
            }
            served.fetch_add(1, Relaxed);
            let (ways, served, app) = (known.clone(), served.clone(), app.clone());
            std::thread::spawn(move || {
                let _ = serve(client, &ways, &app);
                served.fetch_sub(1, Relaxed);
            });
        }
    });
    Ok(Server { ways, port })
}

/// One request, one answer. A player that is paused takes nothing for as long as it likes: there is no limit for writing, and what
/// waits here ends when the web view closes its side.
fn serve(mut client: TcpStream, ways: &Ways, app: &AppHandle) -> io::Result<()> {
    client.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut read = Vec::new();
    let mut more = [0; 4096];
    while !read.windows(4).any(|end| end == b"\r\n\r\n") {
        let count = client.read(&mut more)?;
        if count == 0 || read.len() > 16 << 10 {
            return Ok(());
        }
        read.extend_from_slice(&more[..count]);
    }
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut request = httparse::Request::new(&mut headers);
    if !matches!(request.parse(&read), Ok(httparse::Status::Complete(_))) {
        return Ok(());
    }
    let said = |name: &str| {
        let header = request.headers.iter().find(|h| h.name.eq_ignore_ascii_case(name))?;
        std::str::from_utf8(header.value).ok()
    };
    let (is_here, path) = (said("host") == Some(&client.local_addr()?.to_string()), request.path.unwrap_or_default());
    if is_here
        && (path == PLAYER || path.starts_with("/assets/"))
        && let Some(own) = app.asset_resolver().get(path.into())
    {
        let (kind, length) = (own.mime_type, own.bytes.len());
        write!(
            client,
            "HTTP/1.1 200 OK\r\nConnection: close\r\nX-Frame-Options: DENY\r\nContent-Type: {kind}\r\nContent-Length: {length}\r\n\r\n"
        )?;
        return client.write_all(&own.bytes);
    }
    let is_ours = is_here && said("origin") == Some(crate::OURS);
    let key = path.strip_prefix('/').unwrap_or_default();
    let way = ways.get(key).filter(|_| is_ours);
    let (Some(Way { windows, address, .. }), Some(method @ ("GET" | "HEAD"))) = (way, request.method) else {
        return client.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    };
    let common =
        format!("Connection: close\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: {}\r\n", crate::OURS);
    let range = said("range");
    let Stretch { kind, mut from, end, size } =
        match windows.upgrade().map_or(Err(NoFile::Nothing), |windows| windows.stretch(&address, range)) {
            Ok(stretch) => stretch,
            Err(why) => {
                let status = match why {
                    NoFile::Nothing => "404 Not Found\r\n".to_owned(),
                    NoFile::Beyond(size) => format!("416 Range Not Satisfiable\r\nContent-Range: bytes */{size}\r\n"),
                };
                return write!(client, "HTTP/1.1 {status}{common}Content-Length: 0\r\n\r\n");
            }
        };
    // All that was asked for is announced: the player takes the end of a shorter answer for the end of the recording.
    let status = match range {
        Some(_) => format!("206 Partial Content\r\nContent-Range: bytes {from}-{}/{size}", end - 1),
        None => "200 OK".to_owned(),
    };
    write!(
        client,
        "HTTP/1.1 {status}\r\n{common}Accept-Ranges: bytes\r\nX-Content-Type-Options: nosniff\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\r\n",
        end - from
    )?;
    while method == "GET" && from < end && ways.get(key).is_some() {
        let piece = format!("bytes={from}-{}", end.min(from + PIECE) - 1);
        let file = windows.upgrade().map(|windows| windows.file(&address, Some(&piece)));
        let Some(Ok(File { bytes, .. })) = file else { break }; // another version by now, or the graph is closed
        client.write_all(&bytes)?;
        from += bytes.len() as u64;
    }
    Ok(())
}

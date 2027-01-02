//! The files a window may see by an address of its own: only to be read, whole or in parts (N15). An address holds the size and
//! the time of its file, so a file that has changed has another one, and no two parts are ever of two versions.
use crate::ToWindow;
use authority::{Part, Running, Sender, Touched};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::UNIX_EPOCH;

/// Whoever asks for a part of a file gets no more than this at once, and asks again.
pub(crate) const MOST: u64 = 4 << 20;

/// What the web view is given for an address.
#[derive(Debug, PartialEq, Eq)]
pub struct File {
    pub kind: &'static str,
    pub bytes: Vec<u8>,
    /// Only a part was asked for: it begins here.
    pub from: Option<u64>,
    /// Of the whole.
    pub size: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum NoFile {
    /// There is none at this address, or it is none for a window, or too large to be given whole.
    Nothing,
    /// It ends before the part begins; its size.
    Beyond(u64),
}

/// `address`: what stands in it behind the host, the way from the graph's folder with `%` signs, and behind a `?` which version
/// of the file is meant. `range`: the header of that name.
pub(crate) fn file(graph: &Running, address: &str, range: Option<&str>) -> Result<File, NoFile> {
    if !address.contains('?') {
        return picture_as_it_is(graph, address).ok_or(NoFile::Nothing);
    }
    let Asked { file, kind, version, size } = Asked::of(address).ok_or(NoFile::Nothing)?;
    let part = match range {
        Some(range) => Some(part_of(range, size).ok_or(NoFile::Beyond(size))?),
        None => None,
    };
    let (from, length) = part.unwrap_or((0, size));
    let is_it = |part: &Part| version_of(part) == version && part.bytes.len() as u64 == length;
    let Part { bytes, .. } = graph.part(&file, from, length).filter(is_it).ok_or(NoFile::Nothing)?;
    Ok(File { kind, bytes, from: part.map(|(from, _)| from), size })
}

/// For an address that the user has written himself, in his styles, and so without a version: whole, as the file is now.
fn picture_as_it_is(graph: &Running, address: &str) -> Option<File> {
    let file = decoded(address.strip_prefix('/')?)?;
    let kind = page::file_type(&file).filter(|_| page::picture_type(&file).is_some())?;
    let Part { bytes, size, .. } = graph.part(&file, 0, u64::MAX)?;
    Some(File { kind, bytes, from: None, size })
}

/// What an address of a file says by itself.
struct Asked<'a> {
    file: String,
    kind: &'static str,
    version: &'a str,
    size: u64,
}

impl<'a> Asked<'a> {
    fn of(address: &'a str) -> Option<Self> {
        let (path, version) = address.strip_prefix('/')?.split_once('?')?;
        let file = decoded(path)?;
        let kind = page::file_type(&file)?;
        let size = version.split_once('-')?.0.parse().ok()?;
        Some(Self { file, kind, version, size })
    }
}

/// What is to be sent of a recording, piece by piece, as long as it is asked for.
#[derive(Debug, PartialEq, Eq)]
pub struct Stretch {
    pub kind: &'static str,
    pub from: u64,
    /// Behind the last byte.
    pub end: u64,
    /// Of the whole.
    pub size: u64,
}

/// As `file`, for one who sends all that was asked for: nothing is read yet.
pub(crate) fn stretch(graph: &Running, address: &str, range: Option<&str>) -> Result<Stretch, NoFile> {
    let Asked { file, kind, version, size } = Asked::of(address).ok_or(NoFile::Nothing)?;
    let (from, end) = match range {
        Some(range) => bounds(range, size).ok_or(NoFile::Beyond(size))?,
        None => (0, size),
    };
    graph.part(&file, 0, 0).filter(|part| version_of(part) == version).ok_or(NoFile::Nothing)?;
    Ok(Stretch { kind, from, end, size })
}

/// Where the part begins and how long it is. Of several parts the first is given, as anybody may who answers.
pub(crate) fn part_of(range: &str, size: u64) -> Option<(u64, u64)> {
    let (from, end) = bounds(range, size)?;
    Some((from, (end - from).min(MOST)))
}

/// Where it begins, and behind its last byte.
fn bounds(range: &str, size: u64) -> Option<(u64, u64)> {
    let (from, to) = range.trim().strip_prefix("bytes=")?.split(',').next()?.trim().split_once('-')?;
    let (from, end) = match (from.parse::<u64>().ok(), to.parse::<u64>().ok()) {
        (Some(from), Some(to)) if to >= from => (from, size.min(to.saturating_add(1))),
        (Some(from), None) if to.is_empty() => (from, size),
        (None, Some(last)) if from.is_empty() => (size.saturating_sub(last), size),
        _ => return None,
    };
    (from < end).then_some((from, end))
}

/// It stands in addresses.
fn version_of(part: &Part) -> String {
    version_from(part.size, part.time)
}

pub(crate) fn version_from(size: u64, time: std::time::SystemTime) -> String {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("{size}-{}", since.as_nanos())
}

/// Current version token of a graph asset file for `tine-file://`, if it exists and is allowed.
pub(crate) fn version(graph: &Running, file: &str) -> Option<String> {
    page::file_type(file).and_then(|_| graph.part(file, 0, 0)).map(|part| version_of(&part))
}

/// Where a picture of the graph lies and what it is, for whoever copies it: only one that a window may show.
pub(crate) fn picture(graph: &Running, folder: &Path, file: &str) -> Option<(PathBuf, &'static str)> {
    let kind = page::picture_type(file)?;
    version(graph, file)?;
    Some((store::outside::file_in(folder, file)?, kind))
}

/// Tells windows how the files they show stand, by a thread of its own, as a drive may be slow.
pub(crate) struct Looks(mpsc::Sender<Look>);

enum Look {
    Shown { by: Sender, file: String, to: mpsc::Sender<ToWindow> },
    ShownNoMore { by: Sender, file: String },
    Gone(Sender),
    Touched(Touched),
}

struct Shown {
    to: mpsc::Sender<ToWindow>,
    /// What was told last; `None`: nothing yet.
    told: Option<Option<String>>,
}

impl Looks {
    pub(crate) fn of(graph: &Running) -> Self {
        let (tell, come) = mpsc::channel();
        let touched = graph.touched();
        let on = tell.clone();
        thread::spawn(move || touched.into_iter().all(|t| on.send(Look::Touched(t)).is_ok()));
        let graph = graph.clone();
        thread::spawn(move || looks(&graph, &come));
        Looks(tell)
    }

    /// Answered by `ToWindow::File`, now and whenever it is otherwise, until it is shown no more.
    pub(crate) fn shown(&self, by: Sender, file: String, to: mpsc::Sender<ToWindow>) {
        let _ = self.0.send(Look::Shown { by, file, to });
    }
    pub(crate) fn shown_no_more(&self, by: Sender, file: String) {
        let _ = self.0.send(Look::ShownNoMore { by, file });
    }
    pub(crate) fn has_gone(&self, by: Sender) {
        let _ = self.0.send(Look::Gone(by));
    }
}

fn looks(graph: &Running, come: &Receiver<Look>) {
    let mut shown: HashMap<String, HashMap<Sender, Shown>> = HashMap::new();
    for look in come {
        let files = match look {
            Look::Shown { by, file, to } => {
                shown.entry(file.clone()).or_default().insert(by, Shown { to, told: None });
                HashSet::from([file])
            }
            Look::ShownNoMore { by, file } => {
                if let Some(all) = shown.get_mut(&file) {
                    all.remove(&by);
                }
                shown.retain(|_, all| !all.is_empty());
                continue;
            }
            Look::Gone(by) => {
                shown.retain(|_, all| {
                    all.remove(&by);
                    !all.is_empty()
                });
                continue;
            }
            Look::Touched(Touched::File(file)) => HashSet::from([file]),
            Look::Touched(Touched::Any) => shown.keys().cloned().collect(),
        };
        for file in files {
            let Some(all) = shown.get_mut(&file) else { continue };
            let is = page::file_type(&file).and_then(|_| graph.part(&file, 0, 0)).map(|part| version_of(&part));
            let told = all.iter().find(|(_, one)| one.told.as_ref() != Some(&is)).map(|(by, _)| *by);
            if let Some(by) = told.filter(|_| is.is_none() && graph.is_missing(&file)) {
                graph.is_missed(by, file.clone()); // should it come back, that is heard as of any file
            }
            for one in all.values_mut().filter(|one| one.told.as_ref() != Some(&is)) {
                one.told = Some(is.clone());
                let _ = one.to.send(ToWindow::File { file: file.clone(), version: is.clone() });
            }
        }
    }
}

/// A text written with `%` signs. `None`: a sign is broken, or it is no text.
pub fn decoded(address: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(address.len());
    let mut parts = address.split('%');
    bytes.extend(parts.next()?.bytes());
    for part in parts {
        bytes.push(u8::from_str_radix(part.get(..2)?, 16).ok()?);
        bytes.extend(part[2..].bytes());
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)] // the test puts files where the store finds them
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_part_ends_with_its_file() {
        let cases = [
            ("bytes=0-", Some((0, 10))),
            ("bytes=3-5", Some((3, 3))),
            ("bytes=3-99, 0-1", Some((3, 7))),
            ("bytes=-4", Some((6, 4))),
            ("bytes=-40", Some((0, 10))),
            ("bytes=10-", None),
            ("bytes=5-3", None),
            ("bytes=-0", None),
            ("bytes=a-", None),
            ("lines=0-1", None),
        ];
        for (range, part) in cases {
            assert_eq!(part_of(range, 10), part, "{range}");
        }
        assert_eq!(part_of("bytes=1-", MOST * 3), Some((1, MOST)));
    }

    #[test]
    fn only_pictures_of_the_graph() {
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-files");
        let folder = target.join(std::process::id().to_string());
        let (graph, drawers) = (folder.join("graph"), folder.join("drawers"));
        for folder in ["assets/a", "pages"] {
            std::fs::create_dir_all(graph.join(folder)).unwrap();
        }
        std::fs::create_dir_all(&drawers).unwrap();
        for path in
            ["graph/assets/a/ž b.PNG", "graph/assets/x.html", "graph/assets/x.xhtml", "graph/pages/a.png", "a.png"]
        {
            std::fs::write(folder.join(path), "x").unwrap();
        }
        #[allow(clippy::disallowed_types)] // create a sparse fixture in the test graph
        let recording = std::fs::File::create(graph.join("assets/long.wav")).unwrap();
        recording.set_len(90 << 20).unwrap();
        drop(recording);
        let running = Running::open(&graph, &drawers, false).unwrap();
        let version = |path: &str| version_of(&running.part(path, 0, 0).unwrap());
        let media = format!("/assets/long.wav?{}", version("assets/long.wav"));
        let whole = stretch(&running, &media, None).unwrap();
        assert_eq!((whole.kind, whole.from, whole.end, whole.size), ("audio/wav", 0, 90 << 20, 90 << 20));
        let middle = stretch(&running, &media, Some("bytes=5-")).unwrap();
        assert_eq!((middle.from, middle.end), (5, 90 << 20));
        assert_eq!(stretch(&running, "/assets/long.wav?94371840-1", None), Err(NoFile::Nothing), "another version");
        let tail = file(&running, &media, Some("bytes=-32")).unwrap();
        assert_eq!((tail.from, tail.bytes.len()), (Some((90 << 20) - 32), 32));
        let is = version("assets/a/ž b.PNG");
        let given = |address: &str, range| file(&running, &format!("{address}?{is}"), range);
        let png = |from| Ok(File { kind: "image/png", bytes: b"x".to_vec(), from, size: 1 });
        assert_eq!(given("/assets%2Fa%2F%C5%BE%20b.PNG", None), png(None));
        assert_eq!(given("/assets/a/%C5%BE%20b.PNG", Some("bytes=0-")), png(Some(0)));
        assert_eq!(given("/assets/a/%C5%BE%20b.PNG", Some("bytes=1-")), Err(NoFile::Beyond(1)));
        assert_eq!(file(&running, "/assets/a/%C5%BE%20b.PNG", None), png(None), "as his styles name it");
        for other in ["/assets/x.html", "/assets/long.wav", "/pages/a.png", "/../a.png", "/assets/../../a.png"] {
            assert_eq!(file(&running, other, None), Err(NoFile::Nothing), "{other}");
        }
        for other in ["?", "?1-1", "?0", "?-"] {
            assert_eq!(file(&running, &format!("/assets/a/%C5%BE%20b.PNG{other}"), None), Err(NoFile::Nothing));
        }
        for none in [
            "/assets/none.png",
            "/assets/x.html",
            "/assets/x.xhtml",
            "/pages/a.png",
            "/assets/../pages/a.png",
            "/assets%2F..%2F..%2Fa.png",
            "/assets//a.png",
            "//assets/a.png",
            "/assets/%FF.png",
            "/assets/%C5%BE%2.png",
            "/assets/%é.png",
            "/assets",
            "",
        ] {
            let path = none.trim_start_matches('/');
            let is = running.part(path, 0, 0).map_or("1-1".into(), |part| version_of(&part));
            assert_eq!(file(&running, &format!("{none}?{is}"), None), Err(NoFile::Nothing), "{none}");
        }
        #[cfg(unix)]
        conformance::system::symlink(folder.join("a.png"), graph.join("assets/led away.png")).unwrap();
        let copied = |path: &str| picture(&running, &graph, path).map(|(_, kind)| kind);
        assert_eq!(copied("assets/a/ž b.PNG"), Some("image/png"));
        for none in ["pages/a.png", "assets/none.png", "assets/long.wav", "assets/led away.png", "../a.png"] {
            assert_eq!(copied(none), None, "{none} is not shown, so it is not copied");
        }
        running.close(Duration::from_secs(10));
    }
}

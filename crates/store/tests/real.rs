//! Real processes on a real disk, killed at any moment. The test starts itself again as the process to be killed.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use store::*;

const PAGES: usize = 3;
const WHERE: &str = "STORE_TEST_FOLDER";
const LIFE: &str = "STORE_TEST_LIFE";

fn page(n: usize) -> FilePath {
    FilePath::new(&format!("pages/{n}.md")).unwrap()
}

fn lines(held: &Held) -> Vec<String> {
    let text = held.as_deref().map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
    text.lines().map(String::from).collect()
}

fn of_lines(lines: &[String]) -> Held {
    Some(lines.iter().flat_map(|l| [l, "\n"]).collect::<String>().into_bytes().into())
}

/// The process under test: it types without end, a line at a time, and says which line is safe. A foreign version is
/// joined line by line; nobody removes any here.
struct Typist {
    store: Store,
    news: Receiver<Message>,
    pages: BTreeMap<FilePath, Vec<String>>,
}

impl Typist {
    fn open(folder: &Path) -> Typist {
        let (sender, news) = channel::<Message>();
        // The process before may not be gone altogether.
        let begin = Instant::now();
        let (store, opened) = loop {
            match store::open(&folder.join("graph"), &folder.join("drawers"), false, sender.clone()) {
                Err(NotOpened::HeldBy(_)) if begin.elapsed() < Duration::from_secs(5) => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                result => break result.expect("the graph opens"),
            }
        };
        let mut typist = Typist { store, news, pages: BTreeMap::new() };
        for debt in opened.owed {
            typist.pages.insert(debt.errand.path, lines(&debt.errand.to));
        }
        let to_read: Vec<FilePath> = (0..PAGES).map(page).filter(|p| !typist.pages.contains_key(p)).collect();
        typist.store.read(&to_read);
        while typist.pages.len() < PAGES {
            typist.take_next(Duration::from_secs(20));
        }
        typist
    }

    /// `false`: nothing came for so long.
    fn take_next(&mut self, wait: Duration) -> bool {
        let Ok(message) = self.news.recv_timeout(wait) else { return false };
        match message {
            Message::Read(path, holds) => drop(self.pages.insert(path, lines(&holds.expect("it can be read")))),
            Message::Changed(sightings) => sightings.into_iter().for_each(|s| self.take_in(s)),
            Message::Failed(..) | Message::LogStuck(Some(_)) | Message::Replaced => {
                panic!("{message:?}")
            }
            _ => {}
        }
        true
    }

    fn take_in(&mut self, Sighting { id, path, holds, found }: Sighting) {
        let ours = self.pages[&path].clone();
        let (first, then) =
            if found == Found::InPlace { (lines(&holds), ours.clone()) } else { (ours.clone(), lines(&holds)) };
        let new = then.into_iter().filter(|l| !first.contains(l)).collect::<Vec<_>>();
        let all = [first, new].concat();
        let (from, to) = (if found == Found::InPlace { holds } else { of_lines(&ours) }, of_lines(&all));
        self.pages.insert(path.clone(), all);
        let errands = if from == to { vec![] } else { vec![Errand { path, from, to }] };
        self.store.log(Entry { errands, taken_in: vec![id], ..Entry::default() });
    }

    fn type_line(&mut self, n: usize, line: &str) {
        let page = page(n);
        let all = self.pages.get_mut(&page).unwrap();
        let from = of_lines(all);
        all.push(line.into());
        let errands = vec![Errand { path: page, from, to: of_lines(all) }];
        let ticket = self.store.log(Entry { errands, ..Entry::default() }).ticket;
        loop {
            match self.news.recv_timeout(Duration::from_secs(20)).expect("an answer") {
                Message::Flushed(t) if t == ticket => break,
                Message::Changed(sightings) => sightings.into_iter().for_each(|s| self.take_in(s)),
                Message::Failed(t, why) if t == ticket => panic!("{why:?}"),
                _ => {}
            }
        }
        println!("safe {line}");
        std::io::stdout().flush().unwrap();
    }
}

/// Only does something when `killed_processes_lose_nothing` starts it.
#[test]
fn the_process_that_is_killed() {
    let (Ok(folder), Ok(life)) = (std::env::var(WHERE), std::env::var(LIFE)) else { return };
    let mut typist = Typist::open(Path::new(&folder));
    if life == "last" {
        typist.store.hurry(None);
        // What was swapped out has to stand still for five seconds.
        while typist.take_next(Duration::from_secs(7)) {}
        assert_eq!(typist.store.owed(), []);
        println!("settled");
        return;
    }
    for i in 0.. {
        typist.type_line(i % PAGES, &format!("- life {life} line {i}"));
        // Without this nothing would ever be written to the files, as each line begins the pause anew.
        if i % 4 == 3 {
            typist.store.hurry(None);
        }
    }
}

/// Somebody removes the file with the graph's id: it is the same graph all the same, and gets the same id again (N1).
#[test]
fn an_id_that_is_gone() {
    // the folder of the tests may lie in a repository: once more, with an end set to looking for one
    const ENDS: &str = "GIT_CEILING_DIRECTORIES";
    let below = env!("CARGO_TARGET_TMPDIR");
    if std::env::var_os(ENDS).is_none_or(|ends| ends != below) {
        let mut again = std::process::Command::new(std::env::current_exe().unwrap());
        let is_done = again.args(["--exact", "an_id_that_is_gone"]).env(ENDS, below).status().unwrap().success();
        return assert!(is_done);
    }
    let folder = new_folder(Path::new(env!("CARGO_TARGET_TMPDIR")));
    std::fs::create_dir_all(folder.join("graph/pages")).unwrap();
    let id = folder.join("graph/logseq/tine-graph-id");
    let opens = || {
        let (sender, news) = channel::<Message>();
        store::open(&folder.join("graph"), &folder.join("drawers"), false, sender).unwrap().0.close();
        assert!(news.iter().any(|m| m == Message::Closed));
    };
    opens();
    let first = std::fs::read(&id).unwrap();
    opens(); // now the table knows it
    std::fs::remove_file(&id).unwrap();
    opens();
    assert_eq!(std::fs::read(&id).unwrap(), first);
}

/// Whoever has the repository would get it with the next commit (chapter 12), also if the graph is only a part of it.
#[test]
fn no_id_inside_a_repository() {
    for repository in ["graph/.git", ".git"] {
        let folder = new_folder(Path::new(env!("CARGO_TARGET_TMPDIR")));
        std::fs::create_dir_all(folder.join("graph/pages")).unwrap();
        std::fs::create_dir_all(folder.join(repository)).unwrap();
        let (sender, news) = channel::<Message>();
        store::open(&folder.join("graph"), &folder.join("drawers"), false, sender).unwrap().0.close();
        assert!(news.iter().any(|m| m == Message::Closed));
        assert!(!folder.join("graph/logseq/tine-graph-id").exists(), "{repository}");
    }
}

#[test]
fn a_holder_is_found_by_his_address() {
    let folder = new_folder(Path::new(env!("CARGO_TARGET_TMPDIR")));
    let (graph, drawers) = (folder.join("graph"), folder.join("drawers"));
    let address = || outside::address(&graph, &drawers);
    assert_eq!(address(), None);
    assert!(!drawers.exists(), "asking makes nothing");
    let (sender, news) = channel::<Message>();
    let (store, _) = store::open(&graph, &drawers, false, sender.clone()).unwrap();
    store.set_address("/run/tine/1");
    let begin = Instant::now();
    while address().as_deref() != Some("/run/tine/1") {
        assert!(begin.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(5));
    }
    match store::open(&graph, &drawers, false, sender) {
        Err(NotOpened::HeldBy(Some(at))) => assert_eq!(at, "/run/tine/1"),
        other => panic!("{:?}", other.map(|o| o.1)),
    }
    store.close();
    assert!(news.iter().any(|m| m == Message::Closed));
}

/// Where a page's name is a link, nothing is written, neither over it nor through it (M2); what was typed stays owed.
#[cfg(unix)]
#[test]
fn a_link_in_the_place_of_a_page() {
    let folder = new_folder(Path::new(env!("CARGO_TARGET_TMPDIR")));
    let pages = folder.join("graph/pages");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(folder.join("secret"), "secret\n").unwrap();
    conformance::system::symlink("../../secret", pages.join("0.md")).unwrap();
    let (sender, news) = channel::<Message>();
    let (store, opened) = store::open(&folder.join("graph"), &folder.join("drawers"), false, sender).unwrap();
    assert!(!opened.files.contains(&page(0)), "a link is no page");
    let typed = of_lines(&["- typed".into()]);
    for (n, from, to) in [(0, None, typed.clone()), (0, typed.clone(), None), (1, None, typed)] {
        store.log(Entry { errands: vec![Errand { path: page(n), from, to }], ..Entry::default() });
    }
    store.hurry(None);
    let (mut late, mut finished) = (vec![], vec![]);
    while late.is_empty() || finished.is_empty() {
        match news.recv_timeout(Duration::from_secs(20)).expect("both are heard of") {
            Message::Late(path, _, why) => late.push((path, why.kind)),
            Message::Finished(path, ..) => finished.push(path),
            _ => {}
        }
    }
    assert_eq!((late, finished), (vec![(page(0), Hindrance::LeadsOut)], vec![page(1)]));
    assert_eq!(store.owed().len(), 2);
    assert_eq!(std::fs::read_to_string(folder.join("secret")).unwrap(), "secret\n");
    assert!(pages.join("0.md").is_symlink());
}

struct Killed(Child);
impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(folder: &Path, life: &str) -> (Killed, impl Iterator<Item = String> + use<>) {
    let mut child = Command::new(std::env::current_exe().unwrap());
    child.args(["the_process_that_is_killed", "--exact", "--nocapture"]).env(WHERE, folder).env(LIFE, life);
    let mut child = child.stdout(Stdio::piped()).spawn().unwrap();
    let said = BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok);
    (Killed(child), said)
}

/// A new folder each time; the old ones stay until somebody clears them.
fn new_folder(below: &Path) -> PathBuf {
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    let folder = below.join(format!("store-{}-{}", std::process::id(), time.as_nanos()));
    std::fs::create_dir_all(folder.join("graph/pages")).unwrap();
    folder
}

fn kill_often(below: &Path, lives: usize, with_another: bool) {
    let folder = new_folder(below);
    for n in 0..PAGES {
        std::fs::write(folder.join(format!("graph/pages/{n}.md")), "- before\n").unwrap();
    }
    let mut safe = vec!["- before".to_string()];
    let mut theirs = BTreeSet::new();
    for life in 0..lives {
        let (child, said) = start(&folder, &life.to_string());
        let begin = Instant::now();
        // From nothing at all to well into its work, in steps that are no multiple of anything.
        let time = Duration::from_micros(20_000 + (life as u64 * 7_919) % 90_000);
        let reader = std::thread::spawn(move || said.collect::<Vec<_>>());
        if with_another {
            std::thread::sleep(time / 2);
            // As an editor does: a new file over the old one. What it had read may be older than what it replaces, so
            // only its own line counts.
            let path = folder.join("graph/pages/0.md");
            let line = format!("- theirs {life}");
            let text = std::fs::read_to_string(&path).unwrap() + &line + "\n";
            std::fs::write(folder.join("graph/pages/0.md~"), text).unwrap();
            std::fs::rename(folder.join("graph/pages/0.md~"), &path).unwrap();
            theirs.insert(line);
        }
        std::thread::sleep(time.saturating_sub(begin.elapsed()));
        drop(child);
        safe.extend(reader.join().unwrap().iter().filter_map(|l| Some(l.split_once("safe ")?.1.to_string())));
    }
    assert!(safe.len() > lives, "it hardly came to its work: {} lines in {lives} lives", safe.len());
    let (mut child, said) = start(&folder, "last");
    assert!(said.collect::<Vec<_>>().iter().any(|l| l.contains("settled")), "{}", folder.display());
    child.0.wait().unwrap();

    let text = |n: usize| std::fs::read_to_string(folder.join(format!("graph/pages/{n}.md"))).unwrap();
    let all: Vec<String> = (0..PAGES).map(text).collect();
    for line in safe.iter().chain(&theirs) {
        let times = all.iter().flat_map(|t| t.lines()).filter(|l| l == line).count();
        let wanted = if line == "- before" { PAGES } else { 1 };
        assert_eq!(times, wanted, "{line:?} in {}", folder.display());
    }
    let left = std::fs::read_dir(folder.join("graph/logseq/.tine-tmp")).unwrap().count();
    assert_eq!(left, 0, "left behind in {}", folder.display());
    println!("{} lines safe through {lives} deaths", safe.len());
}

#[test]
fn killed_processes_lose_nothing() {
    kill_often(Path::new(env!("CARGO_TARGET_TMPDIR")), 60, false);
}

#[test]
fn killed_processes_lose_nothing_of_others() {
    kill_often(Path::new(env!("CARGO_TARGET_TMPDIR")), 60, true);
}

/// On a real disk: what was added is there to the byte, and Python can open the backup.
#[test]
fn a_picture_and_a_backup() {
    let folder = new_folder(Path::new(env!("CARGO_TARGET_TMPDIR")));
    let graph = folder.join("graph");
    std::fs::create_dir_all(graph.join("pages")).unwrap();
    for n in 0..200 {
        std::fs::write(graph.join(format!("pages/{n}.md")), format!("- page {n}, žluťoučký\n").repeat(n)).unwrap();
    }
    let (sender, news) = channel::<Message>();
    let (store, _) = store::open(&graph, &folder.join("drawers"), false, sender).unwrap();
    let picture: Vec<u8> = (0..300_000u32).map(|n| (n.wrapping_mul(n) >> 7) as u8).collect();
    store.add("photo.png", Box::new(std::io::Cursor::new(picture.clone())), None);
    store.backup(BackupWish {
        why: "a test".into(),
        lasting: false,
        keep: 3,
        since_midnight: Duration::ZERO,
        spares: None,
        first: vec![],
    });
    let (mut added, mut made) = (None, None);
    while added.is_none() || made.is_none() {
        match news.recv_timeout(Duration::from_secs(20)).expect("an answer comes") {
            Message::Added(_, result) => added = Some(result.unwrap().path),
            Message::BackedUp(_, result) => made = Some(result.unwrap()),
            _ => {}
        }
    }
    assert_eq!(std::fs::read(graph.join(added.unwrap().as_str())).unwrap(), picture);
    let made = made.unwrap();
    assert_eq!((made.files, made.missing.len()), (200, 0));
    let backups = store.own().backups();
    let check = "import sys, zipfile, pathlib\nz = zipfile.ZipFile(sys.argv[1])\nassert z.testzip() is None\n\
                 names = [n for n in z.namelist() if n != 'tine-backup.json']\nassert len(names) == 200\n\
                 assert all(z.read(n) == pathlib.Path(sys.argv[2], n).read_bytes() for n in names)";
    let status = Command::new("python3").args(["-c", check]).arg(backups.join(&made.name)).arg(&graph).status();
    assert!(status.unwrap().success());
}

/// The backups of a graph that is gone are found, put into another one, and removed when the user says so.
#[test]
fn backups_of_a_graph_that_is_gone() {
    let folder = new_folder(Path::new(env!("CARGO_TARGET_TMPDIR")));
    let (old, new, drawers) = (folder.join("old"), folder.join("new"), folder.join("drawers"));
    assert_eq!(store::outside::all_backups(&drawers).unwrap(), []);
    for (graph, text) in [(&old, "- old\n"), (&new, "- new\n")] {
        std::fs::create_dir_all(graph.join("pages")).unwrap();
        std::fs::write(graph.join("pages/a.md"), text).unwrap();
    }
    let open = |graph: &Path| {
        let (sender, news) = channel::<Message>();
        (store::open(graph, &drawers, false, sender).unwrap().0, news)
    };
    let hears = |news: &Receiver<Message>| loop {
        let message = news.recv_timeout(Duration::from_secs(20)).expect("an answer comes");
        if matches!(message, Message::BackedUp(..) | Message::BackupRead(..) | Message::Closed) {
            return message;
        }
    };
    let wish = || BackupWish {
        why: "a test".into(),
        lasting: false,
        keep: 3,
        since_midnight: Duration::ZERO,
        spares: None,
        first: vec![],
    };
    for graph in [&old, &new] {
        let (store, news) = open(graph);
        store.backup(wish());
        assert!(matches!(hears(&news), Message::BackedUp(_, Ok(_))));
        store.close();
        assert_eq!(hears(&news), Message::Closed);
    }
    std::fs::rename(&old, folder.join("elsewhere")).unwrap();

    let all = store::outside::all_backups(&drawers).unwrap();
    let told: Vec<_> = all.iter().map(|one| (one.graph.as_deref().unwrap(), one.is_there)).collect();
    assert_eq!(told, [(&*new, true), (&*old, false)]);
    let [here, gone] = [&all[0], &all[1]];
    let name = |one: &Shelved| one.backups.as_ref().unwrap()[0].name.clone();

    let (store, news) = open(&new);
    store.read_backup(Some(&gone.drawer), &name(gone), None);
    let Message::BackupRead(_, Ok(files)) = hears(&news) else { panic!("it can be read") };
    assert_eq!(files.files, [(FilePath::new("pages/a.md").unwrap(), (*b"- old\n").into())]);
    for drawer in ["../backups", "..", "", "nobody"] {
        store.read_backup(Some(drawer), &name(gone), None);
        assert!(matches!(hears(&news), Message::BackupRead(_, Err(_))), "{drawer:?}");
        assert!(store::outside::remove_backups(&drawers, drawer).is_err(), "{drawer:?}");
    }

    let removed = store::outside::remove_backups(&drawers, &here.drawer);
    assert_eq!(removed.unwrap_err().kind, Hindrance::Busy, "it is open");
    store::outside::remove_backups(&drawers, &gone.drawer).unwrap();
    assert_eq!(store::outside::all_backups(&drawers).unwrap(), std::slice::from_ref(here));
    store.close();
    assert_eq!(hears(&news), Message::Closed);
    store::outside::remove_backups(&drawers, &here.drawer).unwrap();
    assert_eq!(store::outside::all_backups(&drawers).unwrap(), []);
}

/// A program saves a picture anew, into the file or by a new one in its place: the caller hears of it, and not of the page
/// that it has read.
#[test]
fn a_picture_is_saved_anew() {
    let folder = new_folder(Path::new(env!("CARGO_TARGET_TMPDIR")));
    let graph = folder.join("graph");
    std::fs::create_dir_all(graph.join("pages")).unwrap();
    std::fs::create_dir_all(graph.join("assets")).unwrap();
    std::fs::write(graph.join("pages/a.md"), "- one\n").unwrap();
    std::fs::write(graph.join("assets/a.png"), "old").unwrap();
    let (sender, news) = channel::<Message>();
    let (store, opened) = store::open(&graph, &folder.join("drawers"), false, sender).unwrap();
    assert!(opened.notices);
    store.read(&[FilePath::new("pages/a.md").unwrap()]);
    let hears = || loop {
        match news.recv_timeout(Duration::from_secs(20)).expect("it is told") {
            Message::Listed { came, went, touched } if came.is_empty() && went.is_empty() => return touched,
            _ => {}
        }
    };
    let picture = FilePath::new("assets/a.png").unwrap();
    std::fs::write(graph.join("pages/a.md"), "- one\n- two\n").unwrap();
    std::fs::write(graph.join("assets/a.png"), "newer").unwrap();
    assert_eq!(hears(), std::slice::from_ref(&picture));
    std::fs::write(folder.join("new.png"), "newest").unwrap();
    std::fs::rename(folder.join("new.png"), graph.join("assets/a.png")).unwrap();
    assert_eq!(hears(), [picture]);
}

/// The attachments folder is a link to another drive, where there is one: memory, on Linux.
#[cfg(target_os = "linux")]
#[test]
fn attachments_on_another_drive() {
    use std::os::unix::fs::MetadataExt;
    let folder = new_folder(Path::new(env!("CARGO_TARGET_TMPDIR")));
    let graph = folder.join("graph");
    std::fs::create_dir_all(graph.join("pages")).unwrap();
    let device = |path: &Path| std::fs::metadata(path).map(|m| m.dev());
    let memory = Path::new("/dev/shm");
    let is_another = device(memory).is_ok_and(|d| d != device(&folder).unwrap());
    let above = new_folder(if is_another { memory } else { &folder });
    let big = above.join("files");
    std::fs::create_dir(&big).unwrap();
    println!("another drive: {is_another}");
    assert_eq!(outside::attachments(&graph).unwrap(), None, "there is none yet");
    conformance::system::symlink(&big, graph.join("assets")).unwrap();
    let approved = outside::attachments(&graph).unwrap().expect("it leads out");

    let (sender, news) = channel::<Message>();
    let (store, _) = store::open(&graph, &folder.join("drawers"), false, sender).unwrap();
    let add = |pixels: &'static [u8], approved: Option<&Path>| {
        let ticket = store.add("photo.png", Box::new(pixels), approved);
        loop {
            match news.recv_timeout(Duration::from_secs(20)).expect("an answer comes") {
                Message::Added(t, result) if t == ticket => return result.map(|added| added.path),
                _ => {}
            }
        }
    };
    assert_eq!(add(b"pixels", None).unwrap_err().kind, Hindrance::LeadsOut);
    assert_eq!(std::fs::read_dir(&big).unwrap().count(), 0);
    for _ in 0..2 {
        assert_eq!(add(b"pixels", Some(&approved)).unwrap().as_str(), "assets/photo.png");
    }
    assert_eq!(add(b"others", Some(&approved)).unwrap().as_str(), "assets/photo_2.png");
    assert_eq!(std::fs::read(big.join("photo_2.png")).unwrap(), b"others");
    assert_eq!(std::fs::read_dir(&big).unwrap().count(), 2);
    std::fs::remove_dir_all(&above).unwrap(); // it takes memory
}

#[test]
fn parts_of_a_file_that_is_no_note() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("parts-{}", std::process::id()));
    let graph = folder.join("graph");
    std::fs::create_dir_all(graph.join("assets/in")).unwrap();
    std::fs::create_dir_all(folder.join("drawers")).unwrap();
    std::fs::write(folder.join("secret.png"), "secret").unwrap();
    std::fs::write(graph.join("assets/a.png"), "0123456789").unwrap();
    conformance::system::symlink("../../secret.png", graph.join("assets/out.png")).unwrap();
    conformance::system::symlink("../..", graph.join("assets/up")).unwrap();
    conformance::system::symlink("assets", graph.join("inside")).unwrap();
    let (store, _) = store::open(&graph, &folder.join("drawers"), false, channel::<Message>().0).unwrap();
    let parts = store.parts();
    let read = |path: &str, from, length| {
        let part = parts.read(&FilePath::new(path).unwrap(), from, length, None).ok()?;
        Some((String::from_utf8(part.bytes).unwrap(), part.size))
    };
    assert_eq!(read("assets/a.png", 0, u64::MAX), Some(("0123456789".into(), 10)));
    assert_eq!(read("assets/a.png", 3, 4), Some(("3456".into(), 10)));
    assert_eq!(read("assets/a.png", 8, 4), Some(("89".into(), 10)));
    assert_eq!(read("assets/a.png", 10, 4), Some((String::new(), 10)));
    assert_eq!(read("assets/a.png", u64::MAX, u64::MAX), Some((String::new(), 10)));
    // on Windows no link inside a graph is followed
    assert_eq!(read("inside/a.png", 0, 1), (!cfg!(windows)).then(|| ("0".into(), 10)));
    for none in ["assets/none.png", "assets/in", "assets/out.png", "assets/up/secret.png"] {
        assert_eq!(read(none, 0, 10), None, "{none}");
    }
    let changed = parts.read(&FilePath::new("assets/a.png").unwrap(), 0, 0, None).unwrap().time;
    conformance::system::set_modified(graph.join("assets/a.png"), changed + Duration::from_secs(5)).unwrap();
    assert_ne!(parts.read(&FilePath::new("assets/a.png").unwrap(), 0, 0, None).unwrap().time, changed);
}

/// Chapter 03: the attachments lie in a folder outside, which the user has approved; that one and no other is read.
#[cfg(unix)]
#[test]
fn an_attachments_folder_outside() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("outside-{}", std::process::id()));
    let graph = folder.join("graph");
    for made in ["graph", "drawers", "there", "elsewhere"] {
        std::fs::create_dir_all(folder.join(made)).unwrap();
    }
    std::fs::write(folder.join("secret.png"), "secret").unwrap();
    std::fs::write(folder.join("there/a.png"), "there").unwrap();
    std::fs::write(folder.join("elsewhere/a.png"), "elsewhere").unwrap();
    conformance::system::symlink("../secret.png", folder.join("there/out.png")).unwrap();
    conformance::system::symlink("../there", graph.join("assets")).unwrap();
    let (store, _) = store::open(&graph, &folder.join("drawers"), false, channel::<Message>().0).unwrap();
    let parts = store.parts();
    let there = store::outside::attachments(&graph).unwrap().unwrap();
    let read = |path: &str, approved| {
        let part = parts.read(&FilePath::new(path).unwrap(), 0, 100, approved).ok()?;
        Some(String::from_utf8(part.bytes).unwrap())
    };
    assert_eq!(read("assets/a.png", None), None);
    assert_eq!(read("assets/a.png", Some(&there)), Some("there".into()));
    assert_eq!(read("assets/out.png", Some(&there)), None);
    std::fs::remove_file(graph.join("assets")).unwrap();
    conformance::system::symlink("../elsewhere", graph.join("assets")).unwrap();
    assert_eq!(read("assets/a.png", Some(&there)), None, "it leads elsewhere now");
}

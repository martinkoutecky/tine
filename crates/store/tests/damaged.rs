//! What can't be read costs only itself: a damaged part of the log, a closed trash.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use store::*;

/// A new folder with a graph `g` in it; the drawers are in `d`.
fn root() -> PathBuf {
    let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    static EVER: AtomicUsize = AtomicUsize::new(0); // two may begin in the same moment
    let nth = EVER.fetch_add(1, Ordering::Relaxed);
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("damaged-{}-{time}-{nth}", std::process::id()));
    fs::create_dir_all(root.join("g/pages")).unwrap();
    root
}

type News = Receiver<Message>;

fn start(root: &Path) -> (Store, News, Opened) {
    let (sender, news) = channel::<Message>();
    let (store, opened) = store::open(&root.join("g"), &root.join("d"), false, sender).unwrap();
    (store, news, opened)
}

fn next(news: &News) -> Message {
    news.recv_timeout(Duration::from_secs(60)).unwrap()
}

fn page(name: &str) -> FilePath {
    FilePath::new(&format!("pages/{name}.md")).unwrap()
}

fn held(text: &str) -> Held {
    Some(text.as_bytes().into())
}

fn types(store: &Store, news: &News, name: &str, from: &str, to: &str) {
    let errands = vec![Errand { path: page(name), from: held(from), to: held(to) }];
    let ticket = store.log(Entry { errands, ..Entry::default() }).ticket;
    while next(news) != Message::Flushed(ticket) {}
}

/// Everything that came until then.
fn close(store: Store, news: &News) -> Vec<Message> {
    store.close();
    let mut all = vec![];
    while all.last() != Some(&Message::Closed) {
        all.push(next(news));
    }
    all
}

fn logs(root: &Path) -> PathBuf {
    let drawers = fs::read_dir(root.join("d")).unwrap().flatten();
    drawers.map(|drawer| drawer.path().join("log")).find(|logs| logs.is_dir()).unwrap()
}

fn names(folder: &Path, ending: &str) -> Vec<String> {
    let all = fs::read_dir(folder).unwrap().flatten().map(|one| one.file_name().into_string().unwrap());
    all.filter(|name| name.ends_with(ending)).collect()
}

fn may_write(root: &Path, may: bool) {
    for name in ["a", "b"] {
        let mode = fs::Permissions::from_mode(if may { 0o644 } else { 0o444 });
        fs::set_permissions(root.join(format!("g/pages/{name}.md")), mode).unwrap();
    }
}

/// Two pages that can't be saved: on `a` so much was typed that it stands in a file beside the log, on `b` a word after it. Then the
/// large one loses its last byte.
fn with_a_damaged_part(big_first: bool) -> PathBuf {
    let root = root();
    for name in ["a", "b"] {
        fs::write(root.join(format!("g/pages/{name}.md")), "- old\n").unwrap();
    }
    may_write(&root, false);
    let (store, news, _) = start(&root);
    if !big_first {
        types(&store, &news, "a", "- old\n", "- small\n");
    }
    let before = if big_first { "- old\n" } else { "- small\n" };
    types(&store, &news, "a", before, &"- big\n".repeat(50_000));
    types(&store, &news, "b", "- old\n", "- after\n");
    close(store, &news);
    let part = logs(&root).join(&names(&logs(&root), ".part")[0]);
    let len = fs::metadata(&part).unwrap().len();
    fs::OpenOptions::new().write(true).open(part).unwrap().set_len(len - 1).unwrap();
    root
}

#[test]
fn what_was_typed_after_the_damage_is_saved_and_the_rest_is_kept() {
    for big_first in [true, false] {
        let root = with_a_damaged_part(big_first);
        may_write(&root, true);
        let (store, news, opened) = start(&root);
        let owed: Vec<_> = opened.owed.iter().map(|debt| (debt.errand.path.clone(), debt.errand.to.clone())).collect();
        let small = [(page("a"), held("- small\n"))].into_iter().filter(|_| !big_first);
        assert_eq!(owed, small.chain([(page("b"), held("- after\n"))]).collect::<Vec<_>>());
        store.hurry(None);
        let mut said = 0;
        while !store.owed().is_empty() {
            said += usize::from(matches!(next(&news), Message::LogDamaged(folder) if folder == logs(&root)));
        }
        assert_eq!(said, 1);
        close(store, &news);
        assert_eq!(fs::read_to_string(root.join("g/pages/b.md")).unwrap(), "- after\n");
    }
}

/// A page whose name has a backslash comes back from the trash as well.
#[test]
fn a_closed_trash_closes_nothing_else() {
    let root = root();
    let trash = root.join("g/logseq/.recycle");
    fs::create_dir_all(&trash).unwrap();
    fs::write(root.join("g/pages/a.md"), "- one\n").unwrap();
    fs::set_permissions(&trash, fs::Permissions::from_mode(0o000)).unwrap();
    let (store, news, opened) = start(&root);
    assert!(opened.files.iter().any(|file| *file == page("a")));
    types(&store, &news, "a", "- one\n", "- two\n");
    store.hurry(None);
    while !store.owed().is_empty() {
        next(&news);
    }
    close(store, &news);
    fs::set_permissions(&trash, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(fs::read_to_string(root.join("g/pages/a.md")).unwrap(), "- two\n");
    assert!(was_of("pages_a\\b.md").is_some() && was_of("a/b.md").is_none());
}

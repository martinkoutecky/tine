//! What must not be lost for good, on the real drive: found by a reader (31 December), each red before its repair.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, channel},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use store::*;

fn root() -> PathBuf {
    static EVER: AtomicUsize = AtomicUsize::new(0); // two may begin in the same moment
    let p = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "audit-{}-{}-{}",
        EVER.fetch_add(1, Ordering::Relaxed),
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    ));
    fs::create_dir_all(p.join("g/pages")).unwrap();
    p
}

fn start(root: &Path, graph: &str) -> (Store, Receiver<Message>) {
    let (tx, rx) = channel::<Message>();
    (store::open(&root.join(graph), &root.join("d"), false, tx).unwrap().0, rx)
}

fn wait(rx: &Receiver<Message>) -> Message {
    rx.recv_timeout(Duration::from_secs(30)).unwrap()
}

fn backup(s: &Store, rx: &Receiver<Message>, lasting: bool) -> Backup {
    let t = s.backup(BackupWish {
        why: "test".into(),
        lasting,
        keep: 3,
        since_midnight: Duration::ZERO,
        spares: None,
        first: vec![],
    });
    loop {
        if let Message::BackedUp(k, b) = wait(rx) {
            assert_eq!(k, t);
            return b.unwrap();
        }
    }
}

#[test]
fn partial_pushes_whole_out() {
    let p = root();
    let page = p.join("g/pages/a.md");
    fs::write(&page, "- word\n").unwrap();
    let (s, rx) = start(&p, "g");
    let first = backup(&s, &rx, false);
    fs::set_permissions(&page, fs::Permissions::from_mode(0o000)).unwrap();
    for i in 0..2 {
        fs::write(p.join("g/pages/b.md"), format!("- {i}")).unwrap();
        backup(&s, &rx, false);
    }
    fs::write(p.join("g/pages/b.md"), "- 2").unwrap();
    let next = backup(&s, &rx, false);
    fs::set_permissions(&page, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(next.missing, ["pages/a.md"]);
    s.backups();
    loop {
        if let Message::Backups(_, b) = wait(&rx) {
            let b = b.unwrap();
            assert!(b.iter().any(|a| a.name == first.name), "{b:?}");
            break;
        }
    }
}

#[test]
fn before_restore_with_preserved_mtime() {
    let p = root();
    let page = p.join("g/pages/a.md");
    let write = |what: &str| {
        fs::write(&page, what).unwrap();
        fs::File::open(&page).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(1600000000)).unwrap();
    };
    write("- FIRST\n");
    let (s, rx) = start(&p, "g");
    backup(&s, &rx, false);
    write("- LATER\n");
    let safe = backup(&s, &rx, true);
    assert!(safe.missing.is_empty() && safe.lasting);
    s.read_backup(None, &safe.name, None);
    loop {
        if let Message::BackupRead(_, b) = wait(&rx) {
            assert_eq!(String::from_utf8_lossy(&b.unwrap().files[0].1), "- LATER\n");
            break;
        }
    }
}

fn logged(s: &Store, rx: &Receiver<Message>, entry: Entry) {
    let t = s.log(entry).ticket;
    loop {
        match wait(rx) {
            Message::Flushed(k) if k == t => return,
            Message::Failed(_, why) => panic!("{why:?}"),
            _ => {}
        }
    }
}

fn empty(s: &Store, rx: &Receiver<Message>, page: Option<&FilePath>) {
    let t = s.empty(page, "a");
    loop {
        match wait(rx) {
            Message::Emptied(k) if k == t => return,
            Message::Failed(_, why) => panic!("{why:?}"),
            _ => {}
        }
    }
}

fn versions(s: &Store, rx: &Receiver<Message>, file: &FilePath) -> Vec<String> {
    s.versions(file, Reading { lines: |_| vec![], changed: |_, _| (0, 0), words: Words::new(), had: |_, _| 0 });
    let ids = loop {
        if let Message::Versions(_, v) = wait(rx) {
            break v.unwrap();
        }
    };
    ids.iter()
        .map(|id| {
            s.read_version(file, &id.id);
            loop {
                if let Message::VersionRead(_, v) = wait(rx) {
                    break String::from_utf8_lossy(&v.unwrap()).into_owned();
                }
            }
        })
        .collect()
}

#[test]
fn empty_one_page() {
    let p = root();
    let files = ["pages/a.md", "pages/A.md"];
    let paths = files.map(|f| FilePath::new(f).unwrap());
    for file in files {
        fs::write(p.join("g").join(file), format!("- previous {file}\n")).unwrap();
    }
    let (s, rx) = start(&p, "g");
    let mut old = vec![];
    for i in 0..2 {
        let before = format!("- previous {}\n", files[i]);
        let after = format!("- now {}\n", files[i]);
        let path = paths[i].clone();
        old.push(before.clone());
        logged(
            &s,
            &rx,
            Entry {
                errands: vec![Errand {
                    path,
                    from: Some(before.into_bytes().into()),
                    to: Some(after.into_bytes().into()),
                }],
                ..Default::default()
            },
        );
    }
    s.hurry(None);
    while !s.owed().is_empty() {
        let _ = rx.recv_timeout(Duration::from_millis(100)); // the last message may have been read already
    }
    let before = versions(&s, &rx, &paths[1]);
    assert!(before.contains(&old[1]));
    empty(&s, &rx, Some(&paths[0]));
    let after = versions(&s, &rx, &paths[1]);
    assert!(after.contains(&old[1]), "history of A.md before {before:?} after clearing a.md {after:?}");
}

fn kept(s: &Store, rx: &Receiver<Message>) -> Vec<Kept> {
    s.kept();
    loop {
        if let Message::KeptTexts(_, texts) = wait(rx) {
            return texts;
        }
    }
}

#[test]
fn unreadable_kept() {
    let p = root();
    let (s, rx) = start(&p, "g");
    logged(
        &s,
        &rx,
        Entry {
            kept: vec![Unplaced {
                id: s.names_kept(),
                belongs_to: "a".into(),
                written_as: String::new(),
                text: b"my old paragraph".as_slice().into(),
            }],
            ..Default::default()
        },
    );
    let drawer =
        fs::read_dir(p.join("d")).unwrap().flatten().map(|d| d.path().join("kept")).find(|d| d.is_dir()).unwrap();
    let file = fs::read_dir(drawer).unwrap().next().unwrap().unwrap().path();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    empty(&s, &rx, None);
    if file.exists() {
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    }
    assert!(kept(&s, &rx).is_empty(), "Emptied but file still says {:?}", fs::read_to_string(file));
}

#[test]
fn identical_stamp() {
    let p = root();
    let page = p.join("g/pages/a.md");
    let write = |what: &str| {
        fs::write(&page, what).unwrap();
        fs::File::open(&page).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(1600000000)).unwrap();
    };
    let path = FilePath::new("pages/a.md").unwrap();
    write("- FIRST\n");
    let (s, rx) = start(&p, "g");
    s.read(std::slice::from_ref(&path));
    loop {
        if let Message::Read(_, Ok(Some(b))) = wait(&rx) {
            assert_eq!(&*b, b"- FIRST\n");
            break;
        }
    }
    write("- LATER\n");
    s.look_everywhere(&[]);
    std::thread::sleep(Duration::from_secs(1));
    s.look(&[path]);
    loop {
        match wait(&rx) {
            Message::Changed(_) => return,
            Message::Looked(_, list) => {
                assert_eq!(list[0].1, Look::Changed);
                return;
            }
            _ => {}
        }
    }
}

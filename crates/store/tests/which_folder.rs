//! Which folder is this graph, and which drawer is its? On a real disk: folders are moved, copied, swapped and reached by links
//! while their graph is open or closed.

use conformance::system::{set_mode, symlink};
use std::fs;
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
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("which-{}-{time}-{nth}", std::process::id()));
    fs::create_dir_all(root.join("g/pages")).unwrap();
    root
}

type News = Receiver<Message>;

fn try_start(root: &Path, graph: &str) -> Result<(Store, News, Opened), NotOpened> {
    let (sender, news) = channel::<Message>();
    let (store, opened) = store::open(&root.join(graph), &root.join("d"), false, sender)?;
    Ok((store, news, opened))
}

fn start(root: &Path, graph: &str) -> (Store, News, Opened) {
    try_start(root, graph).unwrap()
}

#[track_caller]
fn next(news: &News) -> Message {
    news.recv_timeout(Duration::from_secs(60)).unwrap()
}

fn page() -> FilePath {
    FilePath::new("pages/a.md").unwrap()
}

fn held(text: &str) -> Held {
    Some(text.as_bytes().into())
}

/// Writes the page, and answers with what the first try at the file has come to.
#[track_caller]
fn types(store: &Store, news: &News, from: Held, to: &str) -> Message {
    let errands = vec![Errand { path: page(), from, to: held(to) }];
    store.log(Entry { errands, ..Entry::default() });
    store.hurry(None);
    loop {
        if let m @ (Message::Finished(..) | Message::Late(..)) = next(news) {
            return m;
        }
    }
}

#[track_caller]
fn close(store: Store, news: &News) {
    store.close();
    while next(news) != Message::Closed {}
}

fn is_gone(message: &Message) -> bool {
    matches!(message, Message::Late(_, _, why) if why.kind == Hindrance::FolderGone)
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for one in fs::read_dir(from).unwrap().flatten() {
        let to = to.join(one.file_name());
        if one.path().is_dir() { copy(&one.path(), &to) } else { assert!(fs::copy(one.path(), to).is_ok()) }
    }
}

fn read(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

/// The page of `g` that can't be saved: its words are in the log when this process ends.
#[track_caller]
fn leaves_something_unsaved(root: &Path) {
    let file = root.join("g/pages/a.md");
    fs::write(&file, "- old\n").unwrap();
    set_mode(&file, 0o444).unwrap();
    let (store, news, _) = start(root, "g");
    assert!(matches!(types(&store, &news, held("- old\n"), "- new\n"), Message::Late(..)));
    close(store, &news);
    set_mode(&file, 0o644).unwrap();
}

#[test]
#[cfg_attr(windows, ignore = "Windows moves no folder that is open")]
fn nothing_is_saved_in_a_folder_that_was_moved_away() {
    let root = root();
    // the tests may lie in a repository, and there a graph gets no id by itself
    fs::create_dir_all(root.join("g/logseq")).unwrap();
    fs::write(root.join("g/logseq/tine-graph-id"), "0f3e1c1a-5d0b-4c5e-9a53-0d4a7d1b2c3e\n").unwrap();
    let (store, news, _) = start(&root, "g");
    fs::rename(root.join("g"), root.join("old")).unwrap();
    copy(&root.join("old"), &root.join("g"));
    assert_eq!(
        fs::read(root.join("g/logseq/tine-graph-id")).unwrap(),
        fs::read(root.join("old/logseq/tine-graph-id")).unwrap()
    );
    let said = types(&store, &news, None, "- hello\n");
    assert!(is_gone(&said), "{said:?}");
    assert!(!root.join("old/pages/a.md").exists() && !root.join("g/pages/a.md").exists());
    assert_eq!(store.owed().len(), 1);
}

/// It is saved by itself once the same folder is back, with what others wrote in it meanwhile.
#[test]
#[cfg_attr(windows, ignore = "Windows moves no folder that is open")]
fn a_folder_that_comes_back_is_saved_to_again() {
    let root = root();
    let (store, news, _) = start(&root, "g");
    fs::rename(root.join("g"), root.join("away")).unwrap();
    assert!(is_gone(&types(&store, &news, None, "- hello\n")));
    fs::write(root.join("away/pages/b.md"), "- theirs\n").unwrap();
    fs::rename(root.join("away"), root.join("g")).unwrap();
    while !matches!(next(&news), Message::Finished(..)) {}
    assert_eq!(read(&root.join("g/pages/a.md")).as_deref(), Some("- hello\n"));
}

/// A folder that is emptied and removed: no page is told to be gone.
#[test]
#[cfg_attr(windows, ignore = "Windows moves no folder that is open")]
fn with_the_folder_no_page_is_deleted() {
    let root = root();
    fs::write(root.join("g/pages/a.md"), "- old\n").unwrap();
    let (store, news, _) = start(&root, "g");
    store.read(&[page()]);
    while !matches!(next(&news), Message::Read(..)) {}
    fs::remove_dir_all(root.join("g")).unwrap();
    let ticket = store.look(&[page()]);
    store.look_everywhere(&[]);
    loop {
        match next(&news) {
            Message::Looked(of, looks) if of == ticket => {
                assert!(
                    matches!(&looks[0].1, Look::CannotBeRead(why) if why.kind == Hindrance::FolderGone),
                    "{looks:?}"
                );
                break;
            }
            m @ (Message::Changed(_) | Message::Listed { .. } | Message::Waiting(_)) => panic!("{m:?}"),
            _ => {}
        }
    }
    while let Ok(m) = news.recv_timeout(Duration::from_secs(3)) {
        assert!(!matches!(m, Message::Changed(_) | Message::Listed { .. } | Message::Waiting(_)), "{m:?}");
    }
}

#[test]
fn by_two_ways_there_is_one_holder() {
    let root = root();
    symlink(root.join("g"), root.join("alias")).unwrap();
    let (store, _news, _) = start(&root, "g");
    store.set_address("here");
    let from_the_alias = || outside::address(&root.join("alias"), &root.join("d"));
    for _ in 0..500 {
        if from_the_alias().is_none() {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    assert_eq!(from_the_alias().as_deref(), Some("here"));
    let second = try_start(&root, "alias").map(|(.., opened)| opened.log);
    assert!(matches!(second, Err(NotOpened::HeldBy(Some(_)))), "{second:?}");
    assert_eq!(fs::read_to_string(root.join("d/table")).unwrap().lines().count(), 1);
}

/// Under Git a graph has no mark that could help.
#[test]
fn through_a_link_a_graph_is_not_gone() {
    let root = root();
    fs::create_dir(root.join("g/.git")).unwrap();
    symlink(root.join("g"), root.join("alias")).unwrap();
    let (store, news, _) = start(&root, "alias");
    let said = types(&store, &news, None, "- hello\n");
    assert!(matches!(said, Message::Finished(..)), "{said:?}");
    // The link leads elsewhere now.
    fs::create_dir_all(root.join("other/pages")).unwrap();
    symlink(root.join("other"), root.join("alias2")).unwrap();
    fs::rename(root.join("alias2"), root.join("alias")).unwrap();
    let said = types(&store, &news, held("- hello\n"), "- hello you\n");
    assert!(is_gone(&said), "{said:?}");
    assert_eq!(read(&root.join("g/pages/a.md")).as_deref(), Some("- hello\n"));
}

#[test]
fn a_graph_that_was_renamed_has_its_unsaved_text() {
    for is_under_git in [false, true] {
        let root = root();
        if is_under_git {
            fs::create_dir(root.join("g/.git")).unwrap();
        }
        leaves_something_unsaved(&root); // in its first life: the table has the mark that it got there
        fs::rename(root.join("g"), root.join("renamed")).unwrap();
        let (store, news, opened) = start(&root, "renamed");
        assert_eq!(opened.owed.iter().map(|debt| debt.errand.to.clone()).collect::<Vec<_>>(), [held("- new\n")]);
        while !matches!(next(&news), Message::Finished(..)) {}
        close(store, &news);
        assert_eq!(read(&root.join("renamed/pages/a.md")).as_deref(), Some("- new\n"));
    }
}

/// Chapter 12: a copy does not get the original's unsaved texts, whether that is still there or not.
#[test]
fn a_copy_gets_nothing_of_the_original() {
    let root = root();
    leaves_something_unsaved(&root);
    copy(&root.join("g"), &root.join("copy"));
    let (store, news, opened) = start(&root, "copy");
    assert_eq!(opened.owed, []);
    close(store, &news);
    fs::rename(root.join("g"), root.join("elsewhere")).unwrap();
    copy(&root.join("copy"), &root.join("second"));
    let (store, news, opened) = start(&root, "second");
    assert_eq!(opened.owed, []);
    close(store, &news);
    let (_store, _news, opened) = start(&root, "elsewhere");
    assert_eq!(opened.owed.len(), 1, "the original has it still");
}

#[test]
#[cfg_attr(windows, ignore = "Windows moves no folder that is open")]
fn what_is_kept_for_a_graph_goes_into_no_other_drawer() {
    let root = root();
    let g = root.join("g");
    let (second, news, _) = start(&root, "g");
    second.own().remember("windows", b"of the second").unwrap();
    close(second, &news);
    fs::rename(&g, root.join("second")).unwrap();
    fs::create_dir_all(g.join("pages")).unwrap();
    let (first, of_first, _) = start(&root, "g");
    let own = first.own();
    fs::rename(&g, root.join("former")).unwrap();
    fs::rename(root.join("second"), &g).unwrap();
    own.remember("windows", b"of the first").unwrap();
    assert_eq!(own.remembered("windows").as_deref(), Some(&b"of the first"[..]));
    let (second, _news, _) = start(&root, "g");
    assert_eq!(second.own().remembered("windows").as_deref(), Some(&b"of the second"[..]));
    // Whoever has let go writes nothing more: the next holder may be there already.
    close(first, &of_first);
    assert!(own.remember("windows", b"too late").is_err());
    let (first, _news, _) = start(&root, "former");
    assert_eq!(first.own().remembered("windows").as_deref(), Some(&b"of the first"[..]));
}

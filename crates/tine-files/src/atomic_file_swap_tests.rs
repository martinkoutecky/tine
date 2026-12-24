//! A guarded replace keeps what its exchange displaces: another program's
//! save landing after the comparison is a conflict copy beside the page, a
//! refused exchange is develop's rename, and a leftover displaced file
//! becomes a copy at launch. Windows has no exchange: its answers are the
//! rename's.
use super::*;

const BASE: &[u8] = b"BASE";
const MINE: &[u8] = b"MINE";
const EXT: &[u8] = b"EXT";

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn displaced_name(name: &str) -> bool {
    interrupted_save(name).is_some_and(|(_, displaced)| displaced)
}

/// Launch over one folder, as the store's open listing hands it: each entry
/// under a displaced name, with its listed kind, to [`keep_displaced`].
/// Returns the copies made.
fn launch(dir: &Path) -> Vec<PathBuf> {
    let listed = fs::read_dir(dir).unwrap().map(|entry| entry.unwrap());
    let displaced = listed.filter(|entry| displaced_name(entry.file_name().to_str().unwrap()));
    let kinds = displaced.map(|entry| {
        let kind = entry.file_type().unwrap();
        let kind = match (kind.is_file(), kind.is_dir()) {
            (true, _) => EntryKind::File,
            (_, true) => EntryKind::Dir,
            _ => EntryKind::Other,
        };
        (entry.path(), kind)
    });
    let kinds: Vec<_> = kinds.collect();
    (kinds.into_iter())
        .filter_map(|(entry, kind)| keep_displaced(&entry, kind, |_| Vec::<&[u8]>::new()))
        .collect()
}

fn prepare(page: &Path) -> PreparedWrite {
    PreparedWrite::prepare(page, Source::Bytes(MINE), Mode::Default, TempTag::Replace).unwrap()
}

/// A page at `BASE` in a fresh folder.
fn fixture() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let page = dir.path().join("a.md");
    fs::write(&page, BASE).unwrap();
    (dir, page)
}

/// Another program's save of `page`: a side file renamed over it, or the
/// page's own file rewritten.
fn writer(page: &Path, rename: bool) -> impl FnOnce() -> io::Result<()> + Send + 'static {
    let page = page.to_path_buf();
    move || match rename {
        true => {
            let side = page.with_file_name("side");
            fs::write(&side, EXT)?;
            fs::rename(side, &page)
        }
        false => fs::write(&page, EXT),
    }
}

/// The one file beside `a.md`, which must be a conflict copy of it.
fn the_copy(dir: &Path) -> PathBuf {
    let others: Vec<_> = names(dir).into_iter().filter(|n| n != "a.md").collect();
    assert_eq!(others.len(), 1, "{others:?}");
    let copy = &others[0];
    assert!(
        copy.starts_with("a (Tine conflicted copy ") && copy.ends_with(").md"),
        "{copy}"
    );
    dir.join(copy)
}

/// Another program's save landing after the comparison, inside `last` (the
/// caller's containment check) or between the tag move and the exchange, by
/// rename or in place: the page holds Tine's bytes, the other program's
/// are in exactly one conflict copy beside it, nothing hidden is left, and
/// the answer is `Kept`. On Windows (no exchange) the write is overwritten.
#[test]
fn a_write_after_the_comparison_is_kept_as_one_conflict_copy() {
    for rename in [true, false] {
        for at_exchange in [false, true] {
            if at_exchange && cfg!(windows) {
                continue;
            }
            let (dir, page) = fixture();
            let mut prepared = prepare(&page);
            let published = if at_exchange {
                on_step(&page, "exchange", writer(&page, rename));
                prepared.publish_if(Some(BASE), || Ok(()))
            } else {
                prepared.publish_if(Some(BASE), writer(&page, rename))
            }
            .unwrap();
            drop(prepared);
            assert_eq!(fs::read(&page).unwrap(), MINE);
            if cfg!(windows) {
                assert_eq!(published, Published::Done);
                assert_eq!(names(dir.path()), ["a.md"]);
                continue;
            }
            let copy = the_copy(dir.path());
            assert_eq!(fs::read(&copy).unwrap(), EXT, "rename {rename}");
            assert_eq!(published, Published::Kept { copy: Some(copy) });
        }
    }
}

/// No writer: the displaced file equals the base and is removed; no hidden
/// name and no copy are left. A shortened page name keeps the same bound.
#[test]
fn an_equal_displaced_file_is_removed_and_the_save_is_done() {
    for name in ["a.md".to_string(), format!("{}.md", "漢".repeat(84))] {
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join(&name);
        fs::write(&page, BASE).unwrap();
        let mut prepared = prepare(&page);
        assert_eq!(
            prepared.publish_if(Some(BASE), || Ok(())).unwrap(),
            Published::Done
        );
        drop(prepared);
        assert_eq!(names(dir.path()), [name]);
        assert_eq!(fs::read(&page).unwrap(), MINE);
    }
}

/// ENOENT at the exchange. The page gone: `Changed { absent: true }` as the
/// comparison answers an absent page, the temp back under its temp name and
/// still publishable. The displaced name gone (another instance's launch
/// took it): an error, the page untouched.
#[cfg(unix)]
#[test]
fn an_absent_name_at_the_exchange_is_changed_or_an_error() {
    let (dir, page) = fixture();
    let mut prepared = prepare(&page);
    let gone = page.clone();
    on_step(&page, "exchange", move || fs::remove_file(gone));
    assert_eq!(
        prepared.publish_if(Some(BASE), || Ok(())).unwrap(),
        Published::Changed { absent: true }
    );
    assert!(prepared.temporary.exists() && !prepared.displaced.exists());
    assert_eq!(
        prepared.publish_if(None, || Ok(())).unwrap(),
        Published::Done
    );
    assert_eq!(names(dir.path()), ["a.md"]);

    let (dir, page) = fixture();
    let mut prepared = prepare(&page);
    let taken = (prepared.displaced.clone(), dir.path().join("elsewhere"));
    on_step(&page, "exchange", move || fs::rename(taken.0, taken.1));
    let error = prepared.publish_if(Some(BASE), || Ok(())).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    drop(prepared);
    assert_eq!(fs::read(&page).unwrap(), BASE);
    assert_eq!(fs::read(dir.path().join("elsewhere")).unwrap(), MINE);
    assert_eq!(names(dir.path()), ["a.md", "elsewhere"]);
}

/// Every kind of entry that can stand at the page path at the exchange.
#[cfg(unix)]
const KINDS: [&str; 8] = [
    "file",
    "empty dir",
    "dir with a note",
    "symlink to a file",
    "symlink to a dir",
    "dangling symlink",
    "fifo",
    "socket",
];

/// Put an entry of `kind` at `page` (removing the page's file first), with
/// its link targets beside it.
#[cfg(unix)]
fn install(page: &Path, kind: &str) -> io::Result<()> {
    fs::remove_file(page)?;
    install_at(page, kind)
}

/// Make an entry of `kind` at the free name `path`, with its link targets
/// beside it.
#[cfg(unix)]
fn install_at(page: &Path, kind: &str) -> io::Result<()> {
    use std::os::unix::{ffi::OsStrExt, fs::symlink};
    let dir = page.parent().unwrap();
    fs::write(dir.join("linked.md"), b"LINKED")?;
    fs::create_dir_all(dir.join("folder"))?;
    fs::write(dir.join("folder/inside.md"), b"INSIDE")?;
    match kind {
        "file" => fs::write(page, EXT),
        "empty dir" => fs::create_dir(page),
        "dir with a note" => {
            fs::create_dir(page)?;
            fs::write(page.join("child.md"), b"CHILD")
        }
        "symlink to a file" => symlink("linked.md", page),
        "symlink to a dir" => symlink("folder", page),
        "dangling symlink" => symlink("missing", page),
        "fifo" => {
            let path = std::ffi::CString::new(page.as_os_str().as_bytes())?;
            match unsafe { libc::mkfifo(path.as_ptr(), 0o644) } {
                0 => Ok(()),
                _ => Err(io::Error::last_os_error()),
            }
        }
        _ => std::os::unix::net::UnixListener::bind(page).map(drop),
    }
}

/// Every visible entry under `dir` (hidden temp names left out) with its
/// kind and, for a regular file, its bytes; symlinks unfollowed.
#[cfg(unix)]
fn tree(dir: &Path) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            let rel = path.strip_prefix(dir).unwrap().display().to_string();
            if path.file_name().unwrap().to_str().unwrap().starts_with('.') {
                continue;
            }
            let kind = fs::symlink_metadata(&path).unwrap().file_type();
            let what = if kind.is_symlink() {
                format!("-> {}", fs::read_link(&path).unwrap().display())
            } else if kind.is_dir() {
                stack.push(path.clone());
                "dir".into()
            } else if kind.is_file() {
                String::from_utf8(fs::read(&path).unwrap()).unwrap()
            } else {
                "special".into()
            };
            out.push((rel, what));
        }
    }
    out.sort();
    out
}

/// The hidden names left in `dir`.
#[cfg(unix)]
fn hidden(dir: &Path) -> Vec<String> {
    names(dir)
        .into_iter()
        .filter(|n| n.starts_with('.'))
        .collect()
}

/// Another program's change at the page path between the exchange and the
/// inspection of what it displaced: P then held Tine's temp.
#[cfg(unix)]
#[derive(Clone, Copy, Debug)]
enum Later {
    None,
    /// A directory with a note replaces P.
    Folder,
    /// A regular file replaces P: `EXT`, or Tine's own bytes in a new file.
    File(&'static [u8]),
    /// P is renamed away.
    Gone,
}

#[cfg(unix)]
fn later(page: &Path, change: Later) -> io::Result<()> {
    let aside = page.with_file_name("aside");
    match change {
        Later::None => Ok(()),
        Later::Folder => {
            fs::rename(page, &aside)?;
            fs::create_dir(page)?;
            fs::write(page.join("late.md"), b"LATE")
        }
        Later::File(bytes) => {
            fs::write(&aside, bytes)?;
            fs::rename(&aside, page)
        }
        Later::Gone => fs::rename(page, aside),
    }
}

/// The displaced-entry custody table, live and at launch, for every kind of
/// entry the exchange can displace. Live (`publish_if`, the entry installed
/// at P before the exchange, then `later` at P): a regular file is one
/// conflict copy; a symlink, FIFO or socket is gone as develop's rename
/// replaced it, and nothing touches P after the exchange; a directory is
/// put back with its notes and the answer is develop's rename error, Tine's
/// temp is removed, a later regular file at P becomes a conflict copy, and
/// a failed exchange back is an error. In each the visible tree and the
/// answer are develop's (its rename, then the later change), and no hidden
/// name is left but a directory that could not go back. Not in the table:
/// a later folder at P while a directory was displaced (it is left at H). Launch
/// (`keep_displaced`, the entry under the displaced name, P absent or
/// present): a regular file is a copy; a directory goes back to an absent
/// P, else stays; anything else stays.
#[cfg(unix)]
#[test]
fn displaced_entry_custody_table() {
    let mut differ = vec![];
    let dirs = ["empty dir", "dir with a note"];
    let mut cells: Vec<(&str, Later)> = KINDS.iter().map(|&kind| (kind, Later::None)).collect();
    // A later folder at P when a directory was displaced is outside the
    // table: the exchange back leaves it at H.
    for kind in KINDS
        .iter()
        .filter(|kind| **kind != "file" && !dirs.contains(kind))
    {
        cells.push((kind, Later::Folder));
    }
    for kind in dirs {
        cells.extend([
            (kind, Later::File(EXT)),
            (kind, Later::File(MINE)),
            (kind, Later::Gone),
        ]);
    }
    for (kind, change) in cells {
        let (dir, page) = fixture();
        let mut prepared = prepare(&page);
        let installed = page.clone();
        on_step(&page, "exchange", move || install(&installed, kind));
        let changed = page.clone();
        on_step(&page, "inspect", move || later(&changed, change));
        let published = prepared.publish_if(Some(BASE), || Ok(()));
        let displaced = prepared.displaced.clone();
        drop(prepared);
        let cell = format!("live {kind} {change:?}");
        if kind == "file" {
            let copy = the_copy_among(dir.path(), &["a.md", "folder", "linked.md"]);
            let kept = Published::Kept {
                copy: Some(copy.clone()),
            };
            if (published.ok(), fs::read(&copy).ok()) != (Some(kept), Some(EXT.to_vec())) {
                differ.push(cell.clone());
            }
            continue;
        }
        let is_dir = dirs.contains(&kind);
        // Develop: the rename of the temp over the entry, then the change.
        let (develop, base_page) = fixture();
        install(&base_page, kind).unwrap();
        let side = develop.path().join(".temp");
        fs::write(&side, MINE).unwrap();
        let renamed = rename_replace(&side, &base_page).map(|()| Published::Done);
        if !is_dir {
            later(&base_page, change).unwrap();
        }
        let mut theirs = (renamed.map_err(|e| e.kind()), tree(develop.path()));
        let ours = (published.map_err(|e| e.kind()), tree(dir.path()));
        let mut left = hidden(dir.path());
        match change {
            // The directory stays at P; the later file is one copy beside it.
            Later::File(bytes) if is_dir => {
                let mut copies = names(dir.path());
                copies.retain(|name| name.starts_with("a (Tine conflicted copy "));
                let name = match copies.as_slice() {
                    [one] => one.clone(),
                    _ => format!("one copy, not {copies:?}"),
                };
                theirs
                    .1
                    .push((name, String::from_utf8(bytes.to_vec()).unwrap()));
                theirs.1.sort();
            }
            // The exchange back fails: an error, the directory still at H.
            Later::Gone if is_dir => {
                theirs.0 = Err(io::ErrorKind::NotFound);
                theirs.1.retain(|(name, _)| !name.starts_with("a.md"));
                theirs.1.push(("aside".into(), "MINE".into()));
                theirs.1.sort();
                left.retain(|name| *name != displaced.file_name().unwrap().to_str().unwrap());
            }
            _ => {}
        }
        if ours != theirs || !left.is_empty() {
            differ.push(format!(
                "{cell}: {ours:?} hidden {left:?}\n  develop: {theirs:?}"
            ));
        }
    }
    for kind in KINDS {
        for present in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let page = dir.path().join("a.md");
            if present {
                fs::write(&page, BASE).unwrap();
            }
            let held = temp_path(&page, 7, TempTag::Displaced);
            install_at(&held, kind).unwrap();
            let before = tree_of(&held);
            let copies = launch(dir.path());
            let cell = format!("launch {kind} present {present}");
            let page_now = fs::symlink_metadata(&page).ok().map(|m| m.is_dir());
            let ok = match kind {
                "file" => {
                    copies.len() == 1
                        && fs::read(&copies[0]).unwrap() == EXT
                        && !held.exists()
                        && page_now == present.then_some(false)
                }
                _ if dirs.contains(&kind) && !present => {
                    copies.is_empty()
                        && fs::symlink_metadata(&held).is_err()
                        && page_now == Some(true)
                        && tree_of(&page) == before
                }
                _ => {
                    copies.is_empty()
                        && tree_of(&held) == before
                        && page_now == present.then_some(false)
                        && (!present || fs::read(&page).unwrap() == BASE)
                }
            };
            if !ok {
                differ.push(format!("{cell}: copies {copies:?}, page {page_now:?}"));
            }
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// The kind of the entry at `path`, unfollowed, and for a directory its tree.
#[cfg(unix)]
fn tree_of(path: &Path) -> Option<(String, Vec<(String, String)>)> {
    let kind = fs::symlink_metadata(path).ok()?.file_type();
    Some(match kind.is_dir() {
        true => ("dir".into(), tree(path)),
        false => (format!("{kind:?}"), vec![]),
    })
}

/// The one file beside the `fixed` names, which must be a conflict copy of
/// `a.md`.
#[cfg(unix)]
fn the_copy_among(dir: &Path, fixed: &[&str]) -> PathBuf {
    let others: Vec<_> = names(dir)
        .into_iter()
        .filter(|n| !fixed.contains(&n.as_str()))
        .collect();
    assert_eq!(others.len(), 1, "{others:?}");
    assert!(
        others[0].starts_with("a (Tine conflicted copy "),
        "{others:?}"
    );
    dir.join(&others[0])
}

/// A failure after the exchange (the inspection, or the copy's move) is
/// `Kept { copy: None }`, never an error: the page holds Tine's bytes and
/// the displaced file stays under its name, which `Drop` leaves and the
/// launch rule then makes a copy.
#[cfg(unix)]
#[test]
fn a_failure_after_the_exchange_keeps_the_displaced_file_for_launch() {
    for (writer_bytes, fail_move) in [(None, false), (Some(EXT), true)] {
        let (dir, page) = fixture();
        let mut prepared = prepare(&page);
        if writer_bytes.is_some() {
            on_step(&page, "exchange", writer(&page, true));
        }
        on_step(&page, "inspect", move || match fail_move {
            true => {
                let error = io::ErrorKind::PermissionDenied;
                super::super::no_replace::MOVE_ERRORS.with(|e| e.borrow_mut().push_back(error));
                Ok(())
            }
            false => Err(io::Error::other("injected inspection failure")),
        });
        let displaced = prepared.displaced.clone();
        let published = prepared.publish_if(Some(BASE), || Ok(())).unwrap();
        drop(prepared);
        assert_eq!(published, Published::Kept { copy: None });
        assert_eq!(fs::read(&page).unwrap(), MINE);
        let held = writer_bytes.unwrap_or(BASE);
        assert_eq!(fs::read(&displaced).unwrap(), held);
        let copies = launch(dir.path());
        assert_eq!(copies, [the_copy(dir.path())]);
        assert_eq!(fs::read(&copies[0]).unwrap(), held);
    }
}

/// The launch rule takes no other kind of temp (a save's own unpublished file
/// apart, below): handed to it as a file, it stays; a displaced entry gone since the
/// listing moves nothing; a displaced file becomes a copy beside its page.
#[test]
fn keep_displaced_moves_only_a_displaced_name() {
    let (dir, page) = fixture();
    let other = temp_path(&page, 4, TempTag::New);
    fs::write(&other, BASE).unwrap();
    assert!(!displaced_name(
        other.file_name().unwrap().to_str().unwrap()
    ));
    assert_eq!(
        keep_displaced(&other, EntryKind::File, |_| Vec::<&[u8]>::new()),
        None
    );
    assert_eq!(fs::read(&other).unwrap(), BASE);
    let gone = temp_path(&page, 5, TempTag::Displaced);
    assert_eq!(
        keep_displaced(&gone, EntryKind::File, |_| Vec::<&[u8]>::new()),
        None
    );
    let held = temp_path(&page, 3, TempTag::Displaced);
    fs::write(&held, MINE).unwrap();
    let copy = keep_displaced(&held, EntryKind::File, |_| Vec::<&[u8]>::new()).unwrap();
    assert_eq!(copy.parent(), Some(dir.path()));
    assert!(copy.to_str().unwrap().contains("a (Tine conflicted copy "));
    assert_eq!(fs::read(&copy).unwrap(), MINE);
    assert!(!held.exists());
    assert_eq!(
        names(dir.path()).len(),
        3,
        "the page, the other temp, the copy"
    );
}

/// A displaced file holding exactly bytes the interrupted save's durable
/// record names for its page (its base, or its own bytes) is that save's
/// own and is removed; one holding anything else, a prefix included, is
/// kept as a copy. The rule is asked about the page the name carries.
#[test]
fn keep_displaced_removes_only_the_saves_own_bytes() {
    let (dir, page) = fixture();
    for (seq, held) in [(3, BASE), (4, MINE)] {
        let entry = temp_path(&page, seq, TempTag::Displaced);
        fs::write(&entry, held).unwrap();
        let copy = keep_displaced(&entry, EntryKind::File, |named| {
            assert_eq!(named, page);
            vec![BASE, MINE]
        });
        assert_eq!(copy, None);
        assert!(!entry.exists());
    }
    let entry = temp_path(&page, 5, TempTag::Displaced);
    fs::write(&entry, b"BASE+").unwrap();
    let copy = keep_displaced(&entry, EntryKind::File, |_| vec![BASE, MINE]).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), b"BASE+");
    assert_eq!(names(dir.path()).len(), 2, "the page, the copy");
}

/// A page save's unpublished file is Tine's own, whole or cut off: a
/// beginning of a text the page or a record holds is removed, and so is an
/// empty one. Another text becomes a copy dated as the file is, without what
/// a crash left behind its last whole character.
#[test]
fn an_unpublished_file_is_offered_only_for_a_text_nothing_holds() {
    let (dir, page) = fixture();
    fs::write(&page, "- on the page\n").unwrap();
    let old = page.with_file_name(".a.md.4294964242.7.tmp");
    let take = |held: &[u8]| {
        fs::write(&old, held).unwrap();
        let written = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_764_507_723);
        let file = fs::File::options().write(true).open(&old).unwrap();
        file.set_modified(written).unwrap();
        let copy = keep_displaced(&old, EntryKind::File, |named| {
            assert_eq!(named, page);
            vec![b"- on record\n"]
        });
        copy
    };
    for known in ["", "- on", "- on the page\n", "- on record\n"] {
        assert_eq!(take(known.as_bytes()), None, "{known:?}");
        assert!(!old.exists(), "{known:?}");
    }
    // Damaged, and without a text of its own: no copy, and not removed.
    for damaged in ["\0\0\0", "- on\0\0"] {
        assert_eq!(take(damaged.as_bytes()), None, "{damaged:?}");
        assert_eq!(fs::read(&old).unwrap(), damaged.as_bytes());
    }
    let copy = take("- typed \u{9875}".as_bytes()).unwrap();
    assert!(copy.ends_with("a (Tine conflicted copy 2025-11-30 13-02-03).md"));
    let copy = take(b"- typed \xe9\xa1\0\0").unwrap();
    assert_eq!(fs::read(copy).unwrap(), b"- typed ");
    assert!(!old.exists());
    assert_eq!(fs::read(&page).unwrap(), b"- on the page\n");
    drop(dir);
}

/// The file a live writer is at work on is no leftover: this process's own
/// prepared write, or one that names another running process.
#[test]
fn a_running_writers_file_is_not_taken() {
    let (_dir, page) = fixture();
    let own = prepare(&page);
    let temporary = own.temporary.clone();
    let none = |_: &Path| Vec::<&[u8]>::new();
    assert_eq!(keep_displaced(&temporary, EntryKind::File, none), None);
    assert!(temporary.exists());
    drop(own);
    #[cfg(unix)]
    {
        let parent = std::os::unix::process::parent_id();
        let other = page.with_file_name(format!(".a.md.{parent}.0.tmp"));
        fs::write(&other, MINE).unwrap();
        assert_eq!(keep_displaced(&other, EntryKind::File, none), None);
        assert!(other.exists());
    }
}

/// A name that may have been cut names no page.
#[test]
fn a_name_that_may_be_cut_is_not_read_as_a_page() {
    for length in 1..=250 {
        let page = PathBuf::from(format!("{}.md", "n".repeat(length)));
        let temp = temp_path(&page, 3, TempTag::Replace);
        let read = interrupted_save(temp.to_str().unwrap());
        assert!(read.is_none_or(|(name, moved)| Path::new(name) == page && !moved));
        assert_eq!(read.is_some(), temp.as_os_str().len() < 97, "{length}");
    }
    for tag in [TempTag::New, TempTag::Private] {
        let temp = temp_path(Path::new("a.md"), 3, tag);
        assert_eq!(interrupted_save(temp.to_str().unwrap()), None);
    }
}

/// A taken copy name takes the next mark inside the parentheses.
#[test]
fn a_taken_copy_name_takes_the_next_mark() {
    loop {
        let (dir, page) = fixture();
        let stamp = utc_stamp(std::time::SystemTime::now());
        fs::write(
            dir.path()
                .join(format!("a (Tine conflicted copy {stamp}).md")),
            b"",
        )
        .unwrap();
        let displaced = dir.path().join("displaced");
        fs::write(&displaced, EXT).unwrap();
        let copy = conflict_copy(&displaced, &page, now()).unwrap();
        if utc_stamp(std::time::SystemTime::now()) == stamp {
            let expected = format!("a (Tine conflicted copy {stamp} 2).md");
            assert_eq!(copy, dir.path().join(expected));
            return;
        }
    }
}

/// A displaced-named leftover whose page name no copy name carries whole
/// stays where it is at launch: a cut copy name would pair it with another
/// page.
#[test]
fn a_leftover_no_copy_name_carries_whole_stays() {
    let dir = tempfile::tempdir().unwrap();
    let page = dir.path().join(format!("{}.md", "a".repeat(220)));
    let leftover = temp_path(&page, 3, TempTag::Displaced);
    assert_eq!(
        parse_temp_name(leftover.file_name().unwrap().to_str().unwrap())
            .unwrap()
            .0,
        page.file_name().unwrap().to_str().unwrap()
    );
    fs::write(&leftover, EXT).unwrap();
    assert_eq!(launch(dir.path()), Vec::<PathBuf>::new());
    assert_eq!(fs::read(&leftover).unwrap(), EXT);
    let error = conflict_copy(&leftover, &page, now()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidFilename);
}

#[test]
fn utc_stamp_is_the_civil_date_and_time() {
    for (secs, stamp) in [
        (0, "1970-01-01 00-00-00"),
        (951_782_400, "2000-02-29 00-00-00"),
        (1_764_507_723, "2025-11-30 13-02-03"),
        (4_102_444_799, "2099-12-31 23-59-59"),
    ] {
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        assert_eq!(utc_stamp(time), stamp);
    }
}

/// The refused exchange runs in a child process: the refusal memory is
/// process-wide, by device, and every test folder shares one.
#[cfg(unix)]
#[test]
fn refused_exchange_worker() {
    let Some(scratch) = std::env::var_os("TINE_SWAP_REFUSED") else {
        return;
    };
    let dir = Path::new(&scratch);
    let page = dir.join("a.md");
    fs::write(&page, BASE).unwrap();
    let mut prepared = prepare(&page);
    on_step(&page, "exchange", {
        let page = page.clone();
        move || {
            fs::write(&page, EXT)?;
            Err(io::Error::from_raw_os_error(libc::EINVAL))
        }
    });
    let published = prepared.publish_if(Some(BASE), || Ok(())).unwrap();
    drop(prepared);
    // Develop's answer: the save wins and the other program's write is lost.
    assert_eq!(published, Published::Done);
    assert_eq!(fs::read(&page).unwrap(), MINE);
    assert_eq!(names(dir), ["a.md"]);
    // Remembered: the next save on the device makes no tag move.
    let moved = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = moved.clone();
    on_step(&page, "exchange", move || {
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    });
    fs::write(&page, BASE).unwrap();
    let mut prepared = prepare(&page);
    let late = || fs::write(&page, EXT);
    assert_eq!(
        prepared.publish_if(Some(BASE), late).unwrap(),
        Published::Done
    );
    drop(prepared);
    assert!(!moved.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(fs::read(&page).unwrap(), MINE);
    assert_eq!(names(dir), ["a.md"]);
    fs::write(dir.join("passed"), b"").unwrap();
}

#[cfg(unix)]
#[test]
fn a_refused_exchange_is_the_rename_and_is_remembered() {
    let scratch = tempfile::tempdir().unwrap();
    // The running image, as `tine_store::test_binary::own_test_binary` names
    // it (this crate is below the store): a relinked binary's path reads
    // `(deleted)` on Linux and Android, its `/proc/self/exe` link stays valid.
    let program = match cfg!(any(target_os = "linux", target_os = "android")) {
        true => PathBuf::from("/proc/self/exe"),
        false => std::env::current_exe().unwrap(),
    };
    let status = std::process::Command::new(program)
        .args([
            "--exact",
            "atomic_file::swap_tests::refused_exchange_worker",
            "--nocapture",
        ])
        .env("TINE_SWAP_REFUSED", scratch.path())
        .status()
        .unwrap();
    assert!(status.success());
    assert!(scratch.path().join("passed").exists(), "the worker ran");
}

/// An exchange that fails for another reason (a locked or immutable page):
/// the error is returned, and the temp leaves the displaced name, so no copy
/// of Tine's own bytes is left for launch.
#[cfg(unix)]
#[test]
fn a_failed_exchange_leaves_no_displaced_name() {
    let (dir, page) = fixture();
    let mut prepared = prepare(&page);
    on_step(&page, "exchange", || Err(io::Error::from_raw_os_error(1)));
    prepared.publish_if(Some(BASE), || Ok(())).unwrap_err();
    drop(prepared);
    assert_eq!(fs::read(&page).unwrap(), BASE);
    assert_eq!(names(dir.path()), ["a.md"]);
}

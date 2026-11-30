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

/// A displaced entry that is a directory or a symlink is moved to a copy
/// unread, and the page is Tine's regular file.
#[cfg(unix)]
#[test]
fn a_displaced_directory_or_symlink_is_kept_unread() {
    for symlink in [false, true] {
        let (dir, page) = fixture();
        let mut prepared = prepare(&page);
        let swapped = page.clone();
        on_step(&page, "exchange", move || {
            fs::remove_file(&swapped)?;
            match symlink {
                true => std::os::unix::fs::symlink("missing-target", &swapped),
                false => fs::create_dir(&swapped),
            }
        });
        let published = prepared.publish_if(Some(BASE), || Ok(())).unwrap();
        drop(prepared);
        let copy = the_copy(dir.path());
        assert_eq!(
            published,
            Published::Kept {
                copy: Some(copy.clone())
            }
        );
        let kind = fs::symlink_metadata(&copy).unwrap().file_type();
        assert!(if symlink {
            kind.is_symlink()
        } else {
            kind.is_dir()
        });
        assert!(fs::symlink_metadata(&page).unwrap().is_file());
        assert_eq!(fs::read(&page).unwrap(), MINE);
    }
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
        let copies = keep_displaced(dir.path(), false).unwrap();
        assert_eq!(copies, [the_copy(dir.path())]);
        assert_eq!(fs::read(&copies[0]).unwrap(), held);
    }
}

/// Launch: every displaced-named file in the folder, and with `below` in
/// every folder under it that is neither hidden nor a symlink, becomes a
/// conflict copy beside the page its name carries; no other file moves.
#[cfg(unix)]
#[test]
fn keep_displaced_walks_the_tree_and_moves_only_displaced_names() {
    let dir = tempfile::tempdir().unwrap();
    let leftover = |folder: &Path| {
        fs::create_dir_all(folder).unwrap();
        let name = temp_path(&folder.join("p.md"), 3, TempTag::Displaced);
        fs::write(&name, MINE).unwrap();
        fs::write(temp_path(&folder.join("p.md"), 4, TempTag::Replace), BASE).unwrap();
        name
    };
    let top = leftover(dir.path());
    let nested = leftover(&dir.path().join("x/y"));
    let hidden = leftover(&dir.path().join(".hidden"));
    std::os::unix::fs::symlink(dir.path().join("x"), dir.path().join("link")).unwrap();
    let mut copies = keep_displaced(dir.path(), false).unwrap();
    assert_eq!(copies.len(), 1);
    assert!(!top.exists() && nested.exists());
    copies.extend(keep_displaced(dir.path(), true).unwrap());
    assert_eq!(copies.len(), 2);
    assert!(!nested.exists() && hidden.exists());
    for copy in &copies {
        let name = copy.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("p (Tine conflicted copy "), "{name}");
        assert_eq!(fs::read(copy).unwrap(), MINE);
    }
    assert_eq!(copies[1].parent().unwrap(), dir.path().join("x/y"));
    assert_eq!(
        names(&dir.path().join("x/y")).len(),
        2,
        "the copy and the temp"
    );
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
        let copy = conflict_copy(&displaced, &page).unwrap();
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
    assert_eq!(
        keep_displaced(dir.path(), false).unwrap(),
        Vec::<PathBuf>::new()
    );
    assert_eq!(fs::read(&leftover).unwrap(), EXT);
    let error = conflict_copy(&leftover, &page).unwrap_err();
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

//! The write recipe (`tine_files::atomic_file`) with the rest of tine-store:
//! `model`'s copy helpers, the cost counters and the crates' own sources.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use tine_files::atomic_file::{
    atomic_write, atomic_write_new, atomic_write_private, FAIL_FILE_SYNC, FILE_SYNCS, TEMP_WRITES,
};

type Helper<'a> = (&'static str, Box<dyn Fn(&Path) -> io::Result<()> + 'a>);

/// Every write helper, in one place: the four copies this file and
/// `model.rs` used to carry, and the replacing write.
fn helpers(source: &Path) -> Vec<Helper<'_>> {
    vec![
        (
            "atomic_write_new",
            Box::new(|p| atomic_write_new(p, b"payload")),
        ),
        (
            "atomic_write_private",
            Box::new(|p| atomic_write_private(p, b"payload")),
        ),
        ("atomic_write", Box::new(|p| atomic_write(p, b"payload"))),
        (
            "atomic_copy_new",
            Box::new(move |p| {
                crate::model::atomic_copy_new(source, &crate::model::WriteTarget::for_tests(p))
            }),
        ),
        (
            "atomic_copy_file_new",
            Box::new(move |p| {
                crate::model::atomic_copy_file_new(
                    &mut fs::File::open(source)?,
                    &crate::model::WriteTarget::for_tests(p),
                    64,
                )
            }),
        ),
    ]
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// One call of each helper: one temp payload, one file fsync and one
/// directory fsync on the thread's counters, and at least those two on
/// the process-wide cost counters. The copy helpers used to report 0
/// file fsyncs here.
#[test]
fn every_write_helper_syncs_its_file_and_directory_once() {
    if crate::test_binary::isolated_cost_case(concat!(
        module_path!(),
        "::every_write_helper_syncs_its_file_and_directory_once"
    )) {
        return;
    }

    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source.bin");
    fs::write(&source, b"payload").unwrap();
    for (name, write) in helpers(&source) {
        let target = root.path().join(format!("{name}.bin"));
        FILE_SYNCS.with(|count| count.set(0));
        TEMP_WRITES.with(|count| count.set((0, 0)));
        let _ = tine_files::directory_durability::take_synced_directories();
        let before = tine_base::cost_counters::snapshot();
        write(&target).unwrap();
        let after = tine_base::cost_counters::snapshot();
        assert_eq!(FILE_SYNCS.with(std::cell::Cell::get), 1, "{name}");
        assert_eq!(TEMP_WRITES.with(std::cell::Cell::get), (1, 7), "{name}");
        assert_eq!(
            tine_files::directory_durability::take_synced_directories(),
            [root.path()],
            "{name}"
        );
        assert!(after.fsyncs - before.fsyncs >= 2, "{name}");
        assert!(after.files_written > before.files_written, "{name}");
        assert_eq!(fs::read(&target).unwrap(), b"payload", "{name}");
    }
    let mut expected: Vec<String> = helpers(&source)
        .iter()
        .map(|(name, _)| format!("{name}.bin"))
        .chain(["source.bin".into()])
        .collect();
    expected.sort();
    assert_eq!(entries(root.path()), expected, "no temp is left");
}

/// A failed file fsync under each helper fails the write, leaves no temp
/// and leaves the target as it was (absent, or its old bytes).
#[test]
fn a_failed_file_sync_leaves_no_temp_and_an_unchanged_target() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source.bin");
    fs::write(&source, b"payload").unwrap();
    for (name, write) in helpers(&source) {
        let target = root.path().join(format!("{name}.bin"));
        let replaces = matches!(name, "atomic_write_private" | "atomic_write");
        if replaces {
            fs::write(&target, b"old").unwrap();
        }
        FAIL_FILE_SYNC.with(|fail| fail.set(true));
        let error = write(&target).unwrap_err();
        assert_eq!(error.to_string(), "injected file sync failure", "{name}");
        assert_eq!(
            fs::read(&target).ok(),
            replaces.then(|| b"old".to_vec()),
            "{name}"
        );
        let mut expected = vec!["source.bin".to_string()];
        if replaces {
            expected.push(format!("{name}.bin"));
        }
        expected.sort();
        assert_eq!(entries(root.path()), expected, "{name}: a temp was left");
        let _ = fs::remove_file(&target);
    }
}

/// A capture past its cap fails, leaves no temp and creates no target.
#[test]
fn an_over_cap_capture_leaves_nothing() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source.bin");
    fs::write(&source, b"payload").unwrap();
    let target = root.path().join("capture.bin");
    let error = crate::model::atomic_copy_file_new(
        &mut fs::File::open(&source).unwrap(),
        &crate::model::WriteTarget::for_tests(&target),
        3,
    )
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert_eq!(entries(root.path()), ["source.bin"]);
}

/// This thread's read and write syscall counts (`/proc/thread-self/io`),
/// so a parallel test's I/O cannot leak into the window. Linux only.
fn thread_syscalls() -> (u64, u64) {
    let io = fs::read_to_string("/proc/thread-self/io").unwrap();
    let field = |name: &str| -> u64 {
        io.lines()
            .find_map(|line| line.strip_prefix(name))
            .and_then(|rest| rest.trim().parse().ok())
            .unwrap()
    };
    (field("syscr:"), field("syscw:"))
}

/// A file-backed copy keeps std's file-to-file fast path: an 8 MiB
/// import costs a handful of read and write syscalls, not one per
/// 8 KiB buffer (2,048 here), in the unlimited, the at-cap and the
/// over-cap forms; the cap still leaves nothing past it. Linux only (a
/// runtime check, so it adds no platform arm to I-16's census).
#[test]
fn a_streamed_copy_keeps_the_file_to_file_fast_path() {
    if !cfg!(target_os = "linux") {
        return;
    }
    const LEN: usize = 8 << 20;
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source.bin");
    let payload: Vec<u8> = (0..LEN).map(|i| (i % 251) as u8).collect();
    fs::write(&source, &payload).unwrap();
    let len = LEN as u64;
    let copies: [(&str, Box<dyn Fn(&Path) -> io::Result<()>>); 3] = [
        (
            "atomic_copy_new",
            Box::new(|p| {
                crate::model::atomic_copy_new(&source, &crate::model::WriteTarget::for_tests(p))
            }),
        ),
        (
            "atomic_copy_file_new at cap",
            Box::new(|p| {
                crate::model::atomic_copy_file_new(
                    &mut fs::File::open(&source)?,
                    &crate::model::WriteTarget::for_tests(p),
                    len,
                )
            }),
        ),
        (
            "atomic_copy_file_new over cap",
            Box::new(|p| {
                crate::model::atomic_copy_file_new(
                    &mut fs::File::open(&source)?,
                    &crate::model::WriteTarget::for_tests(p),
                    len - 1,
                )
            }),
        ),
    ];
    for (index, (name, copy)) in copies.iter().enumerate() {
        let target = root.path().join(format!("copy-{index}.bin"));
        let (reads, writes) = thread_syscalls();
        let started = std::time::Instant::now();
        let result = copy(&target);
        let elapsed = started.elapsed();
        let (reads_after, writes_after) = thread_syscalls();
        let syscalls = (reads_after - reads, writes_after - writes);
        eprintln!("{name}: {syscalls:?} read/write syscalls, {elapsed:?}");
        assert!(
            syscalls.0 + syscalls.1 < 64,
            "{name}: {syscalls:?} read/write syscalls for {LEN} bytes"
        );
        if name.ends_with("over cap") {
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
            assert!(!target.exists(), "{name}: nothing past the cap");
        } else {
            result.unwrap();
            assert!(fs::read(&target).unwrap() == payload, "{name}: bytes");
        }
    }
    assert_eq!(
        entries(root.path()),
        ["copy-0.bin", "copy-1.bin", "source.bin"]
    );
}

/// The recipe stays single: outside restore's capability-handle
/// copy and the publisher's staging protocol, `create_new(true)` appears
/// once in tine-store's and tine-files' shipped code (`temp_options`), and a file's
/// `sync_all()` only inside `sync_file_handle` (`directory_durability`
/// syncs directory handles). Not caught: a recipe in `src-tauri` written
/// with plain `std::fs`, or a new fixed temp name.
#[test]
fn the_write_recipe_has_one_create_and_one_file_sync() {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = vec![];
    walk(&crates.join("tine-store/src"), &mut files);
    walk(&crates.join("tine-files/src"), &mut files);
    let (mut creates, mut syncs) = (vec![], vec![]);
    for file in files {
        let relative = file
            .strip_prefix(&crates)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let stem = file.file_stem().unwrap().to_string_lossy();
        if stem.contains("test")
            || matches!(
                relative.as_str(),
                "tine-pagehost/src/restore.rs" | "tine-store/src/publish.rs"
            )
        {
            continue;
        }
        let source = fs::read_to_string(&file).unwrap();
        let shipped = source
            .find("#[cfg(test)]\nmod tests")
            .map_or(source.as_str(), |end| &source[..end]);
        for line in shipped
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
        {
            if line.contains("create_new(true)") {
                creates.push(relative.clone());
            }
            if line.contains("sync_all()") {
                syncs.push(relative.clone());
            }
        }
    }
    assert_eq!(creates, ["tine-files/src/atomic_file.rs"]);
    syncs.sort();
    assert_eq!(
        syncs,
        [
            "tine-files/src/atomic_file.rs",
            "tine-files/src/directory_durability.rs"
        ]
    );
    let atomic = include_str!("../../tine-files/src/atomic_file.rs");
    let body = &atomic[atomic.find("pub fn sync_file_handle").unwrap()..];
    assert!(body[..body.find("\n}\n").unwrap()].contains("file.sync_all()"));
}

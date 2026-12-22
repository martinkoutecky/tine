use std::fs;
use std::path::Path;

fn rust_files(dir: &Path, files: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
}

#[test]
fn directory_sync_has_one_owner_and_no_discarded_result() {
    let _integration_guard = crate::integration_lock();
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let owner = crate_root.join("../tine-files/src/directory_durability.rs");
    let helper = fs::read_to_string(&owner).unwrap();
    for target in ["linux", "android", "macos", "ios", "windows"] {
        assert!(
            helper.contains(&format!("target_os = \"{target}\"")),
            "directory sync must cover every shipped target; exemplar directory_durability::sync_directory_entry; missing {target}"
        );
    }

    let mut files = Vec::new();
    rust_files(&crate_root.join("src"), &mut files);
    rust_files(&crate_root.join("../tine-files/src"), &mut files);
    rust_files(&crate_root.join("../tine-owner/src"), &mut files);
    rust_files(&crate_root.join("../tine-engine/src"), &mut files);
    rust_files(&crate_root.join("../../src-tauri/src"), &mut files);
    for path in files {
        if path == owner {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        for statement in source.split(';') {
            if statement.contains("let _ =")
                && (statement.contains("sync_all()") || statement.contains("sync_directory_entry("))
            {
                panic!(
                    "directory sync result must be checked; exemplar directory_durability::sync_directory_entry; discarded in {}",
                    path.display()
                );
            }
            if (statement.contains("File::open(") || statement.contains("into_std_file()"))
                && statement.contains("sync_all()")
            {
                panic!(
                    "directory sync must use its one helper; exemplar directory_durability::sync_directory_entry; direct sync in {}",
                    path.display()
                );
            }
        }
    }
}

/// Master 54dfcc1b6674's policy (Martin 2026-10-03: follow master): a
/// directory that cannot be opened or synced because the filesystem does not
/// offer it does not fail the save. An unopenable directory stands in for the
/// NFS/FUSE answers; a vanished directory and real I/O failures still surface
/// (`dir_sync_is_unsupported` unit test).
#[cfg(unix)]
#[test]
fn directory_sync_tolerates_filesystems_without_directory_sync() {
    let _integration_guard = crate::integration_lock();
    use std::os::unix::fs::PermissionsExt;
    let base = crate::test_support::fresh_dir("tine-dir-sync-errno-");
    fs::create_dir_all(&base).unwrap();

    let missing = base.join("gone");
    assert_eq!(
        tine_files::directory_durability::sync_directory_entry(&missing)
            .expect_err("M3-1: a vanished parent is not Unsupported")
            .kind(),
        std::io::ErrorKind::NotFound
    );

    let unreadable = base.join("unreadable");
    fs::create_dir(&unreadable).unwrap();
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o300)).unwrap();
    let result = tine_files::directory_durability::sync_directory_entry(&unreadable);
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o700)).unwrap();
    result.expect("EACCES on a directory open is tolerated as in master");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn namespace_sync_preserves_results_and_uses_the_private_windows_boundary() {
    let _integration_guard = crate::integration_lock();
    let dir = crate::test_support::fresh_dir("tine-namespace-sync-");
    fs::create_dir_all(&dir).unwrap();
    tine_files::directory_durability::sync_private_directory(&dir).unwrap();
    let missing = dir.join("missing");
    #[cfg(target_os = "windows")]
    {
        let (store, ..) = tine_store::Store::open(&dir, Default::default()).unwrap();
        let before = store.diagnostics()["storage"]["windowsDirectoryFlush"]["apiFailed"]
            .as_u64()
            .unwrap();
        tine_files::directory_durability::sync_private_directory(&missing).unwrap();
        let after = store.diagnostics()["storage"]["windowsDirectoryFlush"]["apiFailed"]
            .as_u64()
            .unwrap();
        assert!(
            after >= before + 1,
            "namespace sync must attempt the private flush"
        );
        store.close();
    }
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    ))]
    {
        let expected =
            tine_files::directory_durability::sync_directory_witness(&missing).unwrap_err();
        let actual =
            tine_files::directory_durability::sync_private_directory(&missing).unwrap_err();
        assert_eq!(actual.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(actual.kind(), expected.kind());
        assert_eq!(actual.to_string(), expected.to_string());
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn stale_legacy_directory_does_not_get_reused() {
    let _integration_guard = crate::integration_lock();
    // The guard owns the planted stale directory even if this test panics.
    let stale = tempfile::tempdir().unwrap();
    let name = format!("tine-query-publish-{}-0", std::process::id());
    let legacy_path = stale.path().join(&name);
    std::fs::create_dir(&legacy_path).unwrap();
    std::fs::write(legacy_path.join("output"), "old export").unwrap();
    assert_eq!(
        std::fs::create_dir(&legacy_path).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );

    // An absolute prefix places tempfile's randomized candidate alongside the
    // old name, exercising the same allocator as all legacy fixtures.
    for _ in 0..2 {
        let fresh = crate::test_support::fresh_dir(legacy_path.to_str().unwrap());
        assert_ne!(fresh, legacy_path);
        assert_eq!(std::fs::read_dir(&fresh).unwrap().count(), 0);
        std::fs::write(fresh.join("output"), "new export").unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(legacy_path.join("output")).unwrap(),
        "old export"
    );
}

#[test]
fn a_test_process_removes_its_folders_when_it_ends_even_after_a_failure() {
    let _integration_guard = crate::integration_lock();
    const CHILD: &str = "TINE_TEMP_DIR_CHILD";
    if let Some(report) = std::env::var_os(CHILD) {
        // Made on a thread that ends at once: the folder outlives it.
        let dir = std::thread::spawn(|| crate::test_support::fresh_dir("tine-removed-at-exit-"))
            .join()
            .unwrap();
        std::fs::write(dir.join("output"), "x").unwrap();
        std::fs::write(report, dir.to_str().unwrap()).unwrap();
        panic!("a failing test cleans up too");
    }
    let scratch = tempfile::tempdir().unwrap();
    let report = scratch.path().join("made");
    let output = std::process::Command::new(tine_store::test_binary::own_test_binary())
        .args(["--exact", "--nocapture"])
        .arg("test_temp_dirs::a_test_process_removes_its_folders_when_it_ends_even_after_a_failure")
        .env(CHILD, &report)
        .output()
        .unwrap();
    assert!(
        !output.status.success(),
        "the child's case fails on purpose"
    );
    let made = std::path::PathBuf::from(std::fs::read_to_string(&report).unwrap());
    assert!(!made.exists(), "left behind: {}", made.display());
}

//! Family 11: an outside `logseq/config.edn` edit (Logseq, a text editor, a
//! sync delivery) is taken in by the running store on its own watcher cycle,
//! without `refresh()` and without reopening the graph. Master contract:
//! `docs/contracts/config-live-reload.md`; og's is the same file in this repo.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tine_engine::WriteEngine;

use tine_engine::{Content, TxOutcome};
use tine_names::FileId;
use tine_pagehost::RestoreFile;
use tine_store::{
    Area, ChangeKind, Depth, EditKind, LoadError, OpenOptions, Origin, Refusal, Store,
    Subscription, WatchMode, Why,
};

fn scratch(name: &str) -> PathBuf {
    let root = crate::test_support::fresh_dir(&format!("tine-config-live-{name}-"));
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("journals")).unwrap();
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    root
}

fn open(root: &Path, mode: WatchMode) -> (Store, Subscription) {
    let store = Store::open(
        root,
        OpenOptions {
            approved_external_assets: None,
            watch: mode,
            launch_checkpoint: None,
        },
    )
    .unwrap()
    .0;
    store.whole_graph().unwrap();
    let subscription = store.subscribe();
    if matches!(mode, WatchMode::Notify) {
        // Let the watcher install its OS subscription before the outside write.
        std::thread::sleep(Duration::from_millis(200));
    }
    (store, subscription)
}

/// An outside writer's atomic replace: temp file, then rename over the target.
fn deliver(root: &Path, rel: &str, text: &str) {
    let temp = root.join(format!(".delivery-{}", rel.replace('/', "_")));
    std::fs::write(&temp, text).unwrap();
    std::fs::rename(temp, root.join(rel)).unwrap();
}

/// Wait (no `refresh`) for an External publication naming `rel`.
fn external_change_naming(subscription: &Subscription, rel: &str, within: Duration) -> bool {
    let deadline = Instant::now() + within;
    while Instant::now() < deadline {
        if let Some(change) = subscription.try_recv().unwrap() {
            if change.origin == Origin::External
                && change.files.iter().any(|(id, _, _)| id.as_str() == rel)
            {
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

fn live_reload_in(mode: WatchMode) {
    let root = scratch(if mode == WatchMode::Poll {
        "poll"
    } else {
        "notify"
    });
    std::fs::write(root.join("logseq/config.edn"), "{:preferred-format :md}\n").unwrap();
    let (store, subscription) = open(&root, mode);
    assert_eq!(store.config().preferred_format.ext(), "md");

    deliver(&root, "logseq/config.edn", "{:preferred-format :org}\n");
    assert!(
        external_change_naming(&subscription, "logseq/config.edn", Duration::from_secs(10)),
        "family 11: an outside config.edn write must be published by the watcher cycle ({mode:?})"
    );
    assert_eq!(
        store.config().preferred_format.ext(),
        "org",
        "family 11: the running store serves the delivered configuration ({mode:?})"
    );
    store.close();
    drop(store);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_outside_config_edit_is_taken_in_by_the_notify_watcher() {
    let _integration_guard = crate::integration_lock();
    live_reload_in(WatchMode::Notify);
}

#[test]
fn an_outside_config_edit_is_taken_in_by_the_poll_watcher() {
    let _integration_guard = crate::integration_lock();
    live_reload_in(WatchMode::Poll);
}

#[test]
fn configured_directory_under_a_file_gets_the_open_refusal_on_every_disk_config_path() {
    let _integration_guard = crate::integration_lock();
    let root = tempfile::tempdir().unwrap();
    let path = root.path();
    std::fs::create_dir(path.join("logseq")).unwrap();
    std::fs::write(path.join("logseq/config.edn"), "{}").unwrap();
    std::fs::write(path.join("file"), b"keep me").unwrap();
    let (store, _) = open(path, WatchMode::Poll);
    let config_id = store.file_id(Area::Meta, "config.edn").unwrap();
    let (original, rev) = store.read(&config_id, None).unwrap();
    let proposed = br#"{:pages-directory "file/child"}"#;
    let reason = r#"pages directory is not a directory or is under a file: "file/child""#;

    let tx =
        store
            .transaction(Some(EditKind::ReplacePage))
            .replace(&config_id, rev, proposed.to_vec());
    assert!(matches!(
        tx.commit(),
        TxOutcome::NotCommitted { why: Why::Refused(Refusal::InvalidTarget(message)), .. }
            if message == reason
    ));
    let restore = tine_pagehost::PageHost::restore(
        EditKind::ReplacePage,
        &store,
        vec![RestoreFile {
            area: Area::Meta,
            rel: "config.edn".into(),
            bytes: proposed.to_vec(),
        }],
        None,
    );
    assert_eq!(restore.unwrap_err().cause.to_string(), reason);
    assert_eq!(store.read(&config_id, None).unwrap().0, original);

    deliver(
        path,
        "logseq/config.edn",
        std::str::from_utf8(proposed).unwrap(),
    );
    assert!(matches!(
        store.refresh(Depth::Stamps),
        Err(LoadError::Failed { reason: message }) if message == reason
    ));
    assert_eq!(store.config().pages_dir, "pages");
    assert_eq!(std::fs::read(path.join("file")).unwrap(), b"keep me");
    store.close();
}

fn cost_fixture() -> (tempfile::TempDir, Store, Subscription) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("pages")).unwrap();
    std::fs::create_dir_all(dir.path().join("logseq")).unwrap();
    std::fs::write(dir.path().join("logseq/config.edn"), "{}\n").unwrap();
    for n in 0..12 {
        std::fs::write(
            dir.path().join(format!("pages/Page{n}.md")),
            format!("alias:: Alias{n}\n- [[Target]] page {n}\n"),
        )
        .unwrap();
    }
    let (store, subscription) = open(dir.path(), WatchMode::Notify);
    (dir, store, subscription)
}

fn assert_no_page_reparse(store: &Store, label: &str, config_reads: u64) {
    let view = store.whole_graph().unwrap();
    assert_eq!(view.corpus(None, false).pages.len(), 12);
    let counts = tine_base::cost_counters::snapshot();
    // read_config uses the same full-read counter as pages. Own reloads
    // read that one file here; watcher-thread reads are counted separately.
    eprintln!(
        "{label}: full reads={} ({config_reads} config), parses={}, preamble reads={}",
        counts.full_reads, counts.parses, counts.preamble_reads
    );
    assert_eq!(counts.full_reads, config_reads, "audit L1-04: {label}");
    assert_eq!(counts.parses, 0, "audit L1-04: {label}");
}

#[test]
fn settings_only_writes_keep_parsed_pages() {
    let _integration_guard = crate::exclusive_integration_lock();
    let (_dir, store, subscription) = cost_fixture();
    tine_base::cost_counters::reset();
    tine_ops::config::FavoritesChange::Add {
        name: "Page0".into(),
    }
    .apply(&store)
    .unwrap();
    assert_no_page_reparse(&store, "favorites toggle + whole graph", 1);
    assert_eq!(store.config().favorites, ["Page0"]);
    let change = subscription.recv().unwrap();
    assert!(change
        .files
        .iter()
        .any(|(id, _, _)| id.as_str() == "logseq/config.edn"));

    tine_base::cost_counters::reset();
    tine_ops::config::set_default_journal_template(&store, Some("Daily")).unwrap();
    assert_no_page_reparse(&store, "journal template + whole graph", 1);
    assert_eq!(
        store.config().default_journal_template.as_deref(),
        Some("Daily")
    );

    tine_base::cost_counters::reset();
    tine_ops::config::set_show_brackets(&store, false).unwrap();
    assert_no_page_reparse(&store, "display setting + whole graph", 1);
    assert!(!store.config().show_brackets);
    store.close();
}

#[test]
fn outside_settings_keep_parsed_pages_but_build_config_reparses() {
    let _integration_guard = crate::exclusive_integration_lock();
    let (dir, store, subscription) = cost_fixture();
    tine_base::cost_counters::reset();
    deliver(
        dir.path(),
        "logseq/config.edn",
        "{:favorites [\"Page1\"]}\n",
    );
    assert!(external_change_naming(
        &subscription,
        "logseq/config.edn",
        Duration::from_secs(10)
    ));
    assert_no_page_reparse(&store, "external favorites + whole graph", 0);
    assert_eq!(store.config().favorites, ["Page1"]);

    tine_base::cost_counters::reset();
    deliver(
        dir.path(),
        "logseq/config.edn",
        "{:hidden [\"pages/Page0.md\"]}\n",
    );
    assert!(external_change_naming(
        &subscription,
        "logseq/config.edn",
        Duration::from_secs(10)
    ));
    assert_eq!(
        store.whole_graph().unwrap().corpus(None, false).pages.len(),
        11
    );
    let counts = tine_base::cost_counters::snapshot();
    eprintln!(
        "external hidden: page reads={}, parses={}",
        counts.full_reads, counts.parses
    );
    assert!(counts.parses >= 11, "build-key change must rebuild pages");
    store.close();
}

#[test]
fn own_build_config_change_still_reparses_pages() {
    let _integration_guard = crate::exclusive_integration_lock();
    let (_dir, store, _subscription) = cost_fixture();
    tine_base::cost_counters::reset();
    tine_ops::config::set_journal_page_title_format(&store, "yyyy-MM-dd").unwrap();
    assert_eq!(
        store.whole_graph().unwrap().corpus(None, false).pages.len(),
        12
    );
    let counts = tine_base::cost_counters::snapshot();
    eprintln!(
        "own journal format: page reads={}, parses={}",
        counts.full_reads, counts.parses
    );
    assert!(counts.full_reads >= 12);
    assert!(counts.parses >= 12, "build-key change must rebuild pages");
    store.close();
}

/// Byte-identity gate: a config reload publishes new state, so a rewrite
/// of identical bytes (Logseq rewrites config.edn on ordinary UI actions,
/// Syncthing redelivers it) must publish no configuration change.
#[test]
fn an_identical_config_rewrite_publishes_nothing() {
    let _integration_guard = crate::integration_lock();
    let root = scratch("identical");
    std::fs::write(root.join("logseq/config.edn"), "{:preferred-format :md}\n").unwrap();
    let (store, subscription) = open(&root, WatchMode::Notify);
    deliver(&root, "logseq/config.edn", "{:preferred-format :md}\n");
    assert!(
        !external_change_naming(&subscription, "logseq/config.edn", Duration::from_secs(4)),
        "an identical config.edn rewrite must not reload the configuration"
    );
    store.close();
    drop(store);
    let _ = std::fs::remove_dir_all(root);
}

/// Refusal scenario (sync delivery / external-editor race): a delivered
/// config.edn that names a page directory escaping the graph is not taken in,
/// the served configuration stays the last good one, and page changes keep
/// being observed — a bad config must not blind the watcher.
#[cfg(unix)]
#[test]
fn an_unsafe_delivered_config_keeps_the_served_one_and_pages_stay_observed() {
    let _integration_guard = crate::integration_lock();
    let root = scratch("unsafe");
    std::fs::write(root.join("logseq/config.edn"), "{:preferred-format :md}\n").unwrap();
    let outside = root.with_extension("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("linked-pages")).unwrap();
    let (store, subscription) = open(&root, WatchMode::Notify);
    deliver(
        &root,
        "logseq/config.edn",
        "{:pages-directory \"linked-pages\" :preferred-format :org}\n",
    );
    std::thread::sleep(Duration::from_millis(600));
    deliver(&root, "pages/Seen.md", "- arrived\n");
    assert!(
        external_change_naming(&subscription, "pages/Seen.md", Duration::from_secs(10)),
        "a refused config must not stop page observation"
    );
    assert_eq!(store.config().pages_dir, "pages");
    assert_eq!(store.config().preferred_format.ext(), "md");
    store.close();
    drop(store);
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(outside);
}

/// A config file that disappears keeps the config read from it, as Logseq's
/// watcher does (an iCloud offload or a sync tool's replace must not switch the
/// graph to the defaults and their :legacy file names); its return is taken in
/// again.
#[test]
fn a_removed_config_keeps_its_settings_until_it_returns() {
    let _integration_guard = crate::integration_lock();
    let root = scratch("removed");
    std::fs::write(root.join("logseq/config.edn"), "{:preferred-format :org}\n").unwrap();
    let (store, subscription) = open(&root, WatchMode::Poll);
    std::fs::remove_file(root.join("logseq/config.edn")).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut removed = false;
    while Instant::now() < deadline && !removed {
        if let Some(change) = subscription.try_recv().unwrap() {
            removed = change.files.iter().any(|(id, kind, _)| {
                id.as_str() == "logseq/config.edn" && *kind == ChangeKind::Removed
            });
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(removed, "a removed config.edn is published");
    assert_eq!(
        store.config().preferred_format.ext(),
        "org",
        "a vanished config.edn keeps the settings read from it"
    );
    assert!(store.config().problem.is_none());
    deliver(&root, "logseq/config.edn", "{:preferred-format :md}\n");
    assert!(external_change_naming(
        &subscription,
        "logseq/config.edn",
        Duration::from_secs(10)
    ));
    assert_eq!(store.config().preferred_format.ext(), "md");
    store.close();
    drop(store);
    let _ = std::fs::remove_dir_all(root);
}

/// A graph whose config.edn is only an iCloud placeholder opens read-only: its
/// settings (above all :file/name-format) are unknown, and the defaults would
/// write namespace pages under :legacy file names. A plainly absent config.edn
/// still opens writable with Logseq's defaults.
#[test]
fn an_undownloaded_icloud_config_opens_the_graph_read_only() {
    let _integration_guard = crate::integration_lock();
    let root = scratch("icloud-placeholder");
    std::fs::write(root.join("logseq/.config.edn.icloud"), b"bplist00").unwrap();
    let (store, _subscription) = open(&root, WatchMode::Poll);
    assert!(
        store.config().problem.is_some(),
        "an undownloaded config.edn is a config problem (read-only graph)"
    );
    store.close();
    drop(store);
    std::fs::remove_file(root.join("logseq/.config.edn.icloud")).unwrap();
    let (store, _subscription) = open(&root, WatchMode::Poll);
    assert!(
        store.config().problem.is_none(),
        "no config.edn at all is no problem"
    );
    store.close();
    drop(store);
    let _ = std::fs::remove_dir_all(root);
}

/// Card HVgII. While config.edn cannot be read (here: not UTF-8; an undownloaded
/// iCloud placeholder or an oversized file is the same state) the graph is
/// read-only, and the one write guard says why with a typed refusal that
/// carries the read error, not a plain I/O failure the window could only print
/// raw. Nothing is written. Fixing the file lifts the refusal.
#[test]
fn a_write_while_config_is_unreadable_is_the_typed_config_refusal() {
    let _integration_guard = crate::integration_lock();
    let root = scratch("unreadable-write");
    std::fs::write(root.join("logseq/config.edn"), b"{:a \"\xff\"}\n").unwrap();
    let (store, _subscription) = open(&root, WatchMode::Poll);
    let cause = store
        .config()
        .problem
        .expect("a config.edn that is not UTF-8 is a config problem");
    let create = |store: &Store| {
        let tx = store.transaction(None).create(
            &FileId::from("pages/New.md".to_owned()),
            Content::Bytes(b"- new\n".to_vec()),
        );
        tx.commit()
    };
    match create(&store) {
        TxOutcome::NotCommitted {
            why: Why::Refused(Refusal::ConfigUnreadable(refused)),
            step: 0,
            ..
        } => assert_eq!(refused, cause, "the refusal carries the read error"),
        other => panic!("a write on a read-only graph must be the typed refusal: {other:?}"),
    }
    assert!(!root.join("pages/New.md").exists());
    store.close();
    drop(store);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn invalid_first_layout_then_removal_keeps_defaults_quietly() {
    let _integration_guard = crate::integration_lock();
    let root = scratch("invalid-first-then-remove");
    std::fs::write(root.join("blocker"), b"file").unwrap();
    let (store, subscription) = open(&root, WatchMode::Poll);
    assert!(store.config().favorites.is_empty());

    deliver(
        &root,
        "logseq/config.edn",
        "{:pages-directory \"blocker/child\" :favorites [\"Bad\"]}\n",
    );
    assert!(store.refresh(Depth::Stamps).is_err());
    assert!(store.config().favorites.is_empty());
    assert_eq!(store.config().pages_dir, "pages");

    std::fs::remove_file(root.join("logseq/config.edn")).unwrap();
    store.refresh(Depth::Stamps).unwrap();
    assert!(store.config().favorites.is_empty());
    assert!(
        subscription.try_recv().unwrap().is_none(),
        "removing a never-accepted first config file must not publish a change"
    );
    store.close();
    drop(store);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn restore_config_changes_and_identical_repeats_follow_restore_evidence() {
    let _integration_guard = crate::integration_lock();
    let root = scratch("restore-config");
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(root.join("pages/A.md"), "- A\n").unwrap();
    std::fs::write(root.join("logseq/config.edn"), "{:favorites [\"A\"]}\n").unwrap();
    let (store, subscription) = open(&root, WatchMode::Poll);
    assert_eq!(store.config().favorites, ["A"]);

    let changed = || {
        vec![
            RestoreFile {
                area: Area::Pages,
                rel: "A.md".into(),
                bytes: b"- A\n".to_vec(),
            },
            RestoreFile {
                area: Area::Meta,
                rel: "config.edn".into(),
                bytes: b"{:favorites [\"B\"]}\n".to_vec(),
            },
        ]
    };
    tine_pagehost::PageHost::restore(EditKind::ReplacePage, &store, changed(), None).unwrap();
    assert_eq!(store.config().favorites, ["B"]);
    let change = subscription.recv().unwrap();
    assert_eq!(change.origin, Origin::Own);
    assert!(change
        .files
        .iter()
        .any(|(id, kind, _)| id.as_str() == "logseq/config.edn" && *kind == ChangeKind::Modified));

    // Identical restore publishes no new event, and a subsequent refresh is quiet.
    tine_pagehost::PageHost::restore(EditKind::ReplacePage, &store, changed(), None).unwrap();
    store.refresh(Depth::Bytes).unwrap();
    assert!(subscription.try_recv().unwrap().is_none());

    store.close();
    drop(store);
    let _ = std::fs::remove_dir_all(root);
}

fn contains_ident(text: &str, ident: &str) -> bool {
    let bytes = text.as_bytes();
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut start = 0;
    while let Some(pos) = text[start..].find(ident) {
        let abs = start + pos;
        let left_ok = abs == 0 || !is_word(bytes[abs - 1]);
        let right = abs + ident.len();
        let right_ok = right == bytes.len() || !is_word(bytes[right]);
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn check_watch_config_boundary(
    sources: &std::collections::BTreeMap<String, String>,
) -> Vec<&'static str> {
    let mut issues = std::collections::BTreeSet::new();
    for (name, src) in sources {
        let flat: String = src.chars().filter(|c| !c.is_whitespace()).collect();
        if contains_ident(src, "config_stamp") || contains_ident(src, "config_from_file") {
            issues.insert("old fields");
        }
        if flat.contains("build_key(") {
            issues.insert("key twin");
        }
        if name != "config.rs"
            && (flat.contains("read_config_file(")
                || flat.contains("config_of_read(")
                || flat.contains("reload_config(")
                || flat.contains("observation.lock("))
        {
            issues.insert("outside reader");
        }
        if (name == "reconcile.rs" || name == "restore.rs")
            && (src.contains("CONFIG_FILE") || src.contains("logseq/config.edn"))
        {
            issues.insert("caller path");
        }
        if name == "config.rs" {
            if flat.matches("config_of_read(").count() != 1
                || flat.matches(".reload_config(").count() != 1
            {
                issues.insert("duplicate read");
            }
            if !flat.contains("self.commit_config(path,rev)")
                || flat.matches("state.install(").count() != 2
            {
                issues.insert("commit split");
            }
            // The one stamp by path is the restore baseline's (`config_entry`).
            if flat.contains("checked_stamp(")
                || flat.matches("stamp(").count() != 1
                || flat.matches("byte_change(").count() != 1
            {
                issues.insert("config bytes");
            }
        }
        if name == "restore.rs"
            && (!flat.contains("byte_change(")
                || !flat.contains("restore_config(&path,rev.as_ref())")
                || flat.contains("old.and_then("))
        {
            issues.insert("restore");
        }
        if name == "custom_css.rs"
            && (contains_ident(src, "stamp")
                || flat.matches("checked_stamp(").count() != 1
                || flat.matches("byte_change(").count() != 1
                || flat.contains("ChangeKind::")
                || flat.contains(".and_then(Stamp::rev)"))
        {
            issues.insert("css");
        }
        if name == "watch.rs" && !flat.contains("commit_config(&path,expected.as_ref())") {
            issues.insert("own");
        }
    }
    issues.into_iter().collect()
}

/// Production-source boundary guard: live config observation, retry and byte
/// change classification stay in their one owner without duplicating build-key
/// or stylesheet decisions.
#[test]
fn live_config_observation_stays_behind_watch_config() {
    let _integration_guard = crate::integration_lock();
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![src_dir.join("watch.rs")];
    for entry in std::fs::read_dir(src_dir.join("watch")).unwrap().flatten() {
        let path = entry.path();
        let name = path.file_name().unwrap().to_string_lossy();
        if name.ends_with(".rs") && !name.contains("test") {
            files.push(path);
        }
    }
    let mut sources = std::collections::BTreeMap::new();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let prod: String = crate::c3y_derived_names_guard::production_lines(&text)
            .into_iter()
            .map(|(_, line)| line.split("//").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n");
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        sources.insert(name, prod);
    }
    assert!(
        sources.contains_key("config.rs")
            && sources.contains_key("watch.rs")
            && sources.contains_key("reconcile.rs")
            && sources.contains_key("restore.rs")
            && sources.contains_key("custom_css.rs"),
        "expected watch production files to be scanned"
    );
    assert_eq!(
        check_watch_config_boundary(&sources),
        Vec::<&str>::new(),
        "live config boundary violated"
    );

    // Self-check against all planted violations.
    let append_mutations = [
        ("watch.rs", "self.observation.lock()"),
        ("config.rs", "config.build_key()"),
        ("restore.rs", "let _ = stamp(CONFIG_FILE);"),
        ("config.rs", "let current = stamp(&path);"),
        ("custom_css.rs", "stamp(&path)"),
        ("reconcile.rs", "self.reload_config(config)"),
    ];
    for (file, snippet) in append_mutations {
        let mut mutated = sources.clone();
        mutated.get_mut(file).unwrap().push('\n');
        mutated.get_mut(file).unwrap().push_str(snippet);
        assert!(
            !check_watch_config_boundary(&mutated).is_empty(),
            "guard missed planted mutation in {file}: {snippet}"
        );
    }
    let replace_mutations = [
        (
            "config.rs",
            "self.commit_config(path, rev)",
            "state.install(self, path, text)",
        ),
        ("config.rs", "byte_change(", "local_delta("),
        (
            "watch.rs",
            "commit_config(&path, expected.as_ref())",
            "commit_config(&path, None)",
        ),
    ];
    for (file, old, new) in replace_mutations {
        let mut mutated = sources.clone();
        let body = mutated.get_mut(file).unwrap();
        assert!(
            body.contains(old),
            "mutation anchor missing in {file}: {old}"
        );
        *body = body.replace(old, new);
        assert!(
            !check_watch_config_boundary(&mutated).is_empty(),
            "guard missed planted replacement in {file}: {old} -> {new}"
        );
    }
}

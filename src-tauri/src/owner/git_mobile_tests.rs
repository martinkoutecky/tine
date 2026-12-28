//! Git on the phone (ADR 0078 slice 3), on every target: libgit2's writes on
//! the graph's own volume, a commit or push the OS ends midway, and the
//! worker's background and foreground edges.
//!
//! `TINE_HOST_FS_ROOT` (an existing directory) puts the graph on the volume
//! under test; app data, the remote and the other device stay in the private
//! temporary folder, as on a phone. CI runs this module on an Android
//! emulator with the graph on shared storage (MediaProvider's FUSE daemon,
//! GH #538-b) and `TINE_EXPECT_FUSE=1`, which fails unless the graph volume
//! is FUSE (`android-git-storage` in `ci.yml`, `.github/scripts/android-git-storage.sh`).

use crate::owner::GIT;
use crate::state::{GraphSlot, PageHostSlot};
use git2::{Oid, Repository, Signature};
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tine_owner::git_autocommit::test_hooks::WORKER_TICK as TICK;
use tine_owner::git_autocommit::{
    backgrounded_at, commit_now, foregrounded_at, held_lock, last_attempt, lock_removed, repack,
    request_sync, start_worker, tine_own, tine_temp, GitSettings, Outcome, Policy, Unusable,
    MESSAGE, UNTRACK_MESSAGE,
};
use tine_owner::git_run::RUN_LOCK;
use tine_owner::git_sync::{Operation, Outcome as Net, TransportOptions};
use tine_owner::git_sync_cycle::cycle;
use tine_owner::git_worker_sync::{Credentials, NoCredentials};
use tine_pagehost::PageHost;
use tine_store::{Depth, Store};

fn me() -> Signature<'static> {
    Signature::now("Martin", "martin@example.org").unwrap()
}

fn operation() -> Operation {
    Operation::new(
        Arc::new(NoCredentials),
        Arc::new(AtomicBool::new(false)),
        &TransportOptions::default(),
        &GIT,
    )
    .unwrap()
}

fn credentials() -> Arc<dyn Credentials> {
    Arc::new(NoCredentials)
}

fn configure(repo: &Repository) {
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "Martin").unwrap();
    config.set_str("user.email", "martin@example.org").unwrap();
    config.set_bool("core.autocrlf", false).unwrap();
    config.set_bool("core.precomposeunicode", true).unwrap();
}

/// Stage every change, deletions included, and commit it on `HEAD`.
fn commit_all(repo: &Repository, message: &str) -> Oid {
    let mut index = repo.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.update_all(["*"], None).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repo.head().ok().map(|h| h.peel_to_commit().unwrap());
    let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
    repo.commit(Some("HEAD"), &me(), &me(), message, &tree, &parents)
        .unwrap()
}

fn head(repo: &Repository) -> Oid {
    repo.head().unwrap().peel_to_commit().unwrap().id()
}

/// The graph on the volume under test, a clone-like repository on `main`
/// tracking a bare remote over `file://`, and the store and page host a
/// bound graph has.
struct Phone {
    root: PathBuf,
    app_data: PathBuf,
    private: PathBuf,
    store: Arc<Store>,
    repo: Repository,
    bare: Repository,
    url: String,
    _volume: tempfile::TempDir,
    _private: tempfile::TempDir,
}

impl Phone {
    fn new() -> Self {
        // As the app's openers do: on Android, shared storage reports files
        // as another uid's (CI run 40750744019 refused every repository).
        tine_owner::git_open::configure_libgit2();
        let private = tempfile::tempdir().unwrap();
        let volume = match std::env::var_os("TINE_HOST_FS_ROOT") {
            Some(base) => tempfile::Builder::new()
                .prefix("tine-git-")
                .tempdir_in(base)
                .unwrap(),
            None => tempfile::tempdir().unwrap(),
        };
        let graph = volume.path().join("graph");
        fs::create_dir_all(graph.join("pages")).unwrap();
        fs::create_dir_all(graph.join("logseq")).unwrap();
        fs::write(
            graph.join("logseq/config.edn"),
            "{:file/name-format :triple-lowbar}\n",
        )
        .unwrap();
        // Synced before: a graph with no id gets one, and a commit, at its first sync.
        let id = "11111111-1111-4111-8111-111111111111\n";
        fs::write(graph.join("logseq/tine-graph-id"), id).unwrap();
        fs::write(graph.join("pages/a.md"), "- one\n- two\n").unwrap();
        fs::write(graph.join("pages/b.md"), "- see [[a]]\n").unwrap();
        fs::write(graph.join("pages/c.md"), "- lower case\n").unwrap();
        fs::write(graph.join("pages/gone.md"), "- deleted elsewhere\n").unwrap();
        let app_data = private.path().join("app");
        fs::create_dir_all(&app_data).unwrap();
        let store = Arc::new(Store::open(&graph, Default::default()).unwrap().0);
        store.whole_graph().unwrap();
        let root = Store::canonical_root(&graph).unwrap();

        let mut options = git2::RepositoryInitOptions::new();
        options.initial_head("main");
        let repo = Repository::init_opts(&root, &options).unwrap();
        configure(&repo);
        commit_all(&repo, "initial");
        let bare_path = private.path().join("remote.git");
        let bare = Repository::init_bare(&bare_path).unwrap();
        bare.set_head("refs/heads/main").unwrap();
        let url = reqwest::Url::from_file_path(&bare_path)
            .unwrap()
            .to_string();
        repo.remote("origin", &url).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("branch.main.remote", "origin").unwrap();
        config
            .set_str("branch.main.merge", "refs/heads/main")
            .unwrap();
        drop(config);
        assert_eq!(operation().push_upstream(&root), Net::UpToDate);
        // The first fetch records the remote-tracking ref a push compares with.
        assert_eq!(operation().fetch(&root), Net::UpToDate);
        Self {
            root,
            app_data,
            private: private.path().to_path_buf(),
            store,
            repo,
            bare,
            url,
            _volume: volume,
            _private: private,
        }
    }

    fn slot(&self) -> GraphSlot {
        let mut slot = GraphSlot::new(self.store.clone(), self.root.clone());
        let host = PageHost::start_for_tests(&self.store, &self.app_data).unwrap();
        *slot.host.get_mut().unwrap() = PageHostSlot::Running(host);
        slot
    }

    /// Another device: clone, write (`Some`) or delete (`None`) each path,
    /// commit, push. The commit is built in the index, not the clone's
    /// folder, so a case-only rename stays one even where the private
    /// temporary folder folds case (hosted macOS and Windows, run 40757889922).
    fn peer_pushes(&self, changes: &[(&str, Option<&str>)]) -> Oid {
        let dir = self
            .private
            .join(format!("peer-{}", uuid::Uuid::new_v4().simple()));
        let peer = Repository::clone(&self.url, &dir).unwrap();
        configure(&peer);
        peer.config()
            .unwrap()
            .set_bool("core.ignorecase", false)
            .unwrap();
        // Reopened, so the index is loaded under the setting just written.
        let peer = Repository::open(&dir).unwrap();
        let mut index = peer.index().unwrap();
        for (path, text) in changes {
            match text {
                Some(text) => {
                    let mut entry =
                        index
                            .get_path(Path::new(path), 0)
                            .unwrap_or(git2::IndexEntry {
                                ctime: git2::IndexTime::new(0, 0),
                                mtime: git2::IndexTime::new(0, 0),
                                dev: 0,
                                ino: 0,
                                mode: 0o100644,
                                uid: 0,
                                gid: 0,
                                file_size: 0,
                                id: Oid::ZERO_SHA1,
                                flags: 0,
                                flags_extended: 0,
                                path: Vec::new(),
                            });
                    entry.path = path.as_bytes().to_vec();
                    index.add_frombuffer(&entry, text.as_bytes()).unwrap();
                }
                None => index.remove_path(Path::new(path)).unwrap(),
            }
        }
        let tree = peer.find_tree(index.write_tree().unwrap()).unwrap();
        for (path, text) in changes {
            assert_eq!(
                tree.get_path(Path::new(path)).is_ok(),
                text.is_some(),
                "the peer's commit has exactly the spelling {path}"
            );
        }
        let parent = peer.head().unwrap().peel_to_commit().unwrap();
        let oid = peer
            .commit(
                Some("HEAD"),
                &me(),
                &me(),
                "from the laptop",
                &tree,
                &[&parent],
            )
            .unwrap();
        assert_eq!(operation().push_upstream(&dir), Net::UpToDate);
        oid
    }

    fn remote_tip(&self) -> Oid {
        self.bare
            .find_reference("refs/heads/main")
            .unwrap()
            .target()
            .unwrap()
    }

    /// An edit the store sees, as a save or the watcher would publish it.
    fn edit(&self, path: &str, text: &str) {
        fs::write(self.root.join(path), text).unwrap();
        self.store.refresh(Depth::Bytes).unwrap();
    }

    fn disk(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap()
    }

    fn page_names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.root.join("pages"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

/// What the graph volume is, printed for the CI log and checked against
/// `TINE_EXPECT_FUSE`: FUSE or not, whether it answers the no-replace rename
/// flag (GH #538-b: MediaProvider before Android 15 refuses it), and whether
/// it folds case.
fn describe_volume(dir: &Path) -> String {
    let probe = dir.join("probe");
    fs::create_dir_all(&probe).unwrap();
    fs::write(probe.join("fold"), "x").unwrap();
    let folds = probe.join("FOLD").exists();
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let (fuse, noreplace) = {
        use std::os::unix::ffi::OsStrExt;
        const FUSE_SUPER_MAGIC: i64 = 0x6573_5546;
        let c = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).unwrap();
        let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { libc::statfs(c(&probe).as_ptr(), &mut stat) }, 0);
        fs::write(probe.join("from"), "x").unwrap();
        let renamed = unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                libc::AT_FDCWD,
                c(&probe.join("from")).as_ptr(),
                libc::AT_FDCWD,
                c(&probe.join("to")).as_ptr(),
                libc::RENAME_NOREPLACE as libc::c_uint,
            )
        };
        let noreplace = match renamed {
            0 => "works".to_string(),
            _ => format!("refused ({})", std::io::Error::last_os_error()),
        };
        (stat.f_type as i64 == FUSE_SUPER_MAGIC, noreplace)
    };
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    let (fuse, noreplace) = (false, "not probed".to_string());
    // A case-only rename (a pull that respells a page): does a plain rename
    // land, and which spelling does the directory list afterwards?
    let respell = match fs::rename(probe.join("fold"), probe.join("Fold")) {
        Ok(()) => {
            let mut listed: Vec<String> = fs::read_dir(&probe)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            listed.sort();
            format!("renamed,listed:{}", listed.join("|"))
        }
        Err(e) => format!("refused ({e})"),
    };
    fs::remove_dir_all(&probe).unwrap();
    if std::env::var("TINE_EXPECT_FUSE").as_deref() == Ok("1") {
        assert!(fuse, "the graph volume {} is not FUSE", dir.display());
    }
    format!(
        "volume={} fuse={fuse} noreplace={noreplace} folds_case={folds} case_rename={respell}",
        dir.display()
    )
}

/// Every object the repository holds reads back with its hash checked, every
/// ref names a commit that is there, and no lock file or index copy is left.
fn assert_whole(repo: &Repository, what: &str) -> Vec<PathBuf> {
    let odb = repo.odb().unwrap();
    let mut oids = Vec::new();
    odb.foreach(|oid| {
        oids.push(*oid);
        true
    })
    .unwrap();
    for oid in oids {
        odb.read(oid)
            .unwrap_or_else(|e| panic!("{what}: object {oid} unreadable: {e}"));
    }
    for reference in repo.references().unwrap() {
        let reference = reference.unwrap();
        let Some(target) = reference.resolve().unwrap().target() else {
            continue;
        };
        let commit = repo
            .find_commit(target)
            .unwrap_or_else(|e| panic!("{what}: {:?} -> {target}: {e}", reference.name()));
        let mut walk = repo.revwalk().unwrap();
        walk.push(commit.id()).unwrap();
        for oid in walk {
            let tree = repo.find_commit(oid.unwrap()).unwrap().tree().unwrap();
            tree.walk(git2::TreeWalkMode::PreOrder, |_, entry| {
                assert!(
                    entry.to_object(repo).is_ok(),
                    "{what}: tree entry {:?} missing",
                    entry.name()
                );
                git2::TreeWalkResult::Ok
            })
            .unwrap();
        }
    }
    if !repo.is_bare() {
        repo.index().unwrap();
    }
    let mut leftovers = Vec::new();
    let mut dirs = vec![repo.path().to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type().unwrap().is_dir() {
                dirs.push(entry.path());
            } else if name.ends_with(".lock") || name.starts_with("tine-index-") {
                leftovers.push(entry.path());
            }
        }
    }
    leftovers
}

#[test]
fn git_commits_pulls_pushes_and_repacks_on_the_graph_volume() {
    let phone = Phone::new();
    let volume = describe_volume(phone.root.parent().unwrap());
    let slot = phone.slot();

    // This device commits and pushes.
    phone.edit("pages/b.md", "- typed on the phone\n");
    assert!(matches!(
        commit_now(&phone.root, MESSAGE, &GIT),
        Ok(Outcome::Committed(_))
    ));
    let pushed = cycle(&slot, &credentials(), &GIT);
    assert_eq!(pushed.code, "pushed", "{pushed:?}");
    assert_eq!(phone.remote_tip(), head(&phone.repo));

    // The laptop edits, creates and deletes; the pull lands it all through
    // the page host (GH #538-b: no-replace publication on a volume that
    // refuses the flag).
    let theirs = phone.peer_pushes(&[
        ("pages/a.md", Some("- one\n- two\n- from the laptop\n")),
        ("pages/new page.md", Some("- created on the laptop\n")),
        ("pages/gone.md", None),
    ]);
    let pulled = cycle(&slot, &credentials(), &GIT);
    assert_eq!(pulled.code, "pulled", "{pulled:?} on {volume}");
    assert_eq!(head(&phone.repo), theirs);
    assert_eq!(
        phone.disk("pages/a.md"),
        "- one\n- two\n- from the laptop\n"
    );
    assert_eq!(phone.disk("pages/new page.md"), "- created on the laptop\n");
    assert_eq!(
        phone.page_names(),
        ["a.md", "b.md", "c.md", "new page.md"],
        "{volume}"
    );
    let statuses = phone
        .repo
        .statuses(Some(git2::StatusOptions::new().include_untracked(true)))
        .unwrap();
    let dirty: Vec<_> = statuses
        .iter()
        .filter_map(|s| s.path().ok().map(str::to_owned))
        .filter(|p| p.starts_with("pages/"))
        .collect();
    assert!(dirty.is_empty(), "{dirty:?} on {volume}");

    // Another edit after the pull, then the repack writes its pack here.
    phone.edit("pages/c.md", "- lower case\n- edited after the pull\n");
    assert!(matches!(
        commit_now(&phone.root, MESSAGE, &GIT),
        Ok(Outcome::Committed(_))
    ));
    assert!(repack(&phone.repo, &GIT).unwrap().is_some_and(|n| n > 0));
    assert_eq!(cycle(&slot, &credentials(), &GIT).code, "pushed");
    assert_eq!(cycle(&slot, &credentials(), &GIT).code, "up-to-date");
    let leftovers = assert_whole(&phone.repo, "the phone's repository");
    assert!(leftovers.is_empty(), "{leftovers:?}");
    assert!(assert_whole(&phone.bare, "the remote").is_empty());
    eprintln!("GIT-STORAGE result=PASS {volume}");
}

/// GH #538-b and case folding: the laptop renames a page by case only.
/// Fails on Android shared storage (MediaProvider keeps the old spelling)
/// until GS-S1 is decided; the assertion stays, and the `android-git-storage`
/// CI job stays out of `scope=full` meanwhile.
#[test]
fn a_pulled_case_only_rename_lands_on_the_graph_volume() {
    let phone = Phone::new();
    let volume = describe_volume(phone.root.parent().unwrap());
    let slot = phone.slot();
    let theirs = phone.peer_pushes(&[("pages/c.md", None), ("pages/C.md", Some("- lower case\n"))]);
    let pulled = cycle(&slot, &credentials(), &GIT);
    if pulled.code != "pulled" {
        // What the stopped pull left, for the CI log, before the assert.
        let pages: Vec<_> = (phone.page_names().into_iter())
            .map(|n| {
                (
                    fs::read_to_string(phone.root.join("pages").join(&n)).ok(),
                    n,
                )
            })
            .collect();
        let at_theirs = head(&phone.repo) == theirs;
        let again = cycle(&slot, &credentials(), &GIT);
        let leftovers = assert_whole(&phone.repo, "after the stopped pull");
        eprintln!(
            "GIT-RESPELL stopped pull: pages={pages:?} head_at_theirs={at_theirs} \
             retry={again:?} leftovers={leftovers:?}"
        );
    }
    assert_eq!(pulled.code, "pulled", "{pulled:?} on {volume}");
    assert_eq!(head(&phone.repo), theirs);
    assert_eq!(
        phone.page_names(),
        ["C.md", "a.md", "b.md", "gone.md"],
        "{volume}"
    );
    assert_eq!(phone.disk("pages/C.md"), "- lower case\n");
    assert!(assert_whole(&phone.repo, "the phone's repository").is_empty());
    eprintln!("GIT-RESPELL result=PASS {volume}");
}

/// A commit the OS ended can leave the branch's lock as well as the index's:
/// Settings names the one actually held, not always `index.lock`.
#[test]
fn settings_names_the_lock_a_killed_commit_left() {
    let phone = Phone::new();
    assert_eq!(held_lock(&phone.root), None);
    let branch = phone.repo.path().join("refs/heads/main.lock");
    fs::write(&branch, "").unwrap();
    phone.edit("pages/b.md", "- typed before the kill\n");
    assert_eq!(commit_now(&phone.root, MESSAGE, &GIT), Err(Unusable::Busy));
    let named = held_lock(&phone.root).unwrap();
    assert!(named.ends_with("refs/heads/main.lock"), "{named}");
    fs::write(phone.repo.path().join("index.lock"), "").unwrap();
    assert!(held_lock(&phone.root).unwrap().ends_with("index.lock"));
    fs::remove_file(phone.repo.path().join("index.lock")).unwrap();
    fs::remove_file(branch).unwrap();
    assert!(matches!(
        commit_now(&phone.root, MESSAGE, &GIT),
        Ok(Outcome::Committed(_))
    ));
}

/// The child half of the kill test: commit and push until the parent ends
/// this process.
fn commit_and_push_until_killed(root: &Path) {
    fs::write(root.join("ready"), "").unwrap();
    for i in 0.. {
        let text: String = (0..200).map(|n| format!("- edit {i} line {n}\n")).collect();
        fs::write(root.join("pages/b.md"), text).unwrap();
        commit_now(root, MESSAGE, &GIT).unwrap();
        if i % 2 == 0 {
            let _ = operation().push_upstream(root);
        }
    }
}

#[test]
fn a_commit_or_push_the_os_ends_leaves_the_repository_whole() {
    if let Some(root) = std::env::var_os("TINE_GIT_KILL_CHILD") {
        commit_and_push_until_killed(Path::new(&root));
        return;
    }
    let phone = Phone::new();
    let volume = describe_volume(phone.root.parent().unwrap());
    fs::write(phone.root.join(".gitignore"), "/ready\n").unwrap();
    commit_all(&phone.repo, "ignore the child's marker");
    let name = format!(
        "{}::a_commit_or_push_the_os_ends_leaves_the_repository_whole",
        module_path!().split_once("::").unwrap().1
    );
    let mut stale_locks = std::collections::BTreeMap::<String, u32>::new();
    let mut remote_locks = 0;
    let delays = [0u64, 2, 5, 9, 14, 20, 30, 45, 70, 110, 170, 260, 400];
    for delay in delays {
        let _ = fs::remove_file(phone.root.join("ready"));
        let mut child = std::process::Command::new(tine_store::test_binary::own_test_binary())
            .args(["--exact", &name, "--nocapture", "--test-threads=1"])
            .env("TINE_GIT_KILL_CHILD", &phone.root)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(60);
        while !phone.root.join("ready").exists() {
            assert!(Instant::now() < deadline, "the child never started");
            assert!(child.try_wait().unwrap().is_none(), "the child exited");
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(delay));
        // SIGKILL on Unix, TerminateProcess on Windows: as the OS ends a
        // backgrounded app, with no unwinding and no destructors.
        child.kill().unwrap();
        child.wait().unwrap();

        let leftovers = assert_whole(&phone.repo, &format!("killed after {delay} ms"));
        // The remote is a file:// repository this process wrote as a server
        // would; a server recovers its own locks. Its objects and refs must
        // be whole.
        for lock in assert_whole(&phone.bare, "the remote") {
            remote_locks += 1;
            fs::remove_file(lock).unwrap();
        }
        // ADR 0078 §1: Tine never removes a lock unasked; the next commit is
        // busy and Settings names the lock until the person removes it. An
        // `index.lock` a kill left is Tine's own, empty one (GS-LOCK's second
        // condition), and once it is old, the click removes it.
        for _ in 0..4 {
            let next = commit_now(&phone.root, MESSAGE, &GIT);
            if next != Err(Unusable::Busy) {
                assert!(
                    matches!(next, Ok(Outcome::Committed(_) | Outcome::Clean)),
                    "killed after {delay} ms, left {leftovers:?}: the next commit {next:?} on {volume}"
                );
                break;
            }
            let named = held_lock(&phone.root).map(PathBuf::from);
            let lock = named.unwrap_or_else(|| {
                panic!("killed after {delay} ms, left {leftovers:?}: busy, no lock named")
            });
            assert!(leftovers.contains(&lock), "{lock:?} not in {leftovers:?}");
            *stale_locks
                .entry(lock.file_name().unwrap().to_string_lossy().into_owned())
                .or_insert(0) += 1;
            if lock.file_name() == Some(std::ffi::OsStr::new("index.lock")) {
                assert_eq!(
                    fs::metadata(&lock).unwrap().len(),
                    0,
                    "killed after {delay} ms: a non-empty index.lock on {volume}"
                );
                let later = SystemTime::now() + STALE_AFTER;
                let _run = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
                let offer = stale_lock::assess(&phone.root, later, &GIT)
                    .unwrap_or_else(|| panic!("killed after {delay} ms: not offered"));
                drop(_run);
                assert_eq!(
                    stale_lock::remove_within(
                        &phone.root,
                        &offer.token,
                        Duration::from_secs(60),
                        later,
                        &GIT,
                    ),
                    Ok(Removed::Removed),
                    "killed after {delay} ms on {volume}"
                );
            } else {
                fs::remove_file(lock).unwrap();
            }
        }
        // The next holder of the index lock removes a killed index copy.
        let leftovers = assert_whole(&phone.repo, "after the next commit");
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }
    let slot = phone.slot();
    let last = cycle(&slot, &credentials(), &GIT);
    assert!(
        matches!(last.code, "pushed" | "up-to-date"),
        "{last:?} on {volume}"
    );
    assert_eq!(phone.remote_tip(), head(&phone.repo));
    eprintln!(
        "GIT-KILL result=PASS kills={} stale_locks={stale_locks:?} remote_locks={remote_locks} {volume}",
        delays.len()
    );
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(90);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn the_background_commits_and_pushes_and_the_foreground_syncs() {
    let phone = Phone::new();
    let slot = Arc::new(phone.slot());
    start_worker(
        slot.clone(),
        GitSettings {
            policy: Policy::SyncAutomatically,
            interval: Duration::from_secs(10 * 60),
        },
        credentials(),
        &GIT,
    );
    // The worker's opening cycle finds nothing to do.
    wait_for("the opening cycle", || {
        let sync = last_attempt(&phone.root).sync;
        !sync.running && sync.at.is_some()
    });

    // Typed, saved, then the app goes to the background: one commit and its
    // push, long before the ten-minute cadence.
    let before = head(&phone.repo);
    phone.edit("pages/b.md", "- typed before switching apps\n");
    backgrounded_at(&phone.root);
    wait_for("the background push", || {
        head(&phone.repo) != before && phone.remote_tip() == head(&phone.repo)
    });
    let tip = phone.bare.find_commit(phone.remote_tip()).unwrap();
    assert_eq!(tip.message().ok(), Some(MESSAGE));
    let blob = tip
        .tree()
        .unwrap()
        .get_path(Path::new("pages/b.md"))
        .unwrap();
    assert_eq!(
        phone.bare.find_blob(blob.id()).unwrap().content(),
        b"- typed before switching apps\n"
    );

    // The laptop pushes while the phone sleeps; back in the foreground the
    // phone pulls at once.
    let theirs = phone.peer_pushes(&[("pages/a.md", Some("- from the laptop\n"))]);
    foregrounded_at(&phone.root);
    wait_for("the foreground pull", || head(&phone.repo) == theirs);
    assert_eq!(phone.disk("pages/a.md"), "- from the laptop\n");
    wait_for("the cycle's end", || {
        !last_attempt(&phone.root).sync.running
    });
    assert_eq!(
        last_attempt(&phone.root).sync.code.as_deref(),
        Some("pulled")
    );
    slot.background_cancelled.store(true, Ordering::Release);
}

/// Autocommits on this branch since `from` (exclusive).
fn autocommits_since(repo: &Repository, from: Oid) -> usize {
    let mut walk = repo.revwalk().unwrap();
    walk.push(head(repo)).unwrap();
    walk.hide(from).unwrap();
    walk.map(|oid| repo.find_commit(oid.unwrap()).unwrap())
        .filter(|c| c.message().ok() == Some(MESSAGE))
        .count()
}

/// D-20261101-GB: every background edge commits and pushes pending edits,
/// even inside one interval. Returning alone still does not force a commit.
#[test]
fn switching_apps_commits_and_pushes_each_edit_inside_one_interval() {
    let phone = Phone::new();
    let slot = Arc::new(phone.slot());
    let interval = Duration::from_secs(10 * 60);
    start_worker(
        slot.clone(),
        GitSettings {
            policy: Policy::SyncAutomatically,
            interval,
        },
        credentials(),
        &GIT,
    );
    wait_for("the opening cycle", || {
        let sync = last_attempt(&phone.root).sync;
        !sync.running && sync.at.is_some()
    });
    let start = head(&phone.repo);
    phone.edit("pages/b.md", "- switch 0\n");
    backgrounded_at(&phone.root);
    wait_for("the first background push", || {
        head(&phone.repo) != start && phone.remote_tip() == head(&phone.repo)
    });
    let first_commit = head(&phone.repo);
    let first = Instant::now();
    foregrounded_at(&phone.root);
    wait_for("the foreground cycle", || {
        !last_attempt(&phone.root).sync.running
    });
    // An edit published in the foreground is left pending until background.
    phone.edit("pages/b.md", "- switch 1\n");
    foregrounded_at(&phone.root);
    wait_for("the foreground without a forced commit", || {
        !last_attempt(&phone.root).sync.running
    });
    assert_eq!(head(&phone.repo), first_commit);
    backgrounded_at(&phone.root);
    wait_for("the second background push", || {
        head(&phone.repo) != first_commit && phone.remote_tip() == head(&phone.repo)
    });
    assert!(first.elapsed() < interval);
    assert_eq!(autocommits_since(&phone.repo, start), 2);
    let tip = phone.repo.find_commit(head(&phone.repo)).unwrap();
    let blob = tip
        .tree()
        .unwrap()
        .get_path(Path::new("pages/b.md"))
        .unwrap();
    assert_eq!(
        phone.repo.find_blob(blob.id()).unwrap().content(),
        b"- switch 1\n"
    );
    slot.background_cancelled.store(true, Ordering::Release);
}

#[test]
fn switching_apps_without_another_edit_makes_no_extra_commit() {
    let phone = Phone::new();
    let slot = Arc::new(phone.slot());
    start_worker(
        slot.clone(),
        GitSettings {
            policy: Policy::SyncAutomatically,
            interval: Duration::from_secs(10 * 60),
        },
        credentials(),
        &GIT,
    );
    wait_for("the opening cycle", || {
        let sync = last_attempt(&phone.root).sync;
        !sync.running && sync.at.is_some()
    });
    let start = head(&phone.repo);
    phone.edit("pages/b.md", "- switch once\n");
    backgrounded_at(&phone.root);
    wait_for("the background push", || {
        head(&phone.repo) != start && phone.remote_tip() == head(&phone.repo)
    });
    let committed = head(&phone.repo);
    foregrounded_at(&phone.root);
    wait_for("the foreground cycle", || {
        !last_attempt(&phone.root).sync.running
    });
    // If an unnecessary commit is attempted, this lock would report busy.
    fs::write(phone.repo.path().join("index.lock"), "held by the test\n").unwrap();
    // The background worker clears this even when there is nothing to push,
    // giving the assertion a completion signal without a fixed sleep.
    tine_owner::git_autocommit::test_hooks::mark_sync_running(&phone.root).unwrap();
    backgrounded_at(&phone.root);
    wait_for("the unchanged background edge", || {
        !last_attempt(&phone.root).sync.running
    });
    assert_eq!(head(&phone.repo), committed);
    assert_eq!(phone.remote_tip(), committed);
    assert_eq!(autocommits_since(&phone.repo, start), 1);
    assert!(last_attempt(&phone.root).refused.is_none());
    slot.background_cancelled.store(true, Ordering::Release);
}

/// Run explicitly with --ignored --nocapture. Measures the real background
/// worker, including its incremental repack at 50 commits, against file://.
#[test]
#[ignore = "unit-cost measurement, writes JSON evidence to TINE_GIT_COST_OUTPUT"]
fn measure_background_commit_unit_cost() {
    use std::collections::BTreeMap;

    fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
        fn visit(root: &Path, dir: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    visit(root, &path, files);
                } else {
                    files.insert(
                        path.strip_prefix(root)
                            .unwrap()
                            .to_string_lossy()
                            .into_owned(),
                        fs::read(path).unwrap(),
                    );
                }
            }
        }
        let mut files = BTreeMap::new();
        visit(root, root, &mut files);
        files
    }

    fn bytes(files: &BTreeMap<String, Vec<u8>>) -> i64 {
        files.values().map(|v| v.len() as i64).sum()
    }

    fn gc(root: &Path) {
        let result = std::process::Command::new("/usr/bin/git")
            .arg("-C")
            .arg(root)
            .args(["gc", "--prune=now"])
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    }

    let output = PathBuf::from(std::env::var_os("TINE_GIT_COST_OUTPUT").unwrap());
    fs::create_dir_all(&output).unwrap();
    let mut results = Vec::new();
    for blocks in [1, 60] {
        let phone = Phone::new();
        let page = |edit: usize| {
            (0..blocks)
                .map(|n| {
                    if n == 0 {
                        format!("- Small edit {edit:02}: a note to remember.\n")
                    } else {
                        format!("- Block {n:02}: some ordinary page text to keep unchanged.\n")
                    }
                })
                .collect::<String>()
        };
        phone.edit("pages/b.md", &page(0));
        commit_all(&phone.repo, "measurement baseline");
        assert_eq!(operation().push_upstream(&phone.root), Net::UpToDate);
        gc(&phone.root);
        let slot = Arc::new(phone.slot());
        start_worker(
            slot.clone(),
            GitSettings {
                policy: Policy::SyncAutomatically,
                interval: Duration::from_secs(10 * 60),
            },
            credentials(),
            &GIT,
        );
        wait_for("the opening cycle", || {
            let sync = last_attempt(&phone.root).sync;
            !sync.running && sync.at.is_some()
        });
        let initial = snapshot(phone.repo.path());
        let mut previous = initial.clone();
        let mut steps = Vec::new();
        for edit in 1..=50 {
            let old_tip = head(&phone.repo);
            let remote_before = snapshot(phone.bare.path());
            phone.edit("pages/b.md", &page(edit));
            backgrounded_at(&phone.root);
            wait_for("the measured background push", || {
                head(&phone.repo) != old_tip
                    && phone.remote_tip() == head(&phone.repo)
                    && !last_attempt(&phone.root).sync.running
            });
            let after = snapshot(phone.repo.path());
            let changed: BTreeMap<_, _> = after
                .iter()
                .filter(|(path, data)| previous.get(*path) != Some(*data))
                .map(|(path, data)| (path.clone(), data.len()))
                .collect();
            let remote_after = snapshot(phone.bare.path());
            let received_packs: BTreeMap<_, _> = remote_after
                .iter()
                .filter(|(path, _)| path.ends_with(".pack") && !remote_before.contains_key(*path))
                .map(|(path, data)| (path.clone(), data.len()))
                .collect();
            let new_objects: usize = changed
                .iter()
                .filter(|(path, _)| path.starts_with("objects/") && !previous.contains_key(*path))
                .map(|(_, len)| *len)
                .sum();
            if edit == 1 {
                assert!(
                    new_objects <= 100_000,
                    "small edit exceeds 100 KB: {new_objects}"
                );
            }
            steps.push(serde_json::json!({
                "edit": edit,
                "git_bytes": bytes(&after),
                "net_growth_bytes": bytes(&after) - bytes(&previous),
                "changed_files": changed,
                "new_object_bytes": new_objects,
                "remote_growth_bytes": bytes(&remote_after) - bytes(&remote_before),
                "received_pack_files": received_packs,
            }));
            previous = after;
        }
        gc(&phone.root);
        let collected = snapshot(phone.repo.path());
        results.push(serde_json::json!({
            "blocks": blocks,
            "page_bytes": page(1).len(),
            "baseline_git_bytes_after_gc": bytes(&initial),
            "after_50_git_bytes": bytes(&previous),
            "growth_50_without_git_gc_bytes": bytes(&previous) - bytes(&initial),
            "after_50_then_git_gc_bytes": bytes(&collected),
            "growth_50_after_git_gc_bytes": bytes(&collected) - bytes(&initial),
            "steps": steps,
        }));
        slot.background_cancelled.store(true, Ordering::Release);
        eprintln!("GIT-COST blocks={blocks} {}", results.last().unwrap());
    }
    fs::write(
        output.join("measurements.json"),
        serde_json::to_vec_pretty(&results).unwrap(),
    )
    .unwrap();
}

/// Backgrounded stays backgrounded until the foreground edge (review F1):
/// the automatic cycle, with its fetch and pull, waits however long the
/// app is away, and runs as soon as it comes back.
#[test]
fn the_background_never_fetches_or_pulls() {
    let phone = Phone::new();
    let slot = Arc::new(phone.slot());
    let interval = Duration::from_secs(3);
    start_worker(
        slot.clone(),
        GitSettings {
            policy: Policy::SyncAutomatically,
            interval,
        },
        credentials(),
        &GIT,
    );
    wait_for("the opening cycle", || {
        let sync = last_attempt(&phone.root).sync;
        !sync.running && sync.at.is_some()
    });
    let tracking = || {
        phone
            .repo
            .refname_to_id("refs/remotes/origin/main")
            .unwrap()
    };
    let (mine, seen) = (head(&phone.repo), tracking());
    let theirs = phone.peer_pushes(&[("pages/a.md", Some("- from the laptop\n"))]);
    backgrounded_at(&phone.root);
    // Past the interval and a worker tick: an automatic cycle would be due.
    std::thread::sleep(interval + TICK + Duration::from_secs(3));
    assert_eq!(head(&phone.repo), mine, "nothing pulled in the background");
    assert_eq!(tracking(), seen, "nothing fetched in the background");
    assert_eq!(phone.disk("pages/a.md"), "- one\n- two\n");

    foregrounded_at(&phone.root);
    wait_for("the foreground pull", || head(&phone.repo) == theirs);
    assert_eq!(phone.disk("pages/a.md"), "- from the laptop\n");
    slot.background_cancelled.store(true, Ordering::Release);
}

/// A worker that starts while the app is away starts away (review r2 B1):
/// a bind that ends after the person switched apps pulls nothing until the
/// app comes back.
#[test]
fn a_worker_started_while_away_waits_for_the_foreground() {
    let phone = Phone::new();
    let slot = Arc::new(phone.slot());
    let tracking = || {
        phone
            .repo
            .refname_to_id("refs/remotes/origin/main")
            .unwrap()
    };
    let (mine, seen) = (head(&phone.repo), tracking());
    let theirs = phone.peer_pushes(&[("pages/a.md", Some("- from the laptop\n"))]);
    backgrounded_at(&phone.root);
    start_worker(
        slot.clone(),
        GitSettings {
            policy: Policy::SyncAutomatically,
            interval: Duration::from_secs(3),
        },
        credentials(),
        &GIT,
    );
    // The opening cycle and a tick past the interval: both would pull.
    std::thread::sleep(TICK + Duration::from_secs(5));
    assert_eq!(head(&phone.repo), mine, "nothing pulled in the background");
    assert_eq!(tracking(), seen, "nothing fetched in the background");
    assert_eq!(phone.disk("pages/a.md"), "- one\n- two\n");

    foregrounded_at(&phone.root);
    wait_for("the foreground pull", || head(&phone.repo) == theirs);
    slot.background_cancelled.store(true, Ordering::Release);
}

/// "Sync now" pressed as the app leaves (review r2 FU1): the request waits
/// for the foreground, neither syncing in the background nor getting lost.
#[test]
fn a_sync_asked_for_while_away_runs_in_the_foreground() {
    let phone = Phone::new();
    let slot = Arc::new(phone.slot());
    start_worker(
        slot.clone(),
        GitSettings {
            policy: Policy::SyncOnDemand,
            interval: Duration::from_secs(10 * 60),
        },
        credentials(),
        &GIT,
    );
    let mine = head(&phone.repo);
    let theirs = phone.peer_pushes(&[("pages/a.md", Some("- from the laptop\n"))]);
    backgrounded_at(&phone.root);
    assert!(request_sync(&phone.root));
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(head(&phone.repo), mine, "nothing pulled in the background");
    assert_eq!(phone.disk("pages/a.md"), "- one\n- two\n");

    // On demand, coming back syncs only because the request waited.
    foregrounded_at(&phone.root);
    wait_for("the requested pull", || head(&phone.repo) == theirs);
    assert_eq!(phone.disk("pages/a.md"), "- from the laptop\n");
    slot.background_cancelled.store(true, Ordering::Release);
}

#[test]
fn commit_only_never_pushes_from_the_background() {
    let phone = Phone::new();
    let slot = Arc::new(phone.slot());
    start_worker(
        slot.clone(),
        GitSettings {
            policy: Policy::Commit,
            interval: Duration::from_secs(10 * 60),
        },
        credentials(),
        &GIT,
    );
    let remote = phone.remote_tip();
    phone.edit("pages/b.md", "- typed before switching apps\n");
    backgrounded_at(&phone.root);
    wait_for("the background commit", || {
        last_attempt(&phone.root).commit.is_some()
    });
    // A push would follow the commit at once.
    std::thread::sleep(Duration::from_secs(2));
    let mine = head(&phone.repo);
    assert_ne!(mine, remote);
    assert_eq!(phone.remote_tip(), remote, "commit only: nothing pushed");
    foregrounded_at(&phone.root);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        head(&phone.repo),
        mine,
        "the foreground syncs only automatic sync"
    );
    assert!(
        tine_owner::git_sync::push_pending(&phone.root, &GIT),
        "the commit waits for a sync the person starts"
    );
    slot.background_cancelled.store(true, Ordering::Release);
}

/// The `logseq/.tine-*` paths `commit`'s tree holds.
fn tine_own_in(repo: &Repository, commit: Oid) -> Vec<String> {
    let tree = repo.find_commit(commit).unwrap().tree().unwrap();
    let mut own = Vec::new();
    tree.walk(git2::TreeWalkMode::PreOrder, |dir, entry| {
        let path = format!("{dir}{}", entry.name().unwrap());
        if path.starts_with("logseq/.tine-") && entry.kind() == Some(git2::ObjectType::Blob) {
            own.push(path);
        }
        git2::TreeWalkResult::Ok
    })
    .unwrap();
    own
}

/// Review 1665982ce F1: a repository that tracks Logseq's `logseq/.recycle`
/// (Logseq deleted a page on another device) still syncs: the pull applies the
/// page's move into the trash.
#[test]
fn a_pulled_logseq_deletion_into_the_tracked_recycle_syncs() {
    let phone = Phone::new();
    let slot = phone.slot();
    let theirs = phone.peer_pushes(&[
        ("pages/gone.md", None),
        (
            "logseq/.recycle/pages_gone.md",
            Some("- deleted elsewhere\n"),
        ),
    ]);
    let pulled = cycle(&slot, &credentials(), &GIT);
    assert_eq!(pulled.code, "pulled", "{pulled:?}");
    assert_eq!(head(&phone.repo), theirs);
    assert!(!phone.root.join("pages/gone.md").exists());
    assert_eq!(
        phone.disk("logseq/.recycle/pages_gone.md"),
        "- deleted elsewhere\n"
    );
    slot.background_cancelled.store(true, Ordering::Release);
}

/// REG-SB1-GIT-TINE-OWN-TRASH (D-20261029-GT): a pulled deletion leaves this
/// device's trash copy on disk; the next pull's pre-pull autocommit must not
/// commit it and turn the fast-forward into `diverged`.
#[test]
fn a_pulled_deletion_does_not_make_the_next_pull_diverge() {
    let phone = Phone::new();
    let slot = phone.slot();
    phone.peer_pushes(&[("pages/gone.md", None)]);
    assert_eq!(cycle(&slot, &credentials(), &GIT).code, "pulled");
    assert!(
        phone.root.join("logseq/.recycle").is_dir(),
        "the pulled deletion keeps its bytes in this device's trash"
    );
    let theirs = phone.peer_pushes(&[("pages/a.md", Some("- from the laptop\n"))]);
    let next = cycle(&slot, &credentials(), &GIT);
    assert_eq!(next.code, "pulled", "{next:?}");
    assert_eq!(head(&phone.repo), theirs);
    assert_eq!(tine_own_in(&phone.repo, theirs), Vec::<String>::new());
    assert!(
        phone.root.join("logseq/.recycle").is_dir(),
        "the trash stays on disk"
    );
    slot.background_cancelled.store(true, Ordering::Release);
}

/// REG-SB1-GIT-TINE-OWN-TRASH: another Tine device (one that committed its
/// trash) pushes a deletion with its trash copy; this device's pull lands
/// without writing that copy, and its next commit untracks it in a commit of
/// its own.
#[test]
fn another_devices_trash_copy_does_not_stop_the_pull() {
    let phone = Phone::new();
    let slot = phone.slot();
    let laptop_trash = "logseq/.tine-trash/pages/20261029T000000Z__c.md";
    let theirs = phone.peer_pushes(&[("pages/c.md", None), (laptop_trash, Some("- lower case\n"))]);
    let next = cycle(&slot, &credentials(), &GIT);
    assert_eq!(next.code, "pulled", "{next:?}");
    assert_eq!(head(&phone.repo), theirs);
    assert!(!phone.root.join("pages/c.md").exists());
    assert!(
        !phone.root.join(laptop_trash).exists(),
        "a pull never writes Tine's own files"
    );
    // Nothing is staged under the published HEAD (the index's own entries
    // are the pulled commit's), and a no-op autocommit keeps it that way.
    let staged = |repo: &git2::Repository| {
        let mut index = repo.index().unwrap();
        index.read(true).unwrap();
        index.write_tree().unwrap()
    };
    let theirs_tree = phone.repo.find_commit(theirs).unwrap().tree_id();
    assert_eq!(
        staged(&phone.repo),
        theirs_tree,
        "nothing staged after the pull"
    );
    assert_eq!(
        commit_now(&phone.root, MESSAGE, &GIT).unwrap(),
        Outcome::Clean
    );
    assert_eq!(head(&phone.repo), theirs);
    assert_eq!(
        staged(&phone.repo),
        theirs_tree,
        "nor after a no-op autocommit"
    );

    // The next commit with a real change first untracks the laptop's copy.
    phone.edit("pages/a.md", "- edited here\n");
    let Ok(Outcome::Committed(mine)) = commit_now(&phone.root, MESSAGE, &GIT) else {
        panic!("the edit is committed");
    };
    assert_eq!(tine_own_in(&phone.repo, mine), Vec::<String>::new());
    let mine = phone.repo.find_commit(mine).unwrap();
    assert_eq!(mine.message().ok(), Some(MESSAGE));
    let untrack = mine.parent(0).unwrap();
    assert_eq!(untrack.message().ok(), Some(UNTRACK_MESSAGE));
    assert_eq!(untrack.parent_id(0).unwrap(), theirs);
    assert_eq!(
        staged(&phone.repo),
        mine.tree_id(),
        "nothing staged after it"
    );
    assert_eq!(cycle(&slot, &credentials(), &GIT).code, "pushed");
    assert_eq!(phone.remote_tip(), mine.id());
    slot.background_cancelled.store(true, Ordering::Release);
}

/// A bound graph after a restart: a fresh Store and page host on the same
/// app data, as the next launch has.
fn restarted(root: &Path, app_data: &Path) -> GraphSlot {
    let store = Arc::new(Store::open(root, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let mut slot = GraphSlot::new(store.clone(), root.to_path_buf());
    let host = PageHost::start_for_tests(&store, app_data).unwrap();
    *slot.host.get_mut().unwrap() = PageHostSlot::Running(host);
    slot
}

/// The child half of the pull kill test: one sync cycle (fetch, pull through
/// the page host, index, ref), unless the parent ends this process first.
fn pull_until_killed(root: &Path, app_data: &Path, marks: &Path) {
    tine_owner::git_open::configure_libgit2();
    let slot = restarted(root, app_data);
    fs::write(marks.join("ready"), "").unwrap();
    // A process that exited right after a finished pull (the previous
    // child) can leave that operation's draft vehicle, which the host
    // retires after the pull answers: this launch recovers it as unsaved
    // input and holds the pull until it is saved, as a resume may.
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut done = cycle(&slot, &credentials(), &GIT);
    while done.code.starts_with("pull-held") && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
        done = cycle(&slot, &credentials(), &GIT);
    }
    if let Some(path) = &done.path {
        fs::write(marks.join("path"), path).unwrap();
    }
    fs::write(marks.join("done"), done.code).unwrap();
}

const PULL_KILL_PAGES: usize = 150;

/// Version `i` of the laptop's commit: every numbered page rewritten, the
/// asset rewritten, `moving` renamed, and `extra` deleted (odd `i`) or
/// created (even `i`). Version 0 creates them all.
fn pull_kill_changes(i: usize) -> Vec<(String, Option<String>)> {
    let mut changes: Vec<(String, Option<String>)> = (0..PULL_KILL_PAGES)
        .map(|n| {
            let filler = "lorem ipsum ".repeat(20);
            (
                format!("pages/p{n}.md"),
                Some(format!("- page {n} version {i}\n- {filler}\n")),
            )
        })
        .collect();
    changes.push(("assets/data.txt".into(), Some(format!("asset {i}\n"))));
    if i > 0 {
        changes.push((format!("pages/moving {}.md", i - 1), None));
    }
    changes.push((
        format!("pages/moving {i}.md"),
        Some("- a page the laptop renames every time\n".into()),
    ));
    changes.push((
        "pages/extra.md".into(),
        i.is_multiple_of(2).then(|| format!("- extra {i}\n")),
    ));
    changes
}

#[derive(Debug, Default)]
struct PullKills {
    untouched: u32,
    partial: u32,
    index_at_u: u32,
    landed: u32,
    finished: u32,
    locks_removed: u32,
    held_resumes: u32,
    max_resume_cycles: usize,
}

/// Preserve the inputs to the resume/autocommit decision. A divergent commit
/// can contain only U blobs, so listing just bytes outside H/U misses the
/// partial tree that was committed, index-only changes and file-mode changes.
fn pull_kill_state(repo: &Repository, h: Oid, u: Oid) -> Vec<String> {
    let mut state = vec![format!(
        "HEAD={} H={h} U={u} upstream={:?}",
        head(repo),
        repo.refname_to_id("refs/remotes/origin/main")
    )];
    let tree_entry = |commit: Oid, path: &str| {
        repo.find_commit(commit)
            .and_then(|commit| commit.tree())
            .and_then(|tree| tree.get_path(Path::new(path)))
            .ok()
            .map(|entry| (entry.id(), entry.filemode()))
    };
    let mut index = repo.index().unwrap();
    index.read(true).unwrap();
    let mut options = git2::StatusOptions::new();
    options
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false)
        .exclude_submodules(true)
        .renames_head_to_index(false)
        .renames_index_to_workdir(false);
    match repo.statuses(Some(&mut options)) {
        Err(error) => state.push(format!("status error: {error}")),
        Ok(statuses) => {
            for entry in statuses.iter() {
                let path = String::from_utf8_lossy(entry.path_bytes());
                if tine_temp(&path) || tine_own(path.as_bytes()) {
                    continue;
                }
                let full = repo.workdir().unwrap().join(path.as_ref());
                let disk = Oid::hash_file(git2::ObjectType::Blob, &full);
                let metadata =
                    fs::symlink_metadata(&full).map(|m| (m.len(), m.modified(), m.permissions()));
                state.push(format!(
                    "{path:?} status={:?} H={:?} U={:?} index={:?} disk={disk:?} metadata={metadata:?}",
                    entry.status(),
                    tree_entry(h, &path),
                    tree_entry(u, &path),
                    index.get_path(Path::new(path.as_ref()), 0).map(|e| (e.id, e.mode)),
                ));
            }
        }
    }
    state
}

/// The OS ends the app in the middle of a pull: during the fetch, between
/// the page host's publications, during the non-page writes, around the
/// index and the ref (s3.7 P1/P2 with a real process cut, not a test hook).
/// The kill is SIGKILL on Unix and TerminateProcess on Windows. After each
/// one: every pulled path holds whole H or U bytes, the branch is at H or U
/// and, at U, every changed path and index entry is U's. The next launch
/// then lands exactly U (no autocommit of the half-applied tree, P3) with
/// the deleted page's H bytes in the graph trash.
#[test]
fn a_pull_the_os_ends_resumes_to_the_fetched_tip() {
    if let Some(root) = std::env::var_os("TINE_GIT_PULL_KILL_CHILD") {
        let app = std::env::var_os("TINE_GIT_PULL_KILL_APP").unwrap();
        let marks = std::env::var_os("TINE_GIT_PULL_KILL_MARKS").unwrap();
        pull_until_killed(Path::new(&root), Path::new(&app), Path::new(&marks));
        return;
    }
    let phone = Phone::new();
    let volume = describe_volume(phone.root.parent().unwrap());
    let marks = phone.private.join("marks");
    fs::create_dir_all(&marks).unwrap();
    let name = format!(
        "{}::a_pull_the_os_ends_resumes_to_the_fetched_tip",
        module_path!().split_once("::").unwrap().1
    );
    let blob_at = |repo: &Repository, commit: Oid, path: &str| {
        let tree = repo.find_commit(commit).unwrap().tree().unwrap();
        tree.get_path(Path::new(path)).ok().map(|e| e.id())
    };
    let on_disk = |path: &str| {
        let full = phone.root.join(path);
        full.is_file()
            .then(|| Oid::hash_file(git2::ObjectType::Blob, &full).unwrap())
    };
    // One child per pull: `None` lets it finish, `Some(d)` kills it `d`
    // after it is ready. Returns its cycle code if it finished.
    let run = |kill: Option<Duration>| -> (Option<String>, Duration) {
        for mark in ["ready", "done", "path"] {
            let _ = fs::remove_file(marks.join(mark));
        }
        let mut child = std::process::Command::new(tine_store::test_binary::own_test_binary())
            .args(["--exact", &name, "--nocapture", "--test-threads=1"])
            .env("TINE_GIT_PULL_KILL_CHILD", &phone.root)
            .env("TINE_GIT_PULL_KILL_APP", &phone.app_data)
            .env("TINE_GIT_PULL_KILL_MARKS", &marks)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(120);
        while !marks.join("ready").exists() {
            assert!(Instant::now() < deadline, "the child never started");
            assert!(child.try_wait().unwrap().is_none(), "the child exited");
            std::thread::sleep(Duration::from_millis(1));
        }
        let started = Instant::now();
        match kill {
            Some(delay) => {
                std::thread::sleep(delay);
                child.kill().unwrap();
                child.wait().unwrap();
            }
            None => assert!(child.wait().unwrap().success(), "the child failed"),
        }
        let elapsed = started.elapsed();
        (fs::read_to_string(marks.join("done")).ok(), elapsed)
    };
    let mut kills = PullKills::default();
    let mut orphan_temps = std::collections::BTreeSet::new();
    let mut timing = Duration::ZERO;
    // Latest kill that left nothing at U; latest that left the branch at H;
    // earliest that found the branch at U (or the cycle finished).
    let (mut untouched, mut at_h, mut moved) = (Duration::ZERO, Duration::ZERO, Duration::MAX);
    let fractions = [0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.2];
    let (mut bisect_pages, mut bisect_ref) = (0, 0);
    // Pull times vary between children (a loaded runner), so a later kill
    // can land earlier in the pull than an earlier, shorter one did: the two
    // bounds may cross, and the midpoint is then taken the other way round.
    let mid = |a: Duration, b: Duration| a.min(b) + a.abs_diff(b) / 2;
    let mut i = 0;
    loop {
        let kill = if i < 2 {
            None
        } else if i - 2 < fractions.len() {
            Some(timing.mul_f64(fractions[i - 2]))
        } else if kills.partial == 0 && bisect_pages < 14 {
            // Bisect between nothing and landed until a kill lands inside
            // the page writes (required below).
            bisect_pages += 1;
            Some(mid(untouched, moved.min(timing * 2)))
        } else if kills.landed + kills.index_at_u == 0 && bisect_ref < 8 {
            // Then try for the barrier, index and ref window (recorded,
            // not required: it is a few milliseconds wide).
            bisect_ref += 1;
            Some(mid(at_h, moved.min(timing * 2)))
        } else {
            break;
        };
        let h = head(&phone.repo);
        let changes = pull_kill_changes(i);
        let borrowed: Vec<(&str, Option<&str>)> = changes
            .iter()
            .map(|(p, t)| (p.as_str(), t.as_deref()))
            .collect();
        let u = phone.peer_pushes(&borrowed);
        let (done, elapsed) = run(kill);
        if kill.is_none() {
            let path = fs::read_to_string(marks.join("path")).ok();
            assert_eq!(
                done.as_deref(),
                Some("pulled"),
                "unkilled pull {i}: {path:?}"
            );
            if i == 1 {
                timing = elapsed;
            }
        }
        let what = format!("pull {i} killed after {kill:?} (done {done:?}) on {volume}");

        // What the killed process left.
        let repo = Repository::open(&phone.root).unwrap();
        let leftovers = assert_whole(&repo, &what);
        let at = head(&repo);
        assert!(at == h || at == u, "{what}: the branch is at {at}");
        let index = repo.index().unwrap();
        let (mut some_u, mut index_u) = (false, false);
        for (path, _) in &changes {
            let (bh, bu) = (blob_at(&phone.bare, h, path), blob_at(&phone.bare, u, path));
            let disk = on_disk(path);
            assert!(
                disk == bh || disk == bu,
                "{what}: {path} holds neither H's nor U's bytes"
            );
            let entry = index.get_path(Path::new(path), 0).map(|e| e.id);
            assert!(entry == bh || entry == bu, "{what}: {path} index entry");
            if at == u {
                assert_eq!(disk, bu, "{what}: at U, {path} is not U's");
                assert_eq!(entry, bu, "{what}: at U, {path}'s index entry");
            }
            some_u |= bh != bu && disk == bu;
            index_u |= bh != bu && entry == bu;
        }
        if done.is_some() {
            kills.finished += 1;
        } else if at == u {
            kills.landed += 1;
        } else if some_u {
            kills.partial += 1;
            kills.index_at_u += u32::from(index_u);
        } else {
            kills.untouched += 1;
        }
        if let Some(delay) = kill {
            if at == u || done.is_some() {
                moved = moved.min(delay);
            } else {
                at_h = at_h.max(delay);
                if !some_u {
                    untouched = untouched.max(delay);
                }
            }
        }
        // ADR 0078 §1: Tine never removes a lock a killed process left;
        // the person does, as Settings tells them.
        for lock in leftovers
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e == "lock"))
        {
            kills.locks_removed += 1;
            fs::remove_file(lock).unwrap();
        }
        drop(index);

        // The next launch resumes and lands exactly U.
        let killed_state = pull_kill_state(&repo, h, u);
        let slot = restarted(&phone.root, &phone.app_data);
        let mut codes = Vec::new();
        let mut resume_decisions = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(60);
        while head(&repo) != u && Instant::now() < deadline {
            if !codes.is_empty() {
                std::thread::sleep(Duration::from_millis(200));
            }
            tine_owner::git_pull::test_hook::record_resume();
            codes.push(cycle(&slot, &credentials(), &GIT));
            resume_decisions.push(tine_owner::git_pull::test_hook::take_resume_notes());
            // Any other code already violates the assertion below. Stop at
            // the first unexpected response to preserve that transition.
            if !matches!(
                codes.last().unwrap().code,
                "pulled" | "up-to-date" | "pull-held-unsaved" | "pull-held-changed"
            ) {
                break;
            }
        }
        kills.max_resume_cycles = kills.max_resume_cycles.max(codes.len());
        kills.held_resumes += u32::from(codes.len() > 1);
        if head(&repo) != u {
            // Name what the resume committed or left that is neither H's
            // nor U's (the bytes, or the commit's path list).
            let mut odd = Vec::new();
            let at = head(&repo);
            if at != h {
                let (ht, at_tree) = (
                    phone.repo.find_commit(h).unwrap().tree().unwrap(),
                    repo.find_commit(at).unwrap().tree().unwrap(),
                );
                let diff = repo
                    .diff_tree_to_tree(Some(&ht), Some(&at_tree), None)
                    .unwrap();
                for delta in diff.deltas() {
                    let path = delta.new_file().path().or(delta.old_file().path());
                    let path = path.unwrap().to_string_lossy().into_owned();
                    odd.push(format!(
                        "committed {path} {:?}: {:?}/{:?} -> {:?}/{:?}; U={:?}",
                        delta.status(),
                        delta.old_file().id(),
                        delta.old_file().mode(),
                        delta.new_file().id(),
                        delta.new_file().mode(),
                        blob_at(&phone.bare, u, &path),
                    ));
                }
            }
            for (path, _) in &changes {
                let (bh, bu) = (blob_at(&phone.bare, h, path), blob_at(&phone.bare, u, path));
                let disk = on_disk(path);
                if disk != bh && disk != bu {
                    let text = fs::read_to_string(phone.root.join(path)).unwrap_or_default();
                    odd.push(format!("disk {path} {:?}", text.lines().next()));
                }
            }
            let failed_state = pull_kill_state(&repo, h, u);
            panic!(
                "{what}: resumed {codes:?}; changes from H: {odd:#?}; \
                 killed state: {killed_state:#?}; P3 decisions: {resume_decisions:#?}; \
                 failed state: {failed_state:#?}"
            );
        }
        // A pull killed inside a page-host operation leaves that operation's
        // durable custody in app data. The restarted host finishes it first;
        // until then the pull is held (its page has input, or the store has
        // not yet seen the host's writes), never diverged or refused.
        assert!(
            codes.iter().all(|c| matches!(
                c.code,
                "pulled" | "up-to-date" | "pull-held-unsaved" | "pull-held-changed"
            )),
            "{what}: resumed {codes:?}; killed state: {killed_state:#?}; \
             P3 decisions: {resume_decisions:#?}"
        );
        let index = Repository::open(&phone.root).unwrap().index().unwrap();
        for (path, _) in &changes {
            let bu = blob_at(&phone.bare, u, path);
            assert_eq!(on_disk(path), bu, "{what}: resumed {path}");
            assert_eq!(index.get_path(Path::new(path), 0).map(|e| e.id), bu);
        }
        let dirty: Vec<String> = repo
            .statuses(Some(git2::StatusOptions::new().include_untracked(true)))
            .unwrap()
            .iter()
            .filter_map(|s| s.path().ok().map(str::to_owned))
            // Tine's own files, and this device's untracked trash (never committed).
            .filter(|p| !p.starts_with("logseq/.tine-") && !p.starts_with("logseq/.recycle/"))
            .collect();
        // A publication the kill interrupted leaves its hidden temp file,
        // as any crash does; autocommit and the watcher skip it.
        let (temps, dirty): (Vec<String>, Vec<String>) =
            dirty.into_iter().partition(|p| tine_temp(p));
        orphan_temps.extend(temps);
        assert!(dirty.is_empty(), "{what}: resumed with {dirty:?}");
        assert!(assert_whole(&repo, &what).is_empty(), "{what}: leftovers");
        if i % 2 == 1 {
            // The deleted page's H bytes are in the trash (A-TRASH-COUPLED).
            let kept = format!("- extra {}\n", i - 1);
            let trash = phone.root.join("logseq/.recycle");
            assert!(
                fs::read_dir(&trash).unwrap().flatten().any(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .ends_with("__pages_extra.md")
                        && fs::read_to_string(e.path()).ok().as_deref() == Some(kept.as_str())
                }),
                "{what}: the deleted page is not in the trash"
            );
        }
        // The cadence commit (the trash copy) and its push, before the
        // laptop's next commit, as an idle app's interval would.
        assert!(matches!(
            commit_now(&phone.root, MESSAGE, &GIT),
            Ok(Outcome::Committed(_) | Outcome::Clean)
        ));
        let pushed = cycle(&slot, &credentials(), &GIT);
        assert!(matches!(pushed.code, "pushed" | "up-to-date"), "{pushed:?}");
        drop(slot);
        i += 1;
    }
    assert!(
        kills.partial > 0,
        "no kill landed inside the pull's writes: {kills:?}, one pull takes {timing:?}"
    );
    eprintln!(
        "GIT-PULL-KILL result=PASS pulls={i} pages={PULL_KILL_PAGES} one_pull={timing:?} {kills:?} orphan_temps={} {volume}",
        orphan_temps.len()
    );
}

// ---- a stale index.lock (GS-LOCK) -------------------------------------------------

use std::time::SystemTime;
use tine_owner::git_stale_lock::{self as stale_lock, Refusal, Removed, StaleLock, STALE_AFTER};

/// An empty `index.lock`, as a commit the OS ended leaves it, last changed
/// `age` ago.
fn left_lock(phone: &Phone, age: Duration) -> PathBuf {
    let lock = phone.repo.path().join("index.lock");
    fs::write(&lock, "").unwrap();
    set_age(&lock, age);
    lock
}

fn set_age(path: &Path, age: Duration) {
    fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(SystemTime::now() - age)
        .unwrap();
}

/// The offer as the worker computes it, holding RUN_LOCK for as long as
/// another test's commit takes (the worker's own check gives up after
/// 250 ms instead).
fn offered(root: &Path) -> Option<StaleLock> {
    let _run = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    stale_lock::assess(root, SystemTime::now(), &GIT)
}

fn click(root: &Path, token: &str) -> Result<Removed, Refusal> {
    stale_lock::remove_within(
        root,
        token,
        Duration::from_secs(60),
        SystemTime::now(),
        &GIT,
    )
}

/// Before GS-LOCK a lock a killed commit left kept every commit busy until
/// someone removed it by hand. Now Tine offers it, and the click recovers the
/// commit.
#[test]
fn a_stale_index_lock_is_offered_and_removing_it_recovers_the_commit() {
    let phone = Phone::new();
    let lock = left_lock(&phone, STALE_AFTER + Duration::from_secs(60));
    phone.edit("pages/b.md", "- typed before the kill\n");
    assert_eq!(commit_now(&phone.root, MESSAGE, &GIT), Err(Unusable::Busy));
    let offer = offered(&phone.root).expect("a stale empty lock is offered");
    assert_eq!(PathBuf::from(&offer.path), lock);
    assert_eq!(click(&phone.root, &offer.token), Ok(Removed::Removed));
    assert!(!lock.exists());
    let leftovers: Vec<_> = fs::read_dir(phone.repo.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("tine-stale-index-"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    assert!(matches!(
        commit_now(&phone.root, MESSAGE, &GIT),
        Ok(Outcome::Committed(_))
    ));
    assert_eq!(offered(&phone.root), None);
}

#[test]
fn a_fresh_or_future_index_lock_is_not_offered() {
    let phone = Phone::new();
    let lock = left_lock(&phone, Duration::ZERO);
    assert_eq!(offered(&phone.root), None, "just created");
    set_age(&lock, STALE_AFTER - Duration::from_secs(60));
    assert_eq!(offered(&phone.root), None, "nine minutes old");
    fs::OpenOptions::new()
        .write(true)
        .open(&lock)
        .unwrap()
        .set_modified(SystemTime::now() + Duration::from_secs(3600))
        .unwrap();
    assert_eq!(offered(&phone.root), None, "a time in the future");
    assert_eq!(commit_now(&phone.root, MESSAGE, &GIT), Err(Unusable::Busy));
    assert!(lock.exists());
}

/// A git program writes the new index into its lock; `git commit -a` holds
/// that lock for as long as its editor is open. Old or not, it is not offered.
#[test]
fn an_index_lock_with_content_is_not_offered() {
    let phone = Phone::new();
    let lock = phone.repo.path().join("index.lock");
    fs::copy(phone.repo.path().join("index"), &lock).unwrap();
    set_age(&lock, STALE_AFTER * 6);
    assert_eq!(offered(&phone.root), None);
    assert!(lock.exists());
}

#[test]
fn no_offer_and_no_removal_while_tine_runs_a_git_operation() {
    let phone = Phone::new();
    let lock = left_lock(&phone, STALE_AFTER * 2);
    let token = offered(&phone.root).unwrap().token;
    let (held, release) = (
        std::sync::mpsc::channel::<()>(),
        std::sync::mpsc::channel::<()>(),
    );
    let (held_tx, held_rx) = held;
    let (release_tx, release_rx) = release;
    let operation = std::thread::spawn(move || {
        let _run = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        held_tx.send(()).unwrap();
        release_rx.recv().unwrap();
    });
    held_rx.recv().unwrap();
    assert_eq!(stale_lock::offer(&phone.root, &GIT), None);
    assert_eq!(
        stale_lock::remove_within(
            &phone.root,
            &token,
            Duration::from_millis(100),
            SystemTime::now(),
            &GIT,
        ),
        Err(Refusal::TineBusy)
    );
    assert!(lock.exists());
    release_tx.send(()).unwrap();
    operation.join().unwrap();
    assert_eq!(click(&phone.root, &token), Ok(Removed::Removed));
}

/// The click rechecks the lock it was offered: one changed since (a git
/// program took it up again), even one still old, stays.
#[test]
fn the_click_refuses_a_lock_that_changed_since_the_offer() {
    let phone = Phone::new();
    let lock = left_lock(&phone, STALE_AFTER * 2);
    let token = offered(&phone.root).unwrap().token;
    set_age(&lock, STALE_AFTER + Duration::from_secs(30));
    assert_eq!(click(&phone.root, &token), Err(Refusal::Changed));
    assert!(lock.exists());
    set_age(&lock, Duration::ZERO);
    assert_eq!(click(&phone.root, &token), Err(Refusal::Changed));
    assert!(lock.exists());
    fs::write(&lock, "a git program's new index").unwrap();
    set_age(&lock, STALE_AFTER * 2);
    let now = offered(&phone.root);
    assert_eq!(now, None, "content: not offered any more");
    // A lock someone else removed meanwhile is simply gone.
    fs::remove_file(&lock).unwrap();
    assert_eq!(click(&phone.root, &token), Ok(Removed::Gone));
}

/// A suspended Tine may resume after someone removed its lock and another
/// client took it. It must neither install an old index nor unlink that lock.
#[test]
fn an_index_lock_replaced_while_tine_held_it_is_never_installed_or_deleted() {
    let phone = Phone::new();
    let _run = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let repo = tine_owner::git_run::open_repo_at(&phone.root, &GIT).unwrap();
    let before = fs::read(phone.repo.path().join("index")).unwrap();
    let mut held = repo.lock_index(false).unwrap();
    held.index.clear().unwrap();
    let lock = phone.repo.path().join("index.lock");
    // Keep the original alive so neither Windows deletion semantics nor
    // inode reuse makes this test depend on the host filesystem's timing.
    fs::rename(&lock, phone.repo.path().join("original.lock")).unwrap();
    fs::write(&lock, "").unwrap();
    let error = held
        .install()
        .expect_err("a lost lock must refuse the install");
    assert!(
        error
            .to_string()
            .contains("the index lock was removed while Tine held it"),
        "{error}"
    );
    assert_eq!(fs::read(phone.repo.path().join("index")).unwrap(), before);
    drop(held);
    assert_eq!(fs::read(lock).unwrap(), b"");
}

#[test]
fn an_index_lock_removed_while_tine_held_it_cannot_install() {
    let phone = Phone::new();
    let _run = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let repo = tine_owner::git_run::open_repo_at(&phone.root, &GIT).unwrap();
    let before = fs::read(phone.repo.path().join("index")).unwrap();
    let mut held = repo.lock_index(false).unwrap();
    held.index.clear().unwrap();
    fs::rename(
        phone.repo.path().join("index.lock"),
        phone.repo.path().join("original.lock"),
    )
    .unwrap();
    assert!(held.install().is_err());
    drop(held);
    assert_eq!(fs::read(phone.repo.path().join("index")).unwrap(), before);
    assert!(!phone.repo.path().join("index.lock").exists());
}

#[test]
fn dropping_an_index_lock_never_deletes_a_replacement() {
    let phone = Phone::new();
    let _run = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let repo = tine_owner::git_run::open_repo_at(&phone.root, &GIT).unwrap();
    let held = repo.lock_index(false).unwrap();
    let lock = phone.repo.path().join("index.lock");
    fs::rename(&lock, phone.repo.path().join("original.lock")).unwrap();
    fs::write(&lock, "").unwrap();
    drop(held);
    assert_eq!(fs::read(lock).unwrap(), b"");
}

#[test]
fn a_stale_lock_is_not_offered_during_a_merge_or_with_detached_head() {
    let phone = Phone::new();
    let lock = left_lock(&phone, STALE_AFTER * 2);
    let token = offered(&phone.root).unwrap().token;
    fs::write(
        phone.repo.path().join("MERGE_HEAD"),
        head(&phone.repo).to_string(),
    )
    .unwrap();
    assert_eq!(offered(&phone.root), None);
    assert!(matches!(
        click(&phone.root, &token),
        Err(Refusal::Failed(_))
    ));
    assert!(lock.exists());
    fs::remove_file(phone.repo.path().join("MERGE_HEAD")).unwrap();
    phone.repo.set_head_detached(head(&phone.repo)).unwrap();
    assert_eq!(offered(&phone.root), None);
    assert!(matches!(
        click(&phone.root, &token),
        Err(Refusal::Failed(_))
    ));
    assert!(lock.exists());
}

/// Replacement in the stat-to-rename window must give the new lock back,
/// retaining the file itself, rather than merely reporting a changed token.
#[test]
fn a_lock_replaced_between_check_and_move_is_linked_back_never_deleted() {
    // Exercise link-back on the private filesystem even when the mobile
    // suite puts graphs on a provider that does not support hard links.
    let private = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(private.path()).unwrap();
    let repo = Repository::init(&root).unwrap();
    let lock = repo.path().join("index.lock");
    fs::write(&lock, "").unwrap();
    set_age(&lock, STALE_AFTER * 2);
    let token = offered(&root).unwrap().token;
    let replacement = repo.path().join("replacement.lock");
    fs::write(&replacement, "").unwrap();
    let identity = same_file::Handle::from_file(fs::File::open(&replacement).unwrap()).unwrap();
    let replacement_token = stale_lock::token(&fs::symlink_metadata(&replacement).unwrap());
    assert_ne!(replacement_token, token);
    let original = repo.path().join("original.lock");
    let target = lock.clone();
    stale_lock::before_move_test_hook(move || {
        fs::rename(&target, original).unwrap();
        fs::rename(replacement, target).unwrap();
    });
    let probe = root.join("link-probe");
    fs::write(&probe, "").unwrap();
    let links = fs::hard_link(&probe, root.join("link-probe-2")).is_ok();
    let refused = click(&root, &token);
    // Android denies hard links even in app-private storage, so link-back
    // falls to the contract's no-link outcome: the replacement is kept
    // under the aside name the refusal gives, never deleted.
    if cfg!(target_os = "android") && !links {
        let Err(Refusal::Failed(message)) = &refused else {
            panic!("{refused:?}");
        };
        let aside = fs::read_dir(repo.path())
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("tine-stale-index-")
            })
            .unwrap();
        assert!(message.contains(&aside.display().to_string()), "{message}");
        assert_eq!(same_file::Handle::from_path(&aside).unwrap(), identity);
        assert!(!lock.exists());
        return;
    }
    assert_eq!(refused, Err(Refusal::Changed));
    assert_eq!(same_file::Handle::from_path(&lock).unwrap(), identity);
    // NTFS tunnelling gives a name re-created within 15 s the old entry's
    // creation time, so on Windows only size and mtime carry over.
    let carried = |token: String| match cfg!(windows) {
        true => token.rsplit_once(':').unwrap().0.to_string(),
        false => token,
    };
    assert_eq!(
        carried(stale_lock::token(&fs::symlink_metadata(lock).unwrap())),
        carried(replacement_token)
    );
    assert!(fs::read_dir(repo.path()).unwrap().all(|e| {
        !e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("tine-stale-index-")
    }));
}

/// Only `index.lock` is ever offered or removed: a branch lock a killed
/// commit left stays for the person, and Settings goes on naming it.
#[test]
fn removing_a_stale_index_lock_leaves_ref_locks_alone() {
    let phone = Phone::new();
    let branch = phone.repo.path().join("refs/heads/main.lock");
    fs::write(&branch, "").unwrap();
    set_age(&branch, STALE_AFTER * 2);
    assert_eq!(offered(&phone.root), None, "a branch lock alone");
    left_lock(&phone, STALE_AFTER * 2);
    let token = offered(&phone.root).unwrap().token;
    assert_eq!(click(&phone.root, &token), Ok(Removed::Removed));
    assert!(branch.exists());
    phone.edit("pages/b.md", "- typed before the kill\n");
    assert_eq!(commit_now(&phone.root, MESSAGE, &GIT), Err(Unusable::Busy));
    assert!(held_lock(&phone.root)
        .unwrap()
        .ends_with("refs/heads/main.lock"));
    fs::remove_file(branch).unwrap();
}

/// End to end on the worker: the phone goes to the background, the commit
/// finds the lock a killed commit left, the notice offers it under the
/// commit-only policy too, and after the click the worker commits at once.
#[test]
fn the_worker_offers_a_stale_lock_and_commits_after_the_click() {
    let phone = Phone::new();
    let lock = left_lock(&phone, STALE_AFTER * 2);
    let slot = Arc::new(phone.slot());
    start_worker(
        slot.clone(),
        GitSettings {
            policy: Policy::Commit,
            interval: Duration::from_secs(10 * 60),
        },
        credentials(),
        &GIT,
    );
    let before = head(&phone.repo);
    phone.edit("pages/b.md", "- typed before switching apps\n");
    backgrounded_at(&phone.root);
    wait_for("the offer", || {
        last_attempt(&phone.root).stale_lock_offer.is_some()
    });
    foregrounded_at(&phone.root);
    let notice = tine_owner::git_status::notice_for(Policy::Commit, &phone.root).unwrap();
    assert_eq!(notice.code.as_deref(), Some("stale-lock"));
    assert!(notice.persistent);
    let offer = notice.stale_lock.unwrap();
    assert_eq!(PathBuf::from(&offer.path), lock);
    assert_eq!(
        tine_owner::git_status::notice_for(Policy::Off, &phone.root),
        None
    );
    assert_eq!(
        stale_lock::remove(&phone.root, &offer.token, &GIT),
        Ok(Removed::Removed)
    );
    assert!(lock_removed(&phone.root, false));
    wait_for("the commit after the click", || head(&phone.repo) != before);
    wait_for("the offer to clear", || {
        last_attempt(&phone.root).stale_lock_offer.is_none()
    });
    assert_eq!(
        tine_owner::git_status::notice_for(Policy::Commit, &phone.root),
        None
    );
    slot.background_cancelled.store(true, Ordering::Release);
}

#[test]
fn the_sync_worker_offers_a_stale_lock_and_pushes_after_the_click() {
    let phone = Phone::new();
    left_lock(&phone, STALE_AFTER * 2);
    let slot = Arc::new(phone.slot());
    start_worker(
        slot.clone(),
        GitSettings {
            policy: Policy::SyncOnDemand,
            interval: Duration::from_secs(10 * 60),
        },
        credentials(),
        &GIT,
    );
    let before = phone.remote_tip();
    phone.edit("pages/b.md", "- waiting to sync\n");
    assert!(request_sync(&phone.root));
    wait_for("the busy sync cycle and offer", || {
        let last = last_attempt(&phone.root);
        !last.sync.running
            && matches!(last.sync.code.as_deref(), Some("busy" | "pull-held-busy"))
            && last.stale_lock_offer.is_some()
    });
    let notice = tine_owner::git_status::notice_for(Policy::SyncOnDemand, &phone.root).unwrap();
    let offer = notice.stale_lock.unwrap();
    assert_eq!(click(&phone.root, &offer.token), Ok(Removed::Removed));
    assert!(lock_removed(&phone.root, true));
    wait_for("the push after the click", || phone.remote_tip() != before);
    wait_for("the sync to finish and offer to clear", || {
        let last = last_attempt(&phone.root);
        !last.sync.running && last.stale_lock_offer.is_none()
    });
    assert_eq!(phone.remote_tip(), head(&phone.repo));
    let remote_commit = phone.bare.find_commit(phone.remote_tip()).unwrap();
    let blob = remote_commit
        .tree()
        .unwrap()
        .get_path(Path::new("pages/b.md"))
        .unwrap()
        .id();
    assert_eq!(
        phone.bare.find_blob(blob).unwrap().content(),
        b"- waiting to sync\n"
    );
    slot.background_cancelled.store(true, Ordering::Release);
}

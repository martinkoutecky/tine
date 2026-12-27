//! Focused native/filesystem target: cargo test -p tine-store --lib page_host::production_tests
//! Runs unchanged on Linux, Windows/NTFS and macOS/APFS. Native power cuts are
//! deliberately excluded; ModelFs owns those claims.
use super::drafts::{self, Stage, Vehicle};
use super::driver::BindingIo;
use super::io::{HostIo, Phase, Witness};
use super::production::ProductionIo;
use super::tests::{gives_up, text};
use super::*;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use tine_store::test_host_probes::PUBLICATION_READ_HOOK;

#[path = "production_guard_tests.rs"]
mod guard_tests;
#[path = "production_crash_tests.rs"]
mod production_crash_tests;
#[path = "production_move_crash_tests.rs"]
mod production_move_crash_tests;
#[path = "production_read_back_tests.rs"]
mod production_read_back_tests;
#[path = "settle_tests.rs"]
mod settle_tests;
#[path = "storage_acceptance_tests.rs"]
mod storage_acceptance_tests;

struct Fixture {
    graph: PathBuf,
    app: PathBuf,
    trash: PathBuf,
    host: Host<ProductionIo>,
    // Drop native handles before removing the sandbox, including on Windows.
    root: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let root = if let Some(base) = std::env::var_os("TINE_HOST_FS_ROOT") {
            tempfile::tempdir_in(base).unwrap()
        } else {
            tempfile::tempdir().unwrap()
        };
        Self::in_empty_root(root)
    }

    /// Only initialize a fresh directory owned by this fixture.
    fn in_empty_root(root: tempfile::TempDir) -> Self {
        assert!(fs::symlink_metadata(root.path()).unwrap().is_dir());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
        let graph = root.path().join("graph");
        let app = root.path().join("app");
        let trash = graph.join("logseq/.recycle");
        fs::create_dir_all(&graph).unwrap();
        fs::create_dir_all(&app).unwrap();
        fs::create_dir_all(&trash).unwrap();
        fs::write(graph.join("a.md"), b"A").unwrap();
        fs::write(graph.join("b.md"), b"B").unwrap();
        let io = ProductionIo::attach(&graph, &app, "test-graph", &trash);
        let locks = ["a.md", "b.md", "c.md"]
            .into_iter()
            .map(|key| (key.into(), Arc::new(Mutex::new(()))))
            .collect();
        Self {
            root,
            graph,
            app,
            trash,
            host: shared_counters(Host::new(io, locks)),
        }
    }

    fn send(&mut self, page: &str, kind: RequestKind) {
        let request = Request {
            id: self.host.last_admitted + 1,
            generation: self.host.generation,
            page: page.into(),
            kind,
        };
        assert_eq!(self.host.admit(request), Disposition::Applied);
        assert_eq!(self.host.dequeue(), Disposition::Pending);
        let disposition = self.host.apply_request();
        assert!(matches!(
            disposition,
            Disposition::Applied | Disposition::Pending
        ));
    }

    fn edit(&mut self, page: &str, bytes: &str) {
        self.send(page, RequestKind::Open);
        let version = self.host.pages[page].version;
        self.send(
            page,
            RequestKind::Submit {
                bytes: Some(Arc::from(bytes.as_bytes())),
                version,
                resolve: None,
                from: None,
            },
        );
    }

    /// This save's own outcome; a guard that observed a change has none.
    fn save(&mut self, page: &str) -> Outcome {
        assert_eq!(self.host.start_save(page), Disposition::Pending);
        let start = self.host.events.len();
        for _ in 0..15 {
            self.host.advance_save();
            if self.host.job.is_none() {
                return self.host.events[start..]
                    .iter()
                    .rev()
                    .find_map(|event| {
                        if let Event::SaveOutcome { outcome, .. } = event {
                            Some(*outcome)
                        } else {
                            None
                        }
                    })
                    .expect("the guard observed a change; no save outcome");
            }
        }
        panic!("save did not finish");
    }

    fn drain(&mut self) {
        for _ in 0..100 {
            if self.host.worker.is_none() {
                return;
            }
            self.host.advance_draft();
        }
        panic!("draft worker did not finish");
    }

    fn restart(&mut self) {
        self.host.stop();
        self.host.fs = ProductionIo::attach(&self.graph, &self.app, "test-graph", &self.trash);
        assert!(matches!(
            self.host.launch(),
            Disposition::Applied | Disposition::Pending
        ));
        self.drain();
    }

    /// End all host/adapter custody before enumerating survivors in a new host.
    fn cold_reopen(self) -> Self {
        let Self {
            graph,
            app,
            trash,
            host,
            root,
        } = self;
        drop(host);
        let io = ProductionIo::attach(&graph, &app, "test-graph", &trash);
        let locks = ["a.md", "b.md", "c.md"]
            .into_iter()
            .map(|key| (key.into(), Arc::new(Mutex::new(()))))
            .collect();
        let mut host = shared_counters(Host::new(io, locks));
        host.stop();
        assert!(matches!(
            host.launch(),
            Disposition::Applied | Disposition::Pending
        ));
        let mut reopened = Self {
            graph,
            app,
            trash,
            host,
            root,
        };
        reopened.drain();
        reopened
    }
}

/// One storage counter set for the host and its adapter, as `binding_launch`
/// installs the graph's.
fn shared_counters(mut host: Host<ProductionIo>) -> Host<ProductionIo> {
    host.fs.storage_diag = host.storage_diag.clone();
    host
}

#[test]
fn storage_diagnostics_count_outcomes_and_recovery() {
    let mut f = Fixture::new();
    f.edit("a.md", "private page content");
    assert_eq!(f.save("a.md"), Outcome::Published);
    f.edit("a.md", "private unsaved content");
    f.host
        .fs
        .faults
        .insert(Phase::PageSync, [io::ErrorKind::Other].into());
    assert_eq!(f.save("a.md"), Outcome::Uncertain);
    draft_after_failed_save(&mut f, "a.md");
    let report = f.host.storage_diag.snapshot();
    assert_eq!(
        report["pageSaves"],
        serde_json::json!({
            "published": 1, "uncertain": 1, "failedOrRefused": 1,
            "uncertainProof": {
                "directorySync": 1, "publicationUnread": 0, "publicationDiffers": 0,
                "publicationMissing": 0, "publicationChanged": 0,
                "changedFields": {
                    "modified": 0, "size": 0, "identityDevice": 0, "identityFile": 0,
                    "changeTime": 0
                },
                "lastChange": null
            }
        })
    );
    assert_eq!(report["draftsWritten"], 1);
    assert_eq!(report["draftsRecovered"], 0);
    f.restart();
    assert_eq!(f.host.storage_diag.snapshot()["draftsRecovered"], 1);
    let text = report.to_string();
    assert!(!text.contains("a.md"));
    assert!(!text.contains("private"));
    assert!(!text.contains(f.graph.to_str().unwrap()));
}

/// Run `page`'s save up to its directory sync, call `between`, then finish
/// it: this save's outcome and the failed step its notice names.
fn save_around_directory_sync(
    f: &mut Fixture,
    page: &str,
    between: impl FnOnce(&Path),
) -> (Outcome, Option<&'static str>) {
    assert_eq!(f.host.start_save(page), Disposition::Pending);
    let start = f.host.events.len();
    while f.host.job.as_ref().unwrap().phase != SavePhase::DirectorySync {
        f.host.advance_save();
    }
    between(&f.graph.join(page));
    f.host.advance_save();
    assert!(f.host.job.is_none());
    f.host.events[start..]
        .iter()
        .find_map(|event| match event {
            Event::SaveOutcome { outcome, cause, .. } => {
                Some((*outcome, cause.and_then(|cause| cause.operation)))
            }
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_return_to_the_old_bytes_before_directory_sync_is_no_save() {
    let mut f = Fixture::new();
    f.edit("a.md", "P");
    let version = f.host.pages["a.md"].version;
    let (outcome, step) = save_around_directory_sync(&mut f, "a.md", |path| {
        assert_eq!(fs::read(path).unwrap(), b"P", "rename is visible already");
        fs::write(path, b"A").unwrap();
        touch_times(path);
    });
    assert_eq!(outcome, Outcome::Uncertain);
    assert_eq!(
        step,
        Some("publication check: changed before directory sync")
    );
    let page = &f.host.pages["a.md"];
    assert_eq!(page.version, version, "no newer adopted-return version");
    assert_eq!(page.obs, Some(text("A")));
    assert_eq!(page.buf, text("P"));
    assert!(!page.clean(), "seeing the rename did not complete the save");
    // Another program put the old text there after Tine's own.
    f.host.observe("a.md");
    assert!(!f.host.asks("a.md"));
    assert!(f.host.pages["a.md"].clean());
    assert_eq!(f.host.pages["a.md"].buf, text("A"));
    assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"A");
}

/// GH #811: an Android 16 phone's saves all ended Uncertain and the toast
/// named no step, as the M3-1 publication check has no OS error. Each failed
/// check is named in the notice and counted by kind in the diagnostics; a
/// change records which stamp fields differ, never their values.
/// Scenario: sync delivery replaces the page between rename and sync.
#[test]
fn an_uncertain_save_names_the_failed_publication_check() {
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    let (outcome, step) = save_around_directory_sync(&mut f, "a.md", |path| {
        let delivered = path.with_file_name(".syncthing.a.md.tmp");
        fs::write(&delivered, b"delivered, longer").unwrap();
        fs::rename(&delivered, path).unwrap();
    });
    assert_eq!(outcome, Outcome::Uncertain);
    assert_eq!(
        step,
        Some("publication check: changed before directory sync")
    );
    let proof = &f.host.storage_diag.snapshot()["pageSaves"]["uncertainProof"];
    assert_eq!(proof["publicationChanged"], 1);
    assert_eq!(proof["changedFields"]["size"], 1);
    assert_eq!(proof["lastChange"]["sizeDelta"], 13);
    #[cfg(unix)]
    assert_eq!(proof["changedFields"]["identityFile"], 1);
    assert_eq!(proof["changedFields"]["identityDevice"], 0);

    f.edit("b.md", "mine too");
    let (outcome, step) =
        save_around_directory_sync(&mut f, "b.md", |path| fs::remove_file(path).unwrap());
    assert_eq!(outcome, Outcome::Uncertain);
    assert_eq!(
        step,
        Some("publication check: no file after directory sync")
    );
    let report = f.host.storage_diag.snapshot();
    let proof = &report["pageSaves"]["uncertainProof"];
    assert_eq!(proof["publicationMissing"], 1);
    assert_eq!(proof["publicationChanged"], 1);
    assert_eq!(report["pageSaves"]["uncertain"], 2);
    let text = report.to_string();
    assert!(!text.contains("a.md") && !text.contains("mine"));
}

/// Step a save of `page` to its rename and run `during` inside the
/// publication read: after its handle's pre-read metadata, before its bytes.
fn save_with_publication_read(
    f: &mut Fixture,
    page: &str,
    during: impl FnOnce(&Path) + 'static,
) -> (Outcome, Option<&'static str>) {
    save_with_read_hook(
        f,
        page,
        |run| tine_store::test_host_probes::set_read_parse_bytes_hook(Some(run)),
        during,
    )
}

/// The same with `during` run where `arm` puts it.
fn save_with_read_hook(
    f: &mut Fixture,
    page: &str,
    arm: impl FnOnce(Box<dyn FnOnce()>),
    during: impl FnOnce(&Path) + 'static,
) -> (Outcome, Option<&'static str>) {
    assert_eq!(f.host.start_save(page), Disposition::Pending);
    let start = f.host.events.len();
    // The step before the publication (the comparison and the rename).
    while f.host.job.as_ref().unwrap().phase != SavePhase::Publish {
        f.host.advance_save();
    }
    let path = f.graph.join(page);
    arm(Box::new(move || during(&path)));
    for _ in 0..8 {
        if f.host.job.is_none() {
            break;
        }
        f.host.advance_save();
    }
    assert!(f.host.job.is_none());
    assert!(
        tine_store::test_host_probes::read_parse_bytes_hook_is_none()
            && PUBLICATION_READ_HOOK.take().is_none(),
        "the publication read ran the disturbance"
    );
    f.host.events[start..]
        .iter()
        .find_map(|event| match event {
            Event::SaveOutcome { outcome, cause, .. } => {
                Some((*outcome, cause.and_then(|cause| cause.operation)))
            }
            _ => None,
        })
        .unwrap()
}

/// Move `path`'s modification time a minute on, bytes untouched (its change
/// time moves with it).
fn touch_times(path: &Path) {
    let modified = fs::metadata(path).unwrap().modified().unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(modified + std::time::Duration::from_secs(60)))
        .unwrap();
}

/// GH #811 root cause: on Android shared storage with MediaProvider's FUSE
/// passthrough, the publication read itself copies the backing file's times
/// into the inode (a rename over a page leaves the replaced file's mtime on
/// the new one). Every replacement then failed the M3-1 check against the
/// stamp taken before the read, and its retry replaced again, so every save
/// of an existing page ended Uncertain. The check now compares the path with
/// the same handle's stamp after the read.
/// Scenario: the backing volume moves a file's times as it is read.
#[test]
fn gh811_times_that_move_during_the_publication_read_still_publish() {
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    let (outcome, step) = save_with_publication_read(&mut f, "a.md", touch_times);
    assert_eq!((outcome, step), (Outcome::Published, None));
    assert!(f.host.pages["a.md"].clean());
    assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"mine");
    let proof = &f.host.storage_diag.snapshot()["pageSaves"]["uncertainProof"];
    assert_eq!(proof["publicationChanged"], 0);
    // The watcher keeps the stamp taken before the bytes (GH #623): it
    // describes those bytes, the later one may not.
    let stamp = f.host.fs.take_stamp("a.md").unwrap();
    assert_eq!(
        tine_store::test_host_probes::stamp_rev(&stamp),
        Some(&tine_store::FileRev::from_bytes(b"mine"))
    );
    let now = fs::symlink_metadata(f.graph.join("a.md")).unwrap();
    assert_ne!(
        Some(stamp.with_rev(None)),
        tine_store::host_seam::Stamp::from_metadata(&now)
    );
}

/// The post-read stamp is no looser for a replacement: a sync client renames
/// its copy over the page while the publication read still reads the old
/// file, and the path then names another file.
/// Scenario: sync delivery replaces the page during the publication read.
#[test]
fn gh811_a_replacement_during_the_publication_read_stays_uncertain() {
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    let (outcome, step) = save_with_publication_read(&mut f, "a.md", |path| {
        let delivered = path.with_file_name(".syncthing.a.md.tmp");
        fs::write(&delivered, b"theirs").unwrap();
        fs::rename(&delivered, path).unwrap();
    });
    assert_eq!(outcome, Outcome::Uncertain);
    assert_eq!(
        step,
        Some("publication check: changed before directory sync")
    );
    let proof = &f.host.storage_diag.snapshot()["pageSaves"]["uncertainProof"];
    assert_eq!(proof["publicationChanged"], 1);
    #[cfg(unix)]
    assert_eq!(proof["changedFields"]["identityFile"], 1);
    assert!(f.host.pages["a.md"].risk);
}

/// An in-place write that lands during the publication read changes the
/// bytes read back: the save is not done, and names the check. The watcher's
/// stamp carries the revision of the bytes read, not the save's.
/// Scenario: an external editor rewrites the page in place during the read.
#[test]
fn gh811_an_in_place_write_during_the_publication_read_reaches_the_watcher() {
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    let (outcome, step) = save_with_publication_read(&mut f, "a.md", |path| {
        use std::io::Write;
        let mut file = fs::OpenOptions::new().write(true).open(path).unwrap();
        file.write_all(b"MINE").unwrap();
        file.sync_all().unwrap();
    });
    assert_eq!(
        outcome,
        Outcome::Uncertain,
        "the file does not hold the save"
    );
    assert_eq!(step, Some("publication check: read back other text"));
    let proof = &f.host.storage_diag.snapshot()["pageSaves"]["uncertainProof"];
    assert_eq!(proof["publicationDiffers"], 1);
    let stamp = f.host.fs.take_stamp("a.md").unwrap();
    assert_eq!(
        tine_store::test_host_probes::stamp_rev(&stamp),
        Some(&tine_store::FileRev::from_bytes(b"MINE"))
    );
    assert_ne!(
        tine_store::test_host_probes::stamp_rev(&stamp),
        Some(&tine_store::FileRev::from_bytes(b"mine"))
    );
    assert_the_file_stands(&mut f, "MINE");
}

/// Another program's `bytes` renamed over `path`, with the modification time
/// of the file they replace. On a Windows disk the new file can have the old
/// one's creation time too (measured on `C:` when the old one was open, never
/// on `D:`), but its file id is its own. On a WSL folder the creation time is a
/// copy of the modification time, and only the bytes tell the files apart. The
/// looks at `path` after the rename belong to the scenario: from then on a
/// handle held on a WSL folder answers for the new file.
fn replace_keeping_time(path: &Path, bytes: &[u8]) {
    let modified = fs::metadata(path).unwrap().modified().unwrap();
    let delivered = path.with_file_name(".syncthing.delivered.tmp");
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(&delivered, bytes).unwrap();
    let file = fs::OpenOptions::new().write(true).open(&delivered).unwrap();
    file.set_times(fs::FileTimes::new().set_modified(modified))
        .unwrap();
    drop(file);
    rename_over(&delivered, path).unwrap();
    assert_eq!(fs::read(path).unwrap(), bytes);
    tine_files::stamp::FileStamp::from_metadata(&fs::symlink_metadata(path).unwrap()).unwrap();
    let copied = fs::metadata(path).unwrap().modified().unwrap();
    assert_eq!(copied, modified, "the volume keeps a copied time");
}

/// Rename as the other program would: on a real WSL folder a Linux one, which
/// can replace a file that Windows has open.
fn rename_over(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    if let Some((distribution, _)) = in_wsl(to) {
        let status = std::process::Command::new("wsl")
            .args(["-d", distribution, "-u", "root", "--exec", "mv", "-f"])
            .args([from, to].map(|path| in_wsl(path).unwrap().1))
            .status()
            .unwrap();
        assert!(status.success(), "mv inside WSL: {status}");
        return Ok(());
    }
    fs::rename(from, to)
}

/// The distribution and Linux path of a canonical path in a WSL folder.
#[cfg(windows)]
fn in_wsl(path: &Path) -> Option<(&str, String)> {
    let (distribution, file) = path
        .to_str()?
        .strip_prefix(r"\\?\UNC\wsl.localhost\")?
        .split_once('\\')?;
    Some((distribution, format!("/{}", file.replace('\\', "/"))))
}

/// GH #1033: on a WSL folder the first read of a just renamed file moves its
/// creation time, Windows's file identity, so every save ended Uncertain and
/// the graph could not be switched.
/// Scenario: the reporter's steps under the stamp answers measured there.
#[cfg(unix)]
#[test]
fn gh1033_a_creation_time_the_first_read_moves_does_not_fail_a_save() {
    tine_files::stamp::windows_stamps::enable(true);
    let mut f = Fixture::new();
    for typed in ["- a bullet", "-"] {
        f.edit("a.md", typed);
        let ended = save_around_directory_sync(&mut f, "a.md", |_| {});
        assert_eq!(ended, (Outcome::Published, None), "{typed}");
        assert!(f.host.pages["a.md"].clean());
        assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), typed.as_bytes());
    }
}

/// "mine" is saved, and another program's "text" of the same size and time
/// lands before the directory sync.
fn replaced_before_the_directory_sync(mut f: Fixture) -> Fixture {
    f.edit("a.md", "mine");
    let (outcome, _) = save_around_directory_sync(&mut f, "a.md", |path| {
        replace_keeping_time(path, b"text");
    });
    drafted_after_uncertain(f, outcome)
}

/// The same, landing while the publication read has the saved file open:
/// before its first byte, or after its last.
fn replaced_during_the_publication_read(mut f: Fixture, after_the_bytes: bool) -> Fixture {
    f.edit("a.md", "mine");
    let replace = |path: &Path| replace_keeping_time(path, b"text");
    let (outcome, _) = if after_the_bytes {
        let arm = |run| PUBLICATION_READ_HOOK.set(Some(run));
        save_with_read_hook(&mut f, "a.md", arm, replace)
    } else {
        save_with_publication_read(&mut f, "a.md", replace)
    };
    drafted_after_uncertain(f, outcome)
}

fn drafted_after_uncertain(mut f: Fixture, outcome: Outcome) -> Fixture {
    assert_eq!(outcome, Outcome::Uncertain);
    if f.host.begin_draft("a.md") == Disposition::Pending {
        f.drain();
    }
    f
}

/// "mine" was in the file and `theirs` took its place: the page is the file's,
/// without a question about Tine's own text, and the host tells what it had
/// saved there, so that the page can name the words that went.
fn assert_the_file_stands(f: &mut Fixture, theirs: &str) {
    f.host.observe("a.md");
    let page = &f.host.pages["a.md"];
    assert!(
        page.risk && page.buf == text("mine"),
        "seen, not yet joined"
    );
    assert!(!f.host.asks("a.md"));
    assert_eq!(f.host.pages["a.md"].buf, text(theirs));
    assert!(f.host.pages["a.md"].clean());
    assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), theirs.as_bytes());
    let saved = Event::Saved {
        page: "a.md".into(),
        was: text("A"),
        now: text("mine"),
    };
    let events: Vec<_> = f.host.events.iter().collect();
    let saved = events.iter().position(|e| **e == saved);
    let seen = |e: &&Event| matches!(e, Event::Observed { bytes, .. } if *bytes == text(theirs));
    assert!(saved.is_some_and(|n| events[n..].iter().any(|e| seen(e))));
}

/// Scenario: sync delivery between rename and sync, then the watcher, on a
/// Windows disk and on a WSL folder.
#[cfg(unix)]
#[test]
fn gh1033_a_same_size_and_time_replacement_is_seen_when_read() {
    for wsl in [false, true] {
        tine_files::stamp::windows_stamps::enable(wsl);
        let mut f = replaced_before_the_directory_sync(Fixture::new());
        assert_the_file_stands(&mut f, "text");
    }
}

#[cfg(unix)]
fn assert_a_replacement_during_the_read_is_seen(after_the_bytes: bool) {
    for wsl in [false, true] {
        tine_files::stamp::windows_stamps::enable(wsl);
        let mut f = replaced_during_the_publication_read(Fixture::new(), after_the_bytes);
        let proof = &f.host.storage_diag.snapshot()["pageSaves"]["uncertainProof"];
        assert_eq!(proof["changedFields"]["identityFile"], 1, "wsl={wsl}");
        assert_the_file_stands(&mut f, "text");
    }
}

/// Scenario: sync delivery once the publication read has the page open, then
/// the watcher, on a Windows disk and on a WSL folder.
#[cfg(unix)]
#[test]
fn gh1033_a_replacement_before_the_read_backs_first_byte_is_seen() {
    assert_a_replacement_during_the_read_is_seen(false);
}

/// Scenario: the same delivery after the read's last byte.
#[cfg(unix)]
#[test]
fn gh1033_a_replacement_after_the_read_backs_last_byte_is_seen() {
    assert_a_replacement_during_the_read_is_seen(true);
}

/// Scenario: the same delivery before the directory sync, then Tine is restarted.
#[cfg(unix)]
#[test]
fn gh1033_a_same_size_and_time_replacement_keeps_the_save_across_a_relaunch() {
    for wsl in [false, true] {
        tine_files::stamp::windows_stamps::enable(wsl);
        let f = replaced_before_the_directory_sync(Fixture::new()).cold_reopen();
        assert_eq!(f.host.pages["a.md"].buf, text("mine"), "wsl={wsl}");
        assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"text");
    }
}

/// Other programs change attributes without touching the text: no save fails
/// for it, on a Windows disk or on a WSL folder.
/// Scenario: an attribute change between rename and sync.
#[cfg(unix)]
#[test]
fn gh1033_an_attribute_change_alone_does_not_fail_a_save() {
    use std::os::unix::fs::PermissionsExt;
    for wsl in [false, true] {
        tine_files::stamp::windows_stamps::enable(wsl);
        let mut f = Fixture::new();
        f.edit("a.md", "mine");
        let ended = save_around_directory_sync(&mut f, "a.md", |path| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
        });
        assert_eq!(ended, (Outcome::Published, None), "wsl={wsl}");
        assert!(f.host.pages["a.md"].clean(), "wsl={wsl}");
    }
}

/// A look at a page compares metadata only, so on a Windows disk it can miss
/// another program's file of the same size and time. No text is lost by it:
/// the next save compares the file's bytes.
/// Scenario: sync delivery after a finished save, not noticed; the user types on.
#[test]
fn a_save_after_a_missed_replacement_is_a_conflict_and_overwrites_nothing() {
    #[cfg(unix)]
    tine_files::stamp::windows_stamps::enable(false);
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    assert_eq!(f.save("a.md"), Outcome::Published);
    let path = f.graph.join("a.md");
    let look = || {
        tine_store::host_seam::Stamp::from_metadata(&fs::symlink_metadata(&path).unwrap()).unwrap()
    };
    let before = look();
    // Open, as for an indexer or a backup: then the look misses it on `C:` too.
    let held = fs::File::open(&path).unwrap();
    replace_keeping_time(&path, b"text");
    drop(held);
    #[cfg(unix)]
    assert_eq!(look(), before, "the look misses it");
    #[cfg(windows)]
    eprintln!("the look misses it: {}", look() == before);
    f.edit("a.md", "mine, typed on");
    assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
    for _ in 0..15 {
        if f.host.job.is_some() {
            f.host.advance_save();
        }
    }
    assert!(f.host.job.is_none() && f.host.asks("a.md"));
    assert_eq!(f.host.pages["a.md"].buf, text("mine, typed on"));
    assert_eq!(fs::read(&path).unwrap(), b"text");
}

/// Without file ids a page that can't be read again is not known to be the
/// saved one: the text stays unsaved until it can. With them it is not read.
/// Scenario: another program locks the page between rename and sync.
#[cfg(unix)]
#[test]
fn gh1033_a_page_that_cannot_be_read_again_stays_unsaved_without_file_ids() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    for (wsl, expected) in [(false, Outcome::Published), (true, Outcome::Uncertain)] {
        tine_files::stamp::windows_stamps::enable(wsl);
        let mut f = Fixture::new();
        f.edit("a.md", "mine");
        let mut readable = false;
        let (outcome, _) = save_around_directory_sync(&mut f, "a.md", |path| {
            mode(path, 0o000);
            readable = fs::File::open(path).is_ok();
        });
        mode(&f.graph.join("a.md"), 0o600);
        if readable {
            return; // root reads every file
        }
        assert_eq!(outcome, expected, "wsl={wsl}");
        assert_eq!(f.host.pages["a.md"].risk, wsl);
        f.host.observe("a.md");
        let page = &f.host.pages["a.md"];
        assert!(!page.conflict);
        assert_eq!(page.buf, text("mine"));
        assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"mine");
    }
}

/// Scenario: another program overwrites the page in place, same size, between
/// rename and sync, and puts its modification time back. Only a WSL folder is
/// asked: on a Windows disk no compared fact shows it (as before GH #1033).
#[cfg(unix)]
#[test]
fn gh1033_an_in_place_write_that_keeps_size_and_time_is_a_conflict_without_file_ids() {
    tine_files::stamp::windows_stamps::enable(true);
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    let (outcome, _) = save_around_directory_sync(&mut f, "a.md", |path| {
        let modified = fs::metadata(path).unwrap().modified().unwrap();
        fs::write(path, b"text").unwrap();
        let file = fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_times(fs::FileTimes::new().set_modified(modified))
            .unwrap();
    });
    let mut f = drafted_after_uncertain(f, outcome);
    assert_the_file_stands(&mut f, "text");
}

/// The check after a save reads the page once where the folder gives no file
/// id and never elsewhere, whatever the page's size.
#[cfg(unix)]
#[test]
fn gh1033_the_check_reads_the_page_once_and_only_without_file_ids() {
    for (wsl, blocks) in [(false, 1), (false, 60), (true, 1), (true, 60)] {
        tine_files::stamp::windows_stamps::enable(wsl);
        let mut f = Fixture::new();
        f.edit("a.md", &"- typed\n".repeat(blocks));
        tine_files::stamp::STILL_AT_CHECKS.set((0, 0));
        assert_eq!(f.save("a.md"), Outcome::Published);
        let counts = tine_files::stamp::STILL_AT_CHECKS.get();
        assert_eq!(counts, (1, usize::from(wsl)), "wsl={wsl} blocks={blocks}");
    }
}

#[test]
fn storage_diagnostics_count_base_revision_refusal_once() {
    let mut f = Fixture::new();
    f.edit("a.md", "my unsaved edits");
    fs::write(f.graph.join("a.md"), b"external change").unwrap();
    assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
    f.host.advance_save();
    f.host.advance_save();
    assert!(f.host.job.is_none());
    assert!(f.host.asks("a.md"));
    assert_eq!(
        f.host.storage_diag.snapshot()["pageSaves"]["failedOrRefused"],
        1
    );
    assert_eq!(f.host.start_save("a.md"), Disposition::Disabled);
    assert_eq!(
        f.host.storage_diag.snapshot()["pageSaves"]["failedOrRefused"],
        1
    );
}

#[test]
fn replace_and_create_publish_through_the_real_host() {
    let mut f = Fixture::new();
    f.edit("a.md", "replacement");
    assert_eq!(f.save("a.md"), Outcome::Published);
    assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"replacement");
    assert!(f.host.pages["a.md"].clean());
    f.edit("c.md", "created");
    assert_eq!(f.save("c.md"), Outcome::Published);
    assert_eq!(fs::read(f.graph.join("c.md")).unwrap(), b"created");
    assert!(f.host.fs.draft_files(true).is_empty());
}

#[cfg(unix)]
#[test]
fn m3_partial_replan_refusal_retains_root_sync_until_restoration() {
    let mut f = Fixture::new();
    f.host.fs.spell("c.md", "new/deep/c.md");
    f.edit("c.md", "- retained input\n");
    tine_files::directory_durability::take_synced_directories();

    // Create new, then move it before deep's parent check: root sync is owed.
    let root = f.graph.clone();
    tine_files::directory_durability::BEFORE_CREATE_CHECK.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            tine_files::directory_durability::BEFORE_CREATE_CHECK.with(|hook| {
                *hook.borrow_mut() = Some(Box::new(move || {
                    fs::rename(root.join("new"), root.join("old-new")).unwrap();
                }));
            });
        }));
    });
    assert_ne!(f.save("c.md"), Outcome::Published);
    assert!(f.host.pages["c.md"].risk);
    assert!(tine_files::directory_durability::take_synced_directories().is_empty());

    // The re-plan has only missing components. Refuse an outside substitution
    // before its first mkdir can record parent debt; custody must still survive.
    let outside = f.root.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let root = f.graph.clone();
    let link_to = outside.clone();
    tine_files::directory_durability::BEFORE_CREATE_CHECK.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            std::os::unix::fs::symlink(link_to, root.join("new")).unwrap();
        }));
    });
    assert_ne!(f.save("c.md"), Outcome::Published);
    assert!(f.host.pages["c.md"].risk);
    assert!(tine_files::directory_durability::take_synced_directories().is_empty());
    assert!(!outside.join("deep").exists());

    // End interference, restore the first created ancestor, and retry through
    // the same host and original root binding, without reopening the graph.
    fs::remove_file(f.graph.join("new")).unwrap();
    fs::rename(f.graph.join("old-new"), f.graph.join("new")).unwrap();
    let outcome = f.save("c.md");
    let synced = tine_files::directory_durability::take_synced_directories();
    eprintln!(
        "restored host: outcome={outcome:?}; clean={}; risk={}; synced={synced:?}",
        f.host.pages["c.md"].clean(),
        f.host.pages["c.md"].risk
    );
    assert_eq!(outcome, Outcome::Published);
    assert!(f.host.pages["c.md"].clean());
    assert!(!f.host.pages["c.md"].risk);
    assert_eq!(
        fs::read(f.graph.join("new/deep/c.md")).unwrap(),
        b"- retained input\n"
    );
    assert!(
        synced.contains(&f.graph),
        "published without ever paying original root debt"
    );
    assert_eq!(
        synced,
        [
            f.graph.clone(),
            f.graph.join("new"),
            f.graph.join("new/deep")
        ]
    );
}

#[test]
fn launch_sync_error_is_reported_best_effort_without_refusing_graph_saves() {
    let mut f = Fixture::new();
    tine_files::directory_durability::SYNC_ERROR
        .with(|error| error.set(Some(io::ErrorKind::Other)));
    f.host.fs.graph_launch(&BTreeSet::from(["a.md".into()]));
    assert_eq!(
        f.host.fs.launch_warnings,
        vec![(f.graph.clone(), io::ErrorKind::Other)]
    );
    f.edit("a.md", "mine");
    assert_eq!(f.save("a.md"), Outcome::Published);
}

#[test]
fn real_page_read_error_is_not_absence_and_cannot_publish_over_it() {
    let mut f = Fixture::new();
    fs::create_dir(f.graph.join("c.md")).unwrap();
    f.send("c.md", RequestKind::Open);
    assert!(!f.host.pages.contains_key("c.md"));
    assert!(f.graph.join("c.md").is_dir());
    assert_eq!(f.host.start_save("c.md"), Disposition::Disabled);
}

/// Audit L6-02: the host reads pages through the store's 64 MiB parse cap.
/// An external replacement past it fails the read (the save cannot publish
/// over it) instead of allocating the whole file; the typed text stays.
#[test]
fn a_page_replaced_past_the_parse_cap_is_a_read_failure_and_keeps_the_typing() {
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    let huge = fs::OpenOptions::new()
        .write(true)
        .open(f.graph.join("a.md"))
        .unwrap();
    huge.set_len(tine_store::PARSE_INPUT_MAX_BYTES + 1).unwrap();
    drop(huge);
    assert!(f.host.fs.read_page("a.md").is_err());
    assert_ne!(f.save("a.md"), Outcome::Published);
    assert_eq!(
        fs::metadata(f.graph.join("a.md")).unwrap().len(),
        tine_store::PARSE_INPUT_MAX_BYTES + 1
    );
    let page = &f.host.pages["a.md"];
    assert_eq!(page.buf.as_deref(), Some(&b"mine"[..]));
    assert!(page
        .obs
        .as_ref()
        .and_then(|obs| obs.as_ref())
        .is_none_or(|obs| obs.len() as u64 <= tine_store::PARSE_INPUT_MAX_BYTES));
}

#[test]
fn absent_vehicle_unlink_requires_sync_and_other_real_unlink_errors_keep_custody() {
    let mut f = Fixture::new();
    let name = "p-absent.draft";
    let mut vehicle = Vehicle::remove(name.into());
    vehicle.advance(&mut f.host.fs);
    assert_eq!(vehicle.stage, Stage::UnlinkSync);
    f.host
        .fs
        .faults
        .insert(Phase::DraftSync, [io::ErrorKind::Other].into());
    vehicle.advance(&mut f.host.fs);
    assert_eq!(vehicle.stage, Stage::UnlinkSync);
    vehicle.advance(&mut f.host.fs);
    assert_eq!(vehicle.stage, Stage::Absent);
    let blocked = "p-blocked.draft";
    let path = f.app.join("drafts-v2/test-graph").join(blocked);
    fs::create_dir(&path).unwrap();
    let mut vehicle = Vehicle::remove(blocked.into());
    vehicle.advance(&mut f.host.fs);
    assert_eq!(vehicle.stage, Stage::Unlink);
    assert_eq!(vehicle.failures, 1);
    assert!(path.is_dir());
}

#[test]
fn quarantine_retries_only_collision_and_preserves_source_on_other_move_errors() {
    let mut f = Fixture::new();
    let name = "p-unreadable.draft";
    let root = f.app.join("drafts-v2/test-graph");
    let source = root.join(name);
    fs::create_dir(root.join("unreadable")).unwrap();
    fs::write(&source, b"unrecoverable bytes").unwrap();
    tine_files::no_replace::MOVE_ERRORS.with(|errors| {
        *errors.borrow_mut() = [
            io::ErrorKind::AlreadyExists,
            io::ErrorKind::PermissionDenied,
        ]
        .into()
    });
    let error = f.host.fs.quarantine(name).unwrap_err();
    assert_eq!(error.kind, super::io::ErrorKind::Io);
    assert_eq!(fs::read(&source).unwrap(), b"unrecoverable bytes");
    assert_eq!(fs::read_dir(root.join("unreadable")).unwrap().count(), 0);
    assert!(tine_files::no_replace::MOVE_ERRORS.with(|errors| errors.borrow().is_empty()));
    f.host.fs.quarantine(name).unwrap();
    assert!(!source.exists());
    assert_eq!(fs::read_dir(root.join("unreadable")).unwrap().count(), 1);
}

#[test]
fn quarantine_destination_sync_precedes_source_sync_and_is_retried_after_error() {
    let mut f = Fixture::new();
    let name = "p-unreadable.draft";
    let root = f.app.join("drafts-v2/test-graph");
    let unreadable = root.join("unreadable");
    fs::create_dir(&unreadable).unwrap();
    fs::write(root.join(name), b"preserved bytes").unwrap();
    #[cfg(feature = "test-faults")]
    tine_files::directory_durability::take_synced_directories();
    tine_files::directory_durability::SYNC_ERROR
        .with(|error| error.set(Some(io::ErrorKind::Other)));
    assert!(f.host.fs.quarantine(name).is_err());
    #[cfg(feature = "test-faults")]
    assert_eq!(
        tine_files::directory_durability::take_synced_directories(),
        vec![unreadable.clone()]
    );
    assert!(!root.join(name).exists());
    assert_eq!(fs::read_dir(&unreadable).unwrap().count(), 1);
    f.host.fs.quarantine(name).unwrap();
    #[cfg(feature = "test-faults")]
    assert_eq!(
        tine_files::directory_durability::take_synced_directories(),
        vec![unreadable, root]
    );
}

#[test]
fn failed_fsync_and_failed_rename_leave_original_bytes_and_report_failed() {
    for fsync in [true, false] {
        let mut f = Fixture::new();
        f.edit("a.md", "mine");
        if fsync {
            tine_files::atomic_file::FAIL_FILE_SYNC.with(|flag| flag.set(true));
        } else {
            f.host
                .fs
                .faults
                .insert(Phase::PageRename, [io::ErrorKind::PermissionDenied].into());
        }
        assert_eq!(f.save("a.md"), Outcome::Failed);
        assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"A");
        assert!(f.host.pages["a.md"].risk);
    }
}

/// Q-P2b-3 (GH #538): a failed save names the platform step and its OS
/// error, so the notice can tell a refused no-replace rename from a failed
/// temporary-file write.
#[test]
fn a_failed_save_carries_its_platform_step_and_os_error() {
    let mut f = Fixture::new();
    f.edit("c.md", "mine");
    let before: Vec<_> = fs::read_dir(&f.graph)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(f.host.start_save("c.md"), Disposition::Pending);
    f.host.advance_save(); // synced temp
                           // An occupant is now read and adopted before the publication, and one
                           // inside it answers `Changed`; remove the temp so the no-replace rename
                           // itself fails (ENOENT).
    for entry in fs::read_dir(&f.graph).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() && !before.contains(&path) {
            fs::remove_file(path).unwrap();
        }
    }
    f.host.advance_save(); // absent base, guard, failed rename
    let cause = f
        .host
        .events
        .iter()
        .find_map(|e| match e {
            Event::SaveOutcome {
                outcome: Outcome::Failed,
                cause,
                ..
            } => Some(*cause),
            _ => None,
        })
        .expect("the save failed")
        .expect("the failure carries its I/O diagnosis");
    assert!(cause.os_error.is_some(), "{cause:?}");
    // The no-replace step each shipped target publishes with (I-16: all five).
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let step = "renameat2(RENAME_NOREPLACE)";
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let step = "renameatx_np(RENAME_EXCL)";
    #[cfg(target_os = "windows")]
    let step = "MoveFileExW(MOVEFILE_WRITE_THROUGH)";
    assert_eq!(cause.operation, Some(step));
    #[cfg(not(target_os = "windows"))]
    assert_eq!(cause.os_error, Some(libc::ENOENT));
}

#[test]
fn create_race_after_guard_is_no_replace_and_then_joins_both() {
    // Also where the storage refuses the no-replace flag (GH #538: Android
    // shared storage, NFS): the fallback's absence check keeps the occupant.
    for flag_refused in [false, true] {
        create_race_after_guard(flag_refused);
    }
}

fn create_race_after_guard(flag_refused: bool) {
    let mut f = Fixture::new();
    f.edit("c.md", "- mine\n");
    assert_eq!(f.host.start_save("c.md"), Disposition::Pending);
    f.host.advance_save(); // synced temp
    fs::write(f.graph.join("c.md"), b"- other\n").unwrap();
    tine_files::no_replace::REFUSE_NOREPLACE_FLAG.with(|flag| flag.set(flag_refused));
    f.host.advance_save(); // the publication's read finds the occupant
    tine_files::no_replace::REFUSE_NOREPLACE_FLAG.with(|flag| flag.set(false));
    assert_eq!(fs::read(f.graph.join("c.md")).unwrap(), b"- other\n");
    // Develop failed one attempt here and observed the conflict after it;
    // the publication now reads the occupant first: no failure.
    assert!(!f.host.events.iter().any(|e| matches!(
        e,
        Event::SaveOutcome { page, outcome: Outcome::Failed, .. } if page == "c.md"
    )));
    assert!(f.host.job.is_none());
    // Both programs began the page: it has both texts, the user's first.
    assert!(!f.host.asks("c.md"));
    assert_eq!(f.host.pages["c.md"].buf, text("- mine\n- other\n"));
}

#[test]
fn graph_unsupported_is_distinct_and_does_not_refuse_betas_tolerated_set() {
    for kind in [
        io::ErrorKind::Unsupported,
        io::ErrorKind::InvalidInput,
        io::ErrorKind::PermissionDenied,
    ] {
        let mut f = Fixture::new();
        tine_files::directory_durability::SYNC_ERROR.with(|error| error.set(Some(kind)));
        assert_eq!(f.host.fs.page_sync("a.md"), Ok(Witness::Unsupported));
        f.edit("a.md", "mine");
        assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
        for _ in 0..2 {
            f.host.advance_save();
        }
        tine_files::directory_durability::SYNC_ERROR.with(|error| error.set(Some(kind)));
        f.host.advance_save();
        assert!(f.host.pages["a.md"].clean());
        assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"mine");
    }
}

#[test]
fn missing_directory_sync_is_an_uncertain_save_not_unsupported() {
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
    for _ in 0..2 {
        f.host.advance_save();
    }
    tine_files::directory_durability::SYNC_ERROR
        .with(|error| error.set(Some(io::ErrorKind::NotFound)));
    f.host.advance_save();
    assert!(f.host.pages["a.md"].risk);
    assert!(f.host.events.iter().any(|event| matches!(
        event,
        Event::SaveOutcome {
            outcome: Outcome::Uncertain,
            ..
        }
    )));
}

#[test]
fn post_rename_sync_error_is_tagged_uncertain_and_retry_preserves_input() {
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
    for _ in 0..2 {
        f.host.advance_save();
    }
    tine_files::directory_durability::SYNC_ERROR
        .with(|error| error.set(Some(io::ErrorKind::Other)));
    let error = f.host.fs.page_sync("a.md").unwrap_err();
    assert!(error.completed);
    tine_files::directory_durability::SYNC_ERROR
        .with(|error| error.set(Some(io::ErrorKind::Other)));
    f.host.advance_save();
    assert!(f.host.events.iter().any(|e| matches!(
        e,
        Event::SaveOutcome { page, outcome: Outcome::Uncertain, .. } if page == "a.md"
    )));
    assert!(f.host.pages["a.md"].risk);
    assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"mine");
    assert_eq!(f.host.observe("a.md"), Disposition::Applied);
    assert_eq!(f.save("a.md"), Outcome::Published);
}

#[test]
fn trash_sync_failure_stops_delete_before_source_sync() {
    let mut f = Fixture::new();
    f.send("a.md", RequestKind::Open);
    assert_eq!(f.host.delete("a.md"), Disposition::Pending);
    f.drain();
    f.host
        .fs
        .faults
        .insert(Phase::TrashSync, [io::ErrorKind::Other].into());
    assert_eq!(f.save("a.md"), Outcome::Uncertain);
    assert!(f.host.pages["a.md"].risk);
    assert!(!f
        .host
        .events
        .iter()
        .any(|event| matches!(event, Event::DeleteDurable { .. })));
    assert!(fs::read_dir(&f.trash)
        .unwrap()
        .any(|entry| fs::read(entry.unwrap().path()).unwrap() == b"A"));
}

#[test]
fn weak_trash_and_strong_source_sync_do_not_claim_strong_delete_durability() {
    let mut f = Fixture::new();
    f.send("a.md", RequestKind::Open);
    assert_eq!(f.host.delete("a.md"), Disposition::Pending);
    f.drain();
    assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
    f.host.advance_save(); // guard
    f.host.advance_save(); // marker
    f.host.advance_save(); // move
    tine_files::directory_durability::SYNC_ERROR
        .with(|error| error.set(Some(io::ErrorKind::InvalidInput)));
    f.host.advance_save();
    f.host.advance_save();
    assert!(f.host.pages["a.md"].clean());
    assert!(!f
        .host
        .events
        .iter()
        .any(|event| matches!(event, Event::DeleteDurable { .. })));
}

/// RO3 (a) (Martin 2026-10-11): the payload's data is not synced; its trash
/// name is (custody (b)). A failed chain sync leaves the deletion Uncertain,
/// and the retry finishes that witness before reporting the deletion.
#[test]
fn trashed_external_payload_is_named_durably_before_the_deletion_witness() {
    let mut f = Fixture::new();
    f.send("a.md", RequestKind::Open);
    assert_eq!(f.host.delete("a.md"), Disposition::Pending);
    f.drain();
    assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
    f.host.advance_save(); // guard
    f.host.advance_save(); // marker
    fs::write(f.graph.join("a.md"), b"unflushed-external").unwrap(); // R1
    f.host.advance_save(); // moves actual external bytes
    tine_files::directory_durability::SYNC_ERROR
        .with(|error| error.set(Some(io::ErrorKind::Other)));
    f.host.advance_save();
    assert!(f.host.pages["a.md"].risk);
    assert!(f.host.events.iter().any(|e| matches!(
        e,
        Event::SaveOutcome { page, outcome: Outcome::Uncertain, .. } if page == "a.md"
    )));
    assert!(!f
        .host
        .events
        .iter()
        .any(|event| matches!(event, Event::DeleteDurable { .. })));
    assert!(f.host.events.contains(&Event::Removed {
        page: "a.md".into(),
        bytes: Some(Arc::from(b"unflushed-external".as_slice()))
    }));
    assert!(fs::read_dir(&f.trash)
        .unwrap()
        .any(|entry| fs::read(entry.unwrap().path()).unwrap() == b"unflushed-external"));
    // A retry whose source is already absent still needs to finish the previous
    // payload witness, otherwise it could report a clean deletion too early.
    assert_eq!(f.host.observe("a.md"), Disposition::Applied);
    tine_files::atomic_file::FILE_SYNCS.with(|count| count.set(0));
    assert_eq!(f.save("a.md"), Outcome::Published);
    // Only the retry's marker: no custody phase syncs payload data.
    assert_eq!(
        tine_files::atomic_file::FILE_SYNCS.with(std::cell::Cell::get),
        1
    );
}

#[test]
fn guarded_save_abandonment_cleans_only_its_own_unpublished_temp() {
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
    f.host.advance_save();
    fs::write(f.graph.join("a.md"), b"external").unwrap();
    f.host.advance_save();
    assert!(f.host.job.is_none());
    assert!(f.host.asks("a.md"));
    assert!(fs::read_dir(&f.graph).unwrap().all(|entry| !entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .ends_with(".tmp")));
    assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"external");
}

#[test]
fn recapture_after_source_sync_error_does_not_revive_finished_trash_debt() {
    let mut f = Fixture::new();
    assert_eq!(f.host.delete("a.md"), Disposition::Pending);
    f.drain();
    f.host
        .fs
        .faults
        .insert(Phase::PageSync, [io::ErrorKind::Other].into());
    assert_eq!(f.save("a.md"), Outcome::Uncertain);
    assert!(f.host.pages["a.md"].risk);
    // Custody completed before the failed source sync, so the marker
    // retired with that outcome (A4 rule 2.5). A recapture (nothing new to
    // write here) and a restart must not revive the finished debt.
    assert_eq!(markers(&mut f), 0);
    if f.host.begin_draft("a.md") == Disposition::Pending {
        f.drain();
    }
    f.restart();
    assert!(f.host.custody.is_empty());
    assert_eq!(f.host.observe("a.md"), Disposition::Applied);
    reset_syncs();
    assert_eq!(f.save("a.md"), Outcome::Published);
    assert_eq!(
        syncs(),
        1,
        "only the restored deletion's own marker; finished payload debt was revived"
    );
}

/// Physical entries in the custody directory, temps included (V2 census).
fn markers(f: &mut Fixture) -> usize {
    fs::read_dir(custody_dir(f)).map_or(0, Iterator::count)
}

fn syncs() -> u64 {
    tine_files::atomic_file::FILE_SYNCS.with(std::cell::Cell::get)
}

thread_local! {
    /// File syncs `relaunch` saw up to the end of `launch`, before it drains
    /// the representation worker (superseded page drafts).
    static LAUNCH_SYNCS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn reset_syncs() {
    tine_files::atomic_file::FILE_SYNCS.with(|count| count.set(0));
}

fn trash_holds(f: &Fixture, bytes: &[u8]) -> bool {
    fs::read_dir(&f.trash)
        .unwrap()
        .any(|entry| fs::read(entry.unwrap().path()).is_ok_and(|b| b == bytes))
}

/// Custody phase (b): the trash directory and each ancestor up to the root.
fn chain(f: &Fixture) -> Vec<PathBuf> {
    f.trash
        .ancestors()
        .take_while(|dir| dir.starts_with(&f.graph))
        .map(PathBuf::from)
        .collect()
}

fn custody_dir(f: &Fixture) -> PathBuf {
    f.app.join("drafts-v2/test-graph/trash-custody")
}

/// Open, delete and run the delete phase up to (and including) the move.
fn delete_through_move(f: &mut Fixture) {
    f.send("a.md", RequestKind::Open);
    assert_eq!(f.host.delete("a.md"), Disposition::Pending);
    f.drain();
    assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
    f.host.advance_save(); // guard
    f.host.advance_save(); // marker
    f.host.advance_save(); // move
    assert!(!f.graph.join("a.md").exists());
    assert_eq!(f.host.job.as_ref().unwrap().phase, SavePhase::TrashSync);
    assert_eq!(markers(f), 1);
}

/// Process crash and relaunch, returning the directories launch synced.
fn relaunch(f: &mut Fixture) -> Vec<PathBuf> {
    f.host.stop();
    let faults = std::mem::take(&mut f.host.fs.faults);
    f.host.fs = ProductionIo::attach(&f.graph, &f.app, "test-graph", &f.trash);
    f.host.fs.faults = faults;
    #[cfg(feature = "test-faults")]
    tine_files::directory_durability::take_synced_directories();
    assert!(matches!(
        f.host.launch(),
        Disposition::Applied | Disposition::Pending
    ));
    LAUNCH_SYNCS.with(|count| count.set(syncs()));
    #[cfg(feature = "test-faults")]
    let synced = tine_files::directory_durability::take_synced_directories();
    #[cfg(not(feature = "test-faults"))]
    let synced = vec![];
    f.drain();
    synced
}

/// REVIEW-2b F1: every deletion producer (opDelete, an absent-text submit, a
/// Move source) takes the one delete phase: marker, move, trash custody
/// (payload check, chain syncs), publication, then marker retirement.

#[test]
fn every_deletion_producer_takes_the_one_delete_phase() {
    for producer in ["opDelete", "absent submit", "Move source"] {
        let mut f = Fixture::new();
        f.send("a.md", RequestKind::Open);
        match producer {
            "opDelete" => {
                assert_eq!(f.host.delete("a.md"), Disposition::Pending);
                f.drain();
            }
            "absent submit" => {
                let version = f.host.pages["a.md"].version;
                f.send(
                    "a.md",
                    RequestKind::Submit {
                        bytes: None,
                        version,
                        resolve: None,
                        from: None,
                    },
                );
            }
            _ => {
                f.send("b.md", RequestKind::Open);
                let source_version = f.host.pages["a.md"].version;
                let receiver_version = f.host.pages["b.md"].version;
                f.send(
                    "a.md",
                    RequestKind::Move {
                        receiver: "b.md".into(),
                        source_text: None,
                        receiver_text: Some(Arc::from(b"AB".as_slice())),
                        source_version,
                        receiver_version,
                    },
                );
                f.drain();
            }
        }
        reset_syncs();
        #[cfg(feature = "test-faults")]
        tine_files::directory_durability::take_synced_directories();
        assert_eq!(f.save("a.md"), Outcome::Published, "{producer}");
        assert!(!f.graph.join("a.md").exists());
        // The marker's own temp fsync only: RO3 (a) syncs no payload data.
        assert_eq!(syncs(), 1, "{producer}: file syncs");
        #[cfg(feature = "test-faults")]
        {
            let synced = tine_files::directory_durability::take_synced_directories();
            let retire = synced.iter().rposition(|d| *d == custody_dir(&f)).unwrap();
            let written = synced.iter().position(|d| *d == custody_dir(&f)).unwrap();
            let trash = synced.iter().position(|d| *d == f.trash).unwrap();
            assert!(
                written < trash,
                "{producer}: marker entry not durable before the move"
            );
            for dir in chain(&f) {
                assert!(
                    synced[..retire].contains(&dir),
                    "{producer}: {dir:?} not synced before retirement: {synced:?}"
                );
            }
        }
        assert_eq!(markers(&mut f), 0, "{producer}");
        assert!(trash_holds(&f, b"A"), "{producer}");
    }
}

/// REVIEW-2b F2 + REVIEW-A2 B2 + REVIEW-A3 B2: an interrupted trash chain
/// (an ancestor sync failed, or a crash right after the move) is completed by
/// launch: the whole ancestor chain, then retirement, and all of it before the
/// graph-launch source-directory syncs. No payload data sync (RO3 (a)).
#[test]
fn launch_redoes_ancestor_custody_before_retiring_the_marker() {
    for crash_before_b in [false, true] {
        let mut f = Fixture::new();
        fs::remove_dir_all(f.graph.join("logseq")).unwrap();
        delete_through_move(&mut f);
        if !crash_before_b {
            tine_files::directory_durability::SYNC_ERROR
                .with(|error| error.set(Some(io::ErrorKind::Other)));
            f.host.advance_save();
            assert!(f.host.pages["a.md"].risk);
            assert_eq!(markers(&mut f), 1, "an Uncertain chain keeps its marker");
        }
        reset_syncs();
        let synced = relaunch(&mut f);
        assert_eq!(
            LAUNCH_SYNCS.with(std::cell::Cell::get),
            0,
            "launch syncs no payload data"
        );
        #[cfg(feature = "test-faults")]
        {
            let chain = chain(&f);
            assert_eq!(
                synced.get(..chain.len()),
                Some(chain.as_slice()),
                "{synced:?}"
            );
            assert_eq!(
                synced.get(chain.len()),
                Some(&custody_dir(&f)),
                "{synced:?}"
            );
        }
        let _ = synced;
        assert_eq!(markers(&mut f), 0);
        assert!(trash_holds(&f, b"A"));
    }
}

/// Launch covers every existing ancestor of a nested page, not just its
/// parent: an interrupted nested creation leaves entries no leaf sync covers.
#[cfg(feature = "test-faults")]
#[test]
fn launch_syncs_every_ancestor_of_a_nested_page() {
    let mut f = Fixture::new();
    fs::create_dir_all(f.graph.join("x/y")).unwrap();
    fs::write(f.graph.join("x/y/z.md"), b"Z").unwrap();
    f.host.keys.insert("x/y/z.md".into());
    let synced = relaunch(&mut f);
    for dir in ["x", "x/y"] {
        assert!(synced.contains(&f.graph.join(dir)), "{dir}: {synced:?}");
    }
}

/// REVIEW-2b-r2 R1: launch also syncs every existing directory of the trash
/// chain, because a crash between a deletion's mkdirs and their parent syncs
/// loses the obligation and the next creation sees the entries. A trash
/// directory that does not exist is skipped, not a warning.
#[cfg(feature = "test-faults")]
#[test]
fn launch_syncs_the_existing_trash_chain() {
    let mut f = Fixture::new();
    let chain = ["logseq", "logseq/.recycle"];
    let synced = relaunch(&mut f);
    for dir in chain {
        assert!(synced.contains(&f.graph.join(dir)), "{dir}: {synced:?}");
    }
    fs::remove_dir_all(f.graph.join(chain[1])).unwrap();
    let synced = relaunch(&mut f);
    assert!(synced.contains(&f.graph.join(chain[0])), "{synced:?}");
    for dir in &chain[1..] {
        assert!(!synced.contains(&f.graph.join(dir)), "{dir}: {synced:?}");
    }
    assert!(
        f.host.fs.launch_warnings.is_empty(),
        "{:?}",
        f.host.fs.launch_warnings
    );
}

/// The no-crash neighbour: a failed parent sync in the trash chain creation is
/// retained in the process, and the next move redoes it before moving, even
/// though every chain directory now exists.
#[cfg(feature = "test-faults")]
#[test]
fn a_failed_trash_chain_sync_is_redone_before_the_next_move() {
    let f = &mut Fixture::new();
    fs::remove_dir_all(f.graph.join("logseq")).unwrap();
    tine_files::directory_durability::SYNC_ERROR
        .with(|error| error.set(Some(io::ErrorKind::Other)));
    assert!(f.host.fs.trash_move("a.md", ".recycle/p1").result.is_err());
    assert!(f.trash.is_dir() && f.graph.join("a.md").exists());
    tine_files::directory_durability::take_synced_directories();
    assert!(f.host.fs.trash_move("a.md", ".recycle/p1").result.is_ok());
    let owed = ["", "logseq"].map(|dir| f.graph.join(dir));
    assert_eq!(
        tine_files::directory_durability::take_synced_directories(),
        owed
    );
    assert_eq!(fs::read(f.trash.join("p1")).unwrap(), b"A");
}

/// F1 (crash-then-upgrade): a legacy bare custody marker written by an earlier
/// Tine (`<uuid>__Foo.md`) names `logseq/.tine-trash/pages/<uuid>__Foo.md`, not
/// `logseq/.recycle/`. Recovery must sync the real legacy chain and must NOT
/// retire the marker while that chain sync fails.
#[cfg(all(feature = "test-faults", unix))]
#[test]
fn legacy_bare_custody_marker_syncs_tine_trash_pages_chain_before_retiring() {
    use tine_files::directory_durability::take_synced_directories;
    let mut f = Fixture::new();
    let legacy_pages = f.graph.join("logseq/.tine-trash/pages");
    fs::create_dir_all(&legacy_pages).unwrap();
    let payload = "0123456789abcdef0123456789abcdef__Foo.md";
    fs::write(legacy_pages.join(payload), b"- deleted before upgrade\n").unwrap();
    assert!(
        !f.trash.join(payload).exists(),
        "payload lives only in legacy logseq/.tine-trash/pages, not .recycle"
    );
    fs::create_dir_all(custody_dir(&f)).unwrap();
    let marker = drafts::Marker {
        page: "pages/Foo.md".into(),
        payload: payload.into(),
    };
    fs::write(
        custody_dir(&f).join("0123456789abcdef0123456789abcdef.tcm"),
        drafts::encode_marker(&marker),
    )
    .unwrap();
    // Phase 1: syncing the legacy trash dir fails -> marker must NOT retire.
    f.host.stop();
    let mut io = ProductionIo::attach(&f.graph, &f.app, "test-graph", &f.trash);
    io.sync_faults
        .insert(legacy_pages.clone(), io::ErrorKind::Other);
    f.host.fs = io;
    assert!(matches!(
        f.host.launch(),
        Disposition::Applied | Disposition::Pending
    ));
    f.drain();
    assert_eq!(
        markers(&mut f),
        1,
        "legacy bare marker must not retire as already durable under .recycle when legacy chain sync fails"
    );
    // Phase 2: heal the sync fault and relaunch -> syncs the real legacy chain, then retires.
    take_synced_directories();
    f.restart();
    let synced = take_synced_directories();
    for expected in [
        f.graph.join("logseq/.tine-trash/pages"),
        f.graph.join("logseq/.tine-trash"),
        f.graph.join("logseq"),
        f.graph.clone(),
    ] {
        assert!(
            synced.contains(&expected),
            "missing legacy trash chain sync for {expected:?} in {synced:?}"
        );
    }
    assert_eq!(
        markers(&mut f),
        0,
        "legacy bare marker retires once the real legacy chain is synced"
    );
}

/// Malformed imported state: a checksummed marker that names no page, or a
/// payload outside the trash directory, is quarantined, never acted on, and
/// the graph still opens.
#[test]
fn malformed_custody_markers_are_quarantined_not_acted_on() {
    let mut f = Fixture::new();
    let cases = [("", "x__a.md"), ("a.md", "../a.md"), ("a.md", "sub/a.md")];
    fs::create_dir_all(custody_dir(&f)).unwrap();
    for (i, (page, payload)) in cases.iter().enumerate() {
        let marker = drafts::Marker {
            page: page.to_string(),
            payload: payload.to_string(),
        };
        fs::write(
            custody_dir(&f).join(format!("{i}.tcm")),
            drafts::encode_marker(&marker),
        )
        .unwrap();
    }
    relaunch(&mut f);
    for i in 0..cases.len() {
        let event = Event::Unreadable(format!("trash-custody/{i}.tcm"));
        assert!(f.host.events.contains(&event), "{i}: {:?}", f.host.events);
    }
    assert!(f.host.custody.is_empty());
    assert_eq!(markers(&mut f), 0);
    assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"A");
}

#[test]
fn restart_must_not_forget_unflushed_trash_payload() {
    let mut f = Fixture::new();
    f.send("a.md", RequestKind::Open);
    assert_eq!(f.host.delete("a.md"), Disposition::Pending);
    f.drain();
    assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
    f.host.advance_save();
    f.host.advance_save();
    fs::write(f.graph.join("a.md"), b"unflushed-external").unwrap();
    f.host.advance_save();
    tine_files::atomic_file::FAIL_FILE_SYNC.with(|flag| flag.set(true));
    f.host.advance_save();
    assert_eq!(markers(&mut f), 1);
    tine_files::atomic_file::FAIL_FILE_SYNC.with(|flag| flag.set(false));
    reset_syncs();
    f.restart();
    assert_eq!(f.host.observe("a.md"), Disposition::Applied);
    assert_eq!(f.save("a.md"), Outcome::Published);
    assert!(
        syncs() >= 1,
        "Published after restart without flushing the readable trash payload"
    );
    assert_eq!(markers(&mut f), 0);
    assert!(trash_holds(&f, b"unflushed-external"));
}

/// A marker whose payload was never moved (crash between marker and move)
/// owes nothing: launch retires it without listing the trash.
#[test]
fn restart_after_marker_before_move_retires_the_missing_payload_marker() {
    let mut f = Fixture::new();
    f.send("a.md", RequestKind::Open);
    assert_eq!(f.host.delete("a.md"), Disposition::Pending);
    f.drain();
    assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
    f.host.advance_save(); // guard
    f.host.advance_save(); // marker
    assert_eq!(markers(&mut f), 1);
    relaunch(&mut f);
    assert_eq!(markers(&mut f), 0);
    assert!(f.host.custody.is_empty());
    // The file was never moved: text typed now was typed on no file. The save
    // finds the file, so the two are asked about and nothing is written.
    f.edit("a.md", "recreated");
    assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
    while f.host.job.is_some() {
        f.host.advance_save();
    }
    assert!(f.host.asks("a.md"));
    assert_eq!(f.host.start_save("a.md"), Disposition::Disabled);
    assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"A");
    assert_eq!(fs::read_dir(&f.trash).unwrap().count(), 0);
}

/// REVIEW-2b F3 + REVIEW-A3: a collision after launch rewrites no draft and
/// leaves no unused marker; the retry uses a fresh payload name.
#[test]
fn collision_after_launch_rewrites_no_draft_and_leaves_no_unused_marker() {
    let mut f = Fixture::new();
    f.send("a.md", RequestKind::Open);
    assert_eq!(f.host.delete("a.md"), Disposition::Pending);
    f.drain();
    f.restart();
    let drafts = f.host.fs.draft_files(true);
    let text = |f: &mut Fixture| {
        let record = drafts::scan(f.host.fs.draft_files(true)).logical["a.md"].clone();
        (record.bytes, record.base)
    };
    let unsaved = text(&mut f);
    assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
    f.host.advance_save(); // guard
    f.host.advance_save(); // marker
    let (_, payload) = f.host.job.as_ref().unwrap().marker.clone().unwrap();
    let foreign = tine_store::host_seam::host_trash_path(&f.graph, &payload).unwrap();
    fs::write(&foreign, b"foreign").unwrap();
    f.host.advance_save(); // real EEXIST
    assert!(
        f.host.worker.is_none(),
        "collision installed a draft rewrite"
    );
    assert_eq!(f.host.job.as_ref().unwrap().phase, SavePhase::Marker);
    assert_eq!(markers(&mut f), 0, "unused marker retired");
    assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"A");
    assert_eq!(f.host.fs.draft_files(true), drafts);
    f.restart(); // a crash between the collision and the retry
    assert_eq!(text(&mut f), unsaved);
    assert_eq!(f.save("a.md"), Outcome::Published);
    assert_eq!(fs::read(&foreign).unwrap(), b"foreign");
    assert!(trash_holds(&f, b"A"));
    assert_eq!(markers(&mut f), 0);
}

/// K6 (1): only the no-replace move's target-exists is a collision. A file
/// where the trash directory belongs (sync delivery or an external tool put
/// it there) fails the directory step with `AlreadyExists` on Linux, macOS
/// and Windows; that is an I/O failure the failure bound counts, never a
/// retried collision (it spun uncounted on Windows, J7).
#[test]
fn a_file_at_the_trash_directory_fails_the_delete_instead_of_colliding() {
    let mut f = Fixture::new();
    fs::remove_dir(&f.trash).unwrap();
    fs::write(&f.trash, b"not a dir").unwrap();
    f.send("a.md", RequestKind::Open);
    assert_eq!(f.host.delete("a.md"), Disposition::Pending);
    f.drain();
    assert_eq!(f.save("a.md"), Outcome::Failed);
    assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"A");
    assert_eq!(fs::read(&f.trash).unwrap(), b"not a dir");
}

/// REVIEW-2b F4: delete/recreate cycles whose trash witnesses are Unsupported
/// leave zero markers and do bounded, non-growing work per cycle.
#[test]
fn weak_trash_cycles_leave_zero_markers_and_bounded_work() {
    let mut f = Fixture::new();
    let mut per_cycle = vec![];
    let weak_save = |f: &mut Fixture| {
        assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
        for _ in 0..12 {
            if f.host.job.is_none() {
                break;
            }
            if matches!(
                f.host.job.as_ref().unwrap().phase,
                SavePhase::TrashSync | SavePhase::Custody
            ) {
                tine_files::directory_durability::SYNC_ERROR
                    .with(|error| error.set(Some(io::ErrorKind::InvalidInput)));
            }
            f.host.advance_save();
        }
        assert!(f.host.pages["a.md"].clean());
    };
    for cycle in 0..6 {
        f.send("a.md", RequestKind::Open);
        assert_eq!(f.host.delete("a.md"), Disposition::Pending);
        f.drain();
        reset_syncs();
        weak_save(&mut f);
        f.edit("a.md", &format!("again {cycle}"));
        weak_save(&mut f);
        per_cycle.push(syncs());
        assert_eq!(markers(&mut f), 0, "cycle {cycle}");
        assert!(f.host.custody.is_empty(), "cycle {cycle}");
    }
    assert!(
        per_cycle.iter().all(|&n| n == per_cycle[0]),
        "file syncs per cycle grow: {per_cycle:?}"
    );
}

/// REVIEW-2b F5 / R-STORAGE-ERROR: trash custody that cannot complete (here an
/// unreadable trash directory, so neither the payload's stat nor the
/// directory's sync succeeds) fails saves of the page twice, then the
/// three-failure escape lets the save go ahead with a sticky error. Discard
/// never waits for trash custody.
#[cfg(unix)]
#[test]
fn unsyncable_trash_escapes_after_three_failures_and_never_blocks_discard() {
    use std::os::unix::fs::PermissionsExt;
    for discard in [false, true] {
        let mut f = Fixture::new();
        delete_through_move(&mut f);
        f.host
            .fs
            .faults
            .insert(Phase::TrashSync, [io::ErrorKind::Other].into());
        f.host.advance_save();
        assert!(f.host.job.is_none());
        let trash = f.trash.clone();
        fs::set_permissions(&trash, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read_dir(&trash).is_ok() {
            fs::set_permissions(&trash, fs::Permissions::from_mode(0o700)).unwrap();
            eprintln!("running with CAP_DAC_OVERRIDE; the unreadable fault is unavailable");
            return;
        }
        relaunch(&mut f);
        assert_eq!(markers(&mut f), 1, "unfinished custody is kept as debt");
        assert_eq!(f.host.observe("a.md"), Disposition::Applied);
        f.edit("a.md", "recreated");
        if discard {
            f.send("a.md", gives_up(&f.host, "a.md"));
            assert!(!f.host.pages["a.md"].typed && f.host.pages["a.md"].buf.is_none());
            f.host
                .fs
                .faults
                .insert(Phase::TrashSync, [io::ErrorKind::Other; 3].into());
            if f.host.begin_draft("a.md") == Disposition::Pending {
                f.drain();
            }
            assert!(f.host.worker.is_none());
            assert_eq!(
                f.host.fs.faults[&Phase::TrashSync].len(),
                3,
                "no trash barrier"
            );
            fs::set_permissions(&trash, fs::Permissions::from_mode(0o700)).unwrap();
            continue;
        }
        assert_eq!(f.save("a.md"), Outcome::Failed);
        assert_eq!(f.save("a.md"), Outcome::Failed);
        assert_eq!(f.save("a.md"), Outcome::Published);
        assert!(f
            .host
            .events
            .iter()
            .any(|event| matches!(event, Event::CustodyError { .. })));
        assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"recreated");
        fs::set_permissions(&trash, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(markers(&mut f), 1, "the marker stays for the next launch");
        relaunch(&mut f);
        assert_eq!(markers(&mut f), 0);
    }
}

/// REVIEW-2b F9: a recreation (or undo) of P never renames before P's custody
/// phases complete. Unrelated trash entries never participate (REVIEW-A3 R1).
#[test]
fn recreation_never_renames_before_custody_completes() {
    for bytes in ["recreated", "A"] {
        for restart in [false, true] {
            let mut f = Fixture::new();
            delete_through_move(&mut f);
            f.host
                .fs
                .faults
                .insert(Phase::TrashSync, [io::ErrorKind::Other].into());
            f.host.advance_save();
            assert!(f.host.pages["a.md"].risk);
            assert_eq!(f.host.observe("a.md"), Disposition::Applied);
            fs::create_dir(f.trash.join("unrelated-unreadable__a.md")).unwrap();
            if restart {
                f.host
                    .fs
                    .faults
                    .insert(Phase::TrashSync, [io::ErrorKind::Other].into());
                relaunch(&mut f);
                assert_eq!(f.host.fs.faults[&Phase::TrashSync].len(), 0);
                assert_eq!(markers(&mut f), 1);
                assert_eq!(f.host.observe("a.md"), Disposition::Applied);
            }
            f.edit("a.md", bytes);
            f.host
                .fs
                .faults
                .insert(Phase::TrashSync, [io::ErrorKind::Other].into());
            assert_eq!(f.save("a.md"), Outcome::Failed);
            assert!(!f.graph.join("a.md").exists(), "renamed before custody");
            reset_syncs();
            assert_eq!(f.save("a.md"), Outcome::Published);
            assert_eq!(syncs(), 1, "the page's own temp (no payload data, RO3 (a))");
            assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), bytes.as_bytes());
            assert_eq!(markers(&mut f), 0);
            assert!(f.host.custody.is_empty());
        }
    }
}

/// Discard has no trash barrier (A4 rule 4): it completes while trash
/// syncs would fail, and the marker carries the custody to the next launch.
#[test]
fn discard_has_no_trash_barrier_and_launch_completes_custody() {
    let mut f = Fixture::new();
    f.send("a.md", RequestKind::Open);
    assert_eq!(f.host.delete("a.md"), Disposition::Pending);
    f.drain();
    assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
    f.host.advance_save();
    f.host.advance_save();
    fs::write(f.graph.join("a.md"), b"unflushed R1 payload").unwrap();
    f.host.advance_save();
    tine_files::directory_durability::SYNC_ERROR
        .with(|error| error.set(Some(io::ErrorKind::Other)));
    f.host.advance_save();
    fs::write(f.graph.join("a.md"), b"externally recreated").unwrap();
    f.send("a.md", gives_up(&f.host, "a.md"));
    assert!(f.host.pages["a.md"].clean());
    f.host
        .fs
        .faults
        .insert(Phase::TrashSync, [io::ErrorKind::Other; 3].into());
    if f.host.begin_draft("a.md") == Disposition::Pending {
        f.drain();
    }
    assert!(f.host.logical_drafts().is_empty());
    assert_eq!(
        f.host.fs.faults[&Phase::TrashSync].len(),
        3,
        "no trash barrier"
    );
    f.host.fs.faults.clear();
    assert_eq!(markers(&mut f), 1);
    reset_syncs();
    relaunch(&mut f);
    assert_eq!(syncs(), 0, "launch custody syncs no payload data (RO3 (a))");
    assert_eq!(markers(&mut f), 0);
    assert!(trash_holds(&f, b"unflushed R1 payload"));
    f.edit("a.md", "later edit");
    assert_eq!(f.save("a.md"), Outcome::Published);
}

/// A second deletion while the first payload's custody is owed: the save
/// completes the earlier custody first, then moves the new source under a
/// fresh name; both payloads survive and no marker remains.
#[test]
fn second_deletion_with_owed_custody_keeps_both_payloads() {
    for restart_before in [false, true] {
        let mut f = Fixture::new();
        delete_through_move(&mut f);
        f.host
            .fs
            .faults
            .insert(Phase::TrashSync, [io::ErrorKind::Other].into());
        f.host.advance_save();
        if restart_before {
            f.host
                .fs
                .faults
                .insert(Phase::TrashSync, [io::ErrorKind::Other].into());
            relaunch(&mut f);
            assert_eq!(f.host.fs.faults[&Phase::TrashSync].len(), 0);
            assert_eq!(markers(&mut f), 1);
        }
        fs::write(f.graph.join("a.md"), b"second").unwrap();
        let version = f.host.pages["a.md"].version;
        f.send(
            "a.md",
            RequestKind::Submit {
                bytes: None,
                version,
                resolve: Some(Some(Arc::from(b"second".as_slice()))),
                from: None,
            },
        );
        assert_eq!(f.host.observe("a.md"), Disposition::Applied);
        assert!(!f.host.pages["a.md"].conflict);
        reset_syncs();
        assert_eq!(f.save("a.md"), Outcome::Published);
        assert_eq!(syncs(), 1, "the new marker (no payload data, RO3 (a))");
        assert!(trash_holds(&f, b"A") && trash_holds(&f, b"second"));
        assert_eq!(fs::read_dir(&f.trash).unwrap().count(), 2);
        assert_eq!(markers(&mut f), 0);
    }
}

/// An op over k pages with several deletions: each keeps its own marker
/// across a restart, and launch completes each independently. Here the
/// unpaired operation (no move, the legacy body), which has no order; the
/// paired rename's order survives the restart
/// (`k_page_rename_keeps_its_order_and_deletion_custody_after_restart`).
#[test]
fn k_page_operation_keeps_independent_deletion_custody_after_restart() {
    let mut f = Fixture::new();
    let effects = BTreeMap::from([
        ("a.md".to_string(), (None, Some(Arc::from(&b"A"[..])))),
        ("b.md".to_string(), (None, Some(Arc::from(&b"B"[..])))),
        ("c.md".to_string(), (Some(Arc::from(&b"A"[..])), None)),
    ]);
    assert_eq!(f.host.apply(&effects, &[]), Disposition::Pending);
    f.drain();
    assert_eq!(f.save("c.md"), Outcome::Published);
    let fault = |f: &mut Fixture| {
        f.host
            .fs
            .faults
            .insert(Phase::TrashSync, [io::ErrorKind::Other].into());
    };
    fault(&mut f);
    assert_eq!(f.save("b.md"), Outcome::Uncertain);
    // A restart (completion only): launch's custody for b fails again, so
    // b's marker stays, and a's recovered deletion runs.
    fault(&mut f);
    relaunch(&mut f);
    fault(&mut f);
    assert_eq!(f.save("a.md"), Outcome::Uncertain);
    assert_eq!(markers(&mut f), 2);
    reset_syncs();
    relaunch(&mut f);
    assert_eq!(syncs(), 0, "launch custody syncs no payload data (RO3 (a))");
    assert_eq!(markers(&mut f), 0);
    for page in ["a.md", "b.md"] {
        assert_eq!(f.host.observe(page), Disposition::Applied);
        reset_syncs();
        assert_eq!(f.save(page), Outcome::Published);
        assert_eq!(syncs(), 1, "only the restored deletion's marker");
    }
    assert_eq!(fs::read(f.graph.join("c.md")).unwrap(), b"A");
    assert_eq!(fs::read_dir(&f.trash).unwrap().count(), 2);
}

/// The paired case: a rename whose referrer is also deleted. Each deletion
/// keeps its own marker across restarts, and the order survives them: the
/// source's removal still waits for the referrer's witness after a relaunch.
#[test]
fn k_page_rename_keeps_its_order_and_deletion_custody_after_restart() {
    let mut f = Fixture::new();
    assert_eq!(
        f.host.rename_with(
            "a.md",
            "c.md",
            &BTreeSet::from(["b.md".into()]),
            |bytes, _, moving| Ok(if moving { bytes.clone() } else { None })
        ),
        Disposition::Pending
    );
    f.drain();
    // Option 2's order while Tine runs: the destination, then the referrer,
    // then the source's deletion, each after the previous one published.
    assert_eq!(f.host.start_save("a.md"), Disposition::Waiting);
    assert_eq!(f.host.start_save("b.md"), Disposition::Waiting);
    assert_eq!(f.save("c.md"), Outcome::Published);
    assert_eq!(fs::read(f.graph.join("c.md")).unwrap(), b"A");
    let fault = |f: &mut Fixture| {
        f.host
            .fs
            .faults
            .insert(Phase::TrashSync, [io::ErrorKind::Other].into());
    };
    fault(&mut f);
    assert_eq!(f.save("b.md"), Outcome::Uncertain);
    assert_eq!(
        f.host.start_save("a.md"),
        Disposition::Waiting,
        "b is unwitnessed"
    );
    // A restart keeps the order. b's removal is done; its custody fails
    // again, so its marker stays. a waits for c, which is saved once more.
    fault(&mut f);
    relaunch(&mut f);
    assert_eq!(markers(&mut f), 1, "b's marker stays");
    assert!(!f.host.pages.contains_key("b.md"));
    assert_eq!(f.host.start_save("a.md"), Disposition::Waiting);
    f.host.observe("c.md");
    assert_eq!(f.save("c.md"), Outcome::Published);
    fault(&mut f);
    assert_eq!(f.save("a.md"), Outcome::Uncertain);
    assert_eq!(markers(&mut f), 2, "and a's own");
    reset_syncs();
    relaunch(&mut f);
    assert_eq!(syncs(), 0, "launch custody syncs no payload data (RO3 (a))");
    assert_eq!(markers(&mut f), 0);
    f.host.observe("c.md");
    assert_eq!(f.save("c.md"), Outcome::Published);
    assert!(f.host.pages.values().all(|p| !p.risk && !p.conflict));
    assert!(!f.graph.join("a.md").exists() && !f.graph.join("b.md").exists());
    assert_eq!(fs::read(f.graph.join("c.md")).unwrap(), b"A");
    assert_eq!(fs::read_dir(&f.trash).unwrap().count(), 2);
}

/// REVIEW-A3 R1: the adapter locates payloads by recorded basename only. It
/// lists exactly two directories, both in app data: the draft store and its
/// custody markers. Listing the graph trash (or `pages/`) would scale with the
/// trash and act on foreign entries.
#[test]
fn the_adapter_never_lists_the_graph_or_its_trash() {
    let source = [
        include_str!("production.rs"),
        include_str!("production_drafts.rs"),
    ];
    let listings: Vec<_> = source
        .iter()
        .flat_map(|file| file.lines())
        .filter(|line| line.contains("read_dir("))
        .map(str::trim)
        .collect();
    assert_eq!(
        listings,
        [
            "for entry in fs::read_dir(&dir).map_err(report)? {",
            "for entry in fs::read_dir(dir)? {",
            "if !is_skeleton_dir(&entry)? || fs::read_dir(entry.path())?.next().transpose()?.is_some() {",
            "for entry in fs::read_dir(drafts)? {"
        ],
        "only app-data directories are listed (REVIEW-A3 R1)"
    );
}

#[test]
fn new_graph_directory_retry_keeps_the_missing_ancestor_sync_obligation() {
    let mut f = Fixture::new();
    let parent = f.graph.join("new/deeper");
    let page = "new/deeper/d.md";
    tine_files::directory_durability::SYNC_ERROR
        .with(|error| error.set(Some(io::ErrorKind::Other)));
    assert!(f
        .host
        .fs
        .page_temp(page, &Some(Arc::from(b"draft".as_slice())), &[])
        .is_err());
    assert!(parent.exists());
    #[cfg(feature = "test-faults")]
    tine_files::directory_durability::take_synced_directories();
    f.host
        .fs
        .page_temp(page, &Some(Arc::from(b"draft".as_slice())), &[])
        .unwrap();
    #[cfg(feature = "test-faults")]
    assert_eq!(
        tine_files::directory_durability::take_synced_directories(),
        vec![f.graph.clone(), f.graph.join("new")]
    );
    f.host.fs.page_finish(page);
}

#[test]
fn semantic_rename_preserves_unrelated_prose_title_aliases_and_org_literals() {
    for (key, raw, expected) in [
        (
            "b.md",
            "title:: Referrer\nalias:: Alias\n- A prose [[A]] [[Other]] `[[A]]`\n",
            "title:: Referrer\nalias:: Alias\n- A prose [[C]] [[Other]] `[[A]]`\n",
        ),
        (
            "b.org",
            "#+TITLE: Referrer\n* A prose [[A]] [[Other]]\n#+BEGIN_SRC\n[[A]]\n#+END_SRC\n",
            "#+TITLE: Referrer\n* A prose [[C]] [[Other]]\n#+BEGIN_SRC\n[[A]]\n#+END_SRC\n",
        ),
    ] {
        let mut f = Fixture::new();
        fs::write(
            f.graph.join("a.md"),
            b"title:: A\nalias:: SourceAlias\n- body\n",
        )
        .unwrap();
        fs::write(f.graph.join(key), raw).unwrap();
        if key != "b.md" {
            f.host.keys.insert(key.into());
            f.host.locks.insert(key.into(), Arc::new(Mutex::new(())));
        }
        // This clean held buffer was never supplied in the caller's index list.
        f.send(key, RequestKind::Open);
        assert_eq!(
            f.host.rename("a.md", "c.md", &BTreeSet::new(), "A", "C",),
            Disposition::Pending
        );
        f.drain();
        assert_eq!(f.host.pages[key].buf.as_deref(), Some(expected.as_bytes()));
        assert_eq!(
            f.host.pages["c.md"].buf.as_deref(),
            Some(b"title:: C\nalias:: SourceAlias\n- body\n".as_slice())
        );
        // Option 2's order: the referrer saves once the destination published.
        assert_eq!(f.host.start_save(key), Disposition::Waiting);
        assert_eq!(f.save("c.md"), Outcome::Published);
        assert_eq!(f.save(key), Outcome::Published);
        assert_eq!(fs::read(f.graph.join(key)).unwrap(), expected.as_bytes());
    }
}

fn record(wseq: u64, bytes: &str) -> Record {
    Record {
        page: "a.md".into(),
        wseq,
        version: wseq,
        base: Base::Known(Some(Arc::from(b"A".as_slice()))),
        bytes: Some(Arc::from(bytes.as_bytes())),
    }
}

#[test]
fn drafts_have_separate_readable_and_durable_witnesses_and_removal_retries_only_sync() {
    let mut f = Fixture::new();
    let name = drafts::page_name("a.md");
    let mut vehicle = Vehicle::write(name.clone(), &[record(1, "mine")]);
    vehicle.advance(&mut f.host.fs);
    assert_eq!(vehicle.stage, Stage::Rename);
    assert!(f.host.fs.draft_files(false).is_empty());
    vehicle.advance(&mut f.host.fs);
    assert_eq!(vehicle.stage, Stage::Sync);
    assert_eq!(f.host.fs.draft_files(false).len(), 1);
    assert!(f.host.fs.draft_files(true).is_empty());
    vehicle.advance(&mut f.host.fs);
    assert_eq!(vehicle.stage, Stage::Present);
    assert_eq!(
        drafts::scan(f.host.fs.draft_files(true)).logical["a.md"],
        record(1, "mine")
    );
    let path = f.app.join("drafts-v2/test-graph").join(&name);
    assert_eq!(&fs::read(&path).unwrap()[..8], b"TINEDRF2");
    let mut remove = Vehicle::remove(name);
    remove.advance(&mut f.host.fs);
    assert!(!path.exists());
    f.host
        .fs
        .faults
        .insert(Phase::DraftSync, [io::ErrorKind::Other].into());
    remove.advance(&mut f.host.fs);
    assert_eq!(remove.stage, Stage::UnlinkSync);
    assert_eq!(f.host.fs.draft_files(true).len(), 1);
    // Any repeated unlink would fail; retry must perform the missing sync only.
    f.host
        .fs
        .faults
        .insert(Phase::DraftUnlink, [io::ErrorKind::PermissionDenied].into());
    remove.advance(&mut f.host.fs);
    assert_eq!(remove.stage, Stage::Absent);
    assert!(f.host.fs.draft_files(true).is_empty());
    assert_eq!(f.host.fs.faults[&Phase::DraftUnlink].len(), 1);
}

#[test]
fn app_data_einval_and_persistent_errors_never_become_unsupported_or_release_custody() {
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    f.host.switch_request();
    assert_eq!(f.host.begin_draft("a.md"), Disposition::Pending);
    f.host.advance_draft();
    f.host.advance_draft();
    for _ in 0..3 {
        tine_files::directory_durability::SYNC_ERROR
            .with(|error| error.set(Some(io::ErrorKind::InvalidInput)));
        f.host.advance_draft();
    }
    assert_eq!(
        f.host.worker.as_ref().unwrap().task.stage,
        Stage::CleanupUnlink
    );
    f.host.advance_draft();
    for _ in 0..4 {
        tine_files::directory_durability::SYNC_ERROR
            .with(|error| error.set(Some(io::ErrorKind::Other)));
        f.host.advance_draft();
        assert_eq!(
            f.host.worker.as_ref().unwrap().task.stage,
            Stage::CleanupSync
        );
        // The vehicle stays the worker's; the page's own save does not wait.
        assert!(f.host.busy("a.md") && !f.host.holds_up("a.md"));
        assert!(f.host.logical_drafts().is_empty());
    }
    f.drain();
    assert!(f.host.pages["a.md"].risk);
    assert_eq!(f.host.begin_draft("a.md"), Disposition::Pending);
    f.drain();
    assert_eq!(
        f.host.logical_drafts()["a.md"].bytes,
        f.host.pages["a.md"].buf
    );
}

#[test]
fn failed_fresh_vehicle_does_not_touch_an_existing_draft() {
    let mut f = Fixture::new();
    let old_name = drafts::page_name("a.md");
    let mut old = Vehicle::write(old_name.clone(), &[record(1, "old")]);
    for _ in 0..3 {
        old.advance(&mut f.host.fs);
    }
    for phase in [Phase::DraftTemp, Phase::DraftRename] {
        f.host
            .fs
            .faults
            .insert(phase, [io::ErrorKind::Other].into());
        let mut fresh = Vehicle::write(drafts::page_name("a.md"), &[record(2, "new")]);
        for _ in 0..4 {
            fresh.advance(&mut f.host.fs);
        }
        assert_eq!(fresh.stage, Stage::Absent);
        assert_eq!(
            drafts::scan(f.host.fs.draft_files(true)).logical["a.md"],
            record(1, "old")
        );
    }
    // Real EEXIST on a fresh-file publication also leaves the earlier vehicle.
    let mut collision = Vehicle::write(old_name, &[record(2, "new")]);
    collision.advance(&mut f.host.fs);
    collision.advance(&mut f.host.fs);
    assert_eq!(collision.stage, Stage::Absent);
    assert_eq!(
        drafts::scan(f.host.fs.draft_files(false)).logical["a.md"],
        record(1, "old")
    );
}

#[test]
fn process_restart_selects_newest_draft_preserves_corruption_and_ignores_v1() {
    let mut f = Fixture::new();
    let v1 = f.app.join("drafts/test-graph.v1.json");
    fs::create_dir_all(v1.parent().unwrap()).unwrap();
    fs::write(&v1, b"untouched-v1").unwrap();
    for (seq, bytes) in [(1, "older"), (2, "newest")] {
        let mut vehicle = Vehicle::write(drafts::page_name("a.md"), &[record(seq, bytes)]);
        for _ in 0..3 {
            vehicle.advance(&mut f.host.fs);
        }
    }
    let dir = f.app.join("drafts-v2/test-graph");
    let mut corrupt = drafts::encode(&[record(3, "corrupt")]);
    corrupt[10] ^= 1;
    fs::write(dir.join("p-broken.draft"), &corrupt).unwrap();
    f.restart();
    assert_eq!(
        f.host.pages["a.md"].buf.as_deref(),
        Some(b"newest".as_slice())
    );
    assert!(f.host.pages["a.md"].typed && f.host.pages["a.md"].risk);
    assert!(!f.host.pages["a.md"].conflict);
    assert_eq!(f.host.pages["a.md"].version, 2, "its record's");
    assert_eq!(f.host.fs.draft_files(true).len(), 1);
    assert!(f
        .host
        .events
        .contains(&Event::Unreadable("p-broken.draft".into())));
    let backups: Vec<_> = fs::read_dir(dir.join("unreadable")).unwrap().collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(
        fs::read(backups[0].as_ref().unwrap().path()).unwrap(),
        corrupt
    );
    assert_eq!(fs::read(v1).unwrap(), b"untouched-v1");
    assert!(f.root.path().exists());
}

/// An operation without a move keeps its record whole over any number of
/// starts, until its pages are saved.
#[test]
fn real_operation_install_and_restarts_keep_all_records() {
    let mut f = Fixture::new();
    fs::write(f.graph.join("b.md"), b"- [[A]]\n").unwrap();
    let bytes = |b: &[u8]| Some(Arc::from(b));
    let effects = BTreeMap::from([
        ("a.md".to_string(), (None, bytes(b"A"))),
        (
            "b.md".to_string(),
            (bytes(b"- [[C]]\n"), bytes(b"- [[A]]\n")),
        ),
        ("c.md".to_string(), (bytes(b"A"), None)),
    ]);
    assert_eq!(f.host.apply(&effects, &[]), Disposition::Pending);
    for _ in 0..3 {
        f.host.advance_draft();
    }
    assert_eq!(f.host.start_save("c.md"), Disposition::Waiting);
    for _ in 0..3 {
        f.restart(); // durable-but-unapplied op recovered from real files
        assert_eq!(f.host.pages["c.md"].buf.as_deref(), Some(b"A".as_slice()));
        assert_eq!(f.host.pages["a.md"].buf, None);
        assert_eq!(
            f.host.pages["b.md"].buf.as_deref(),
            Some(b"- [[C]]\n".as_slice())
        );
        let files = f.host.fs.draft_files(true);
        assert_eq!(files.len(), 1, "the operation's record stays whole");
        assert_eq!(drafts::scan(files).logical.len(), 3);
    }
    assert_eq!(f.save("b.md"), Outcome::Published);
    // The page the operation makes is written: its place is still empty.
    f.host.observe("c.md");
    assert_eq!(f.save("c.md"), Outcome::Published);
    assert_eq!(fs::read(f.graph.join("c.md")).unwrap(), b"A");
}

/// A rename's: the start leaves its one draft as it is, and puts its order
/// back (the receiver saves first).
#[test]
fn real_paired_operation_restart_keeps_all_records_in_one_draft() {
    let mut f = Fixture::new();
    fs::write(f.graph.join("b.md"), b"- [[A]]\n").unwrap();
    assert_eq!(
        f.host
            .rename("a.md", "c.md", &BTreeSet::from(["b.md".into()]), "A", "C",),
        Disposition::Pending
    );
    for _ in 0..3 {
        f.host.advance_draft();
    }
    assert_eq!(f.host.start_save("c.md"), Disposition::Waiting);
    f.restart(); // durable-but-unapplied op recovered from real files
    assert_eq!(f.host.pages["c.md"].buf.as_deref(), Some(b"A".as_slice()));
    assert_eq!(f.host.pages["a.md"].buf, None);
    assert_eq!(
        f.host.pages["b.md"].buf.as_deref(),
        Some(b"- [[C]]\n".as_slice())
    );
    let files = f.host.fs.draft_files(true);
    assert_eq!(files.len(), 1, "not exploded");
    assert_eq!(
        drafts::decode(&files[0].1).unwrap().len(),
        3,
        "every record"
    );
    assert!(drafts::pairs_of(&files[0].1).is_some());
    assert_eq!(f.host.start_save("a.md"), Disposition::Waiting);
    assert_eq!(f.save("c.md"), Outcome::Published);
    assert_eq!(fs::read(f.graph.join("c.md")).unwrap(), b"A");
}

/// REVIEW-2b-r2 R2, hosted Windows only: under a plain (non-verbatim) app-data
/// root whose marker path passes MAX_PATH, the marker publish (the shared
/// no-replace move) succeeds and the deletion it guards completes.
#[cfg(windows)]
#[test]
fn windows_marker_publish_under_a_long_app_data_root() {
    let root = tempfile::tempdir().unwrap();
    let graph = root.path().join("graph");
    let mut app = root.path().join("app");
    while app.as_os_str().len() < 280 {
        app.push("a-long-app-data-directory-name");
    }
    let trash = graph.join("logseq/.recycle");
    fs::create_dir_all(&trash).unwrap();
    fs::create_dir_all(&app).unwrap();
    fs::write(graph.join("a.md"), b"A").unwrap();
    let io = ProductionIo::attach(&graph, &app, "test-graph", &trash);
    let locks = ["a.md"]
        .into_iter()
        .map(|key| (key.into(), Arc::new(Mutex::new(()))))
        .collect();
    let mut f = Fixture {
        root,
        graph,
        app,
        trash,
        host: Host::new(io, locks),
    };
    assert!(custody_dir(&f).join("x".repeat(40)).as_os_str().len() > 300);
    f.send("a.md", RequestKind::Open);
    assert_eq!(f.host.delete("a.md"), Disposition::Pending);
    f.drain();
    assert_eq!(f.save("a.md"), Outcome::Published);
    assert!(!f.graph.join("a.md").exists());
    assert!(trash_holds(&f, b"A"));
    assert_eq!(markers(&mut f), 0);
}

/// REVIEW-2b-r2 V1: a regular file named `trash-custody` (imported or left by
/// a crash; malformed state) is quarantined with its bytes preserved, the
/// directory is recreated, and the graph opens.
#[test]
fn r2_listing_error_never_blocks_launch() {
    let mut f = Fixture::new();
    f.host.stop();
    let dir = custody_dir(&f);
    let _ = fs::remove_dir(&dir);
    fs::write(&dir, b"not a directory").unwrap();
    f.host.fs = ProductionIo::attach(&f.graph, &f.app, "test-graph", &f.trash);
    assert_eq!(f.host.launch(), Disposition::Applied);
    assert!(f.host.alive);
    assert!(dir.is_dir());
    assert_eq!(f.host.custody_unknown, None);
    let event = Event::Unreadable("trash-custody".into());
    assert!(f.host.events.contains(&event));
    let unreadable = f.app.join("drafts-v2/test-graph/unreadable");
    let kept: Vec<_> = fs::read_dir(unreadable)
        .unwrap()
        .map(|entry| fs::read(entry.unwrap().path()).unwrap())
        .collect();
    assert_eq!(kept, [b"not a directory".to_vec()]);
    f.drain();
    f.edit("a.md", "after");
    assert_eq!(f.save("a.md"), Outcome::Published);
    // The reviewer's order: the swap happens after the adapter's scan, so
    // launch's listing meets it; the graph still opens, custody unknown.
    f.host.stop();
    f.host.fs = ProductionIo::attach(&f.graph, &f.app, "test-graph", &f.trash);
    fs::remove_dir(&dir).unwrap();
    fs::write(&dir, b"swapped").unwrap();
    assert_eq!(f.host.launch(), Disposition::Applied);
    assert!(f.host.alive && f.host.custody_unknown.is_some());
}

/// REVIEW-2b-r2 V1: any other listing error (disk error) opens the graph with
/// a sticky custody-unknown condition that is never read as "no debt"; saves
/// proceed (R-STORAGE-ERROR), and a later successful listing adopts and
/// settles the debt as launch would, then clears the condition.
#[test]
fn r2_listing_failure_opens_the_graph_until_a_retry_settles_the_debt() {
    let mut f = Fixture::new();
    delete_through_move(&mut f);
    f.host.stop();
    f.host.fs = ProductionIo::attach(&f.graph, &f.app, "test-graph", &f.trash);
    f.host
        .fs
        .faults
        .insert(Phase::CustodyList, [io::ErrorKind::Other; 2].into());
    // The deletion's operation vehicle survives.
    assert!(matches!(
        f.host.launch(),
        Disposition::Applied | Disposition::Pending
    ));
    f.drain();
    let unknown = f.host.custody_unknown.clone().unwrap();
    assert!(unknown.contains("trash-custody"), "{unknown}");
    assert_eq!(markers(&mut f), 1, "unknown is not an empty listing");
    f.edit("b.md", "saved while unknown");
    assert_eq!(f.save("b.md"), Outcome::Published);
    f.host.recover_custody();
    assert!(
        f.host.custody_unknown.is_some(),
        "a failed retry stays unknown"
    );
    assert_eq!(markers(&mut f), 1);
    f.host.recover_custody();
    assert_eq!(f.host.custody_unknown, None);
    assert!(f.host.custody.is_empty());
    assert_eq!(markers(&mut f), 0);
    assert!(trash_holds(&f, b"A"));
}

/// REVIEW-2b-r2 V2: a reported retirement error after completed custody is
/// retire-only debt. Four delete/recreate cycles publish normally; once the
/// disk recovers, progress's backoff retry leaves no marker on disk.
#[test]
fn r2_retirement_errors_do_not_turn_into_history() {
    let mut f = Fixture::new();
    for cycle in 0..4 {
        f.send("a.md", RequestKind::Open);
        assert_eq!(f.host.delete("a.md"), Disposition::Pending);
        f.drain();
        let fault = [io::ErrorKind::Other].into();
        f.host.fs.faults.insert(Phase::CustodyRetire, fault);
        assert_eq!(f.save("a.md"), Outcome::Published);
        f.edit("a.md", &format!("recreated {cycle}"));
        assert_eq!(f.save("a.md"), Outcome::Published, "never blocks a save");
    }
    assert_eq!(markers(&mut f), 4);
    assert!(f.host.custody.is_empty(), "no custody is owed");
    let dir = custody_dir(&f);
    let Fixture { root, host, .. } = f;
    let clock = super::native_cost::ManualClock(std::cell::Cell::new(0));
    let mut p = super::progress::Progress::new(host, clock);
    // The four deletions' records leave first, one step at a time.
    for now in (0..=2000).step_by(100) {
        p.clock.0.set(now);
        p.poll();
    }
    assert!(p.host.retire.is_empty());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    drop(root);
}

/// REVIEW-2b-r2 V2: a process cut between the marker temp's write and its
/// rename leaves an unpublished temp (no destructor runs). Launch reclaims
/// it, so repeated cuts never accumulate physical entries.
#[test]
fn r2_marker_temp_crash_cuts_do_not_accumulate() {
    let mut f = Fixture::new();
    for i in 0..4 {
        let dir = custody_dir(&f);
        fs::create_dir_all(&dir).unwrap();
        let marker = dir.join(format!("{i}.tcm"));
        std::mem::forget(
            tine_files::atomic_file::PreparedWrite::prepare(
                &marker,
                tine_files::atomic_file::Source::Bytes(b"M"),
                tine_files::atomic_file::Mode::Default,
                tine_files::atomic_file::TempTag::Replace,
            )
            .unwrap(),
        );
        assert_eq!(markers(&mut f), 1);
        let synced = relaunch(&mut f);
        assert_eq!(markers(&mut f), 0);
        // The unlink is made durable; a launch with no temp owes no sync.
        #[cfg(feature = "test-faults")]
        assert!(synced.contains(&dir), "{synced:?}");
        #[cfg(feature = "test-faults")]
        assert!(!relaunch(&mut f).contains(&dir));
        let _ = synced;
    }
}

/// A new binding over the same graph and app data (STEP3 §2): no keys
/// until the binding registers them.
fn binding(f: &Fixture) -> Host<ProductionIo> {
    let io = ProductionIo::attach(&f.graph, &f.app, "test-graph", &f.trash);
    Host::new(io, BTreeMap::new())
}

/// A failed save puts the page at risk; its draft is then written.
fn draft_after_failed_save(f: &mut Fixture, key: &str) {
    f.host
        .fs
        .faults
        .insert(Phase::PageTemp, [io::ErrorKind::Other].into());
    assert_eq!(f.host.start_save(key), Disposition::Pending);
    f.host.advance_save();
    assert!(f.host.job.is_none() && f.host.pages[key].risk);
    if f.host.begin_draft(key) == Disposition::Pending {
        f.drain();
    }
    assert!(!f.host.fs.draft_files(true).is_empty());
}

/// Whether `dir`'s volume folds case (Windows NTFS, default macOS APFS),
/// probed on the volume itself: never inferred from the target OS.
fn folds_case(dir: &Path) -> bool {
    let probe = dir.join(".Case-Probe");
    fs::write(&probe, b"").unwrap();
    let folds = dir.join(".case-probe").exists();
    fs::remove_file(&probe).unwrap();
    folds
}

/// The spellings in `dir` of entries named `name` up to case, as listed:
/// on a folding volume `exists()` cannot tell `Foo.md` from `foo.md`.
fn spelled(dir: &Path, name: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|listed| listed.eq_ignore_ascii_case(name))
        .collect();
    names.sort();
    names
}

fn relaunch_as(f: &mut Fixture, spellings: &[(&str, &str)]) {
    f.host.stop();
    f.host = binding(f);
    f.host.stop();
    let recovered = f.host.recovered_keys();
    for key in &recovered {
        let spelling = spellings
            .iter()
            .find(|(k, _)| k == key)
            .map_or(key.as_str(), |(_, s)| s);
        f.host
            .register(key.clone(), spelling, Arc::new(Mutex::new(())));
    }
    assert!(matches!(
        f.host.launch(),
        Disposition::Applied | Disposition::Pending
    ));
    f.drain();
}

/// STEP3 §2 / Q4, folding semantics. On a folding volume the store's
/// case-alias resolution spells a recovered `Foo.md` as its entry `foo.md`;
/// the test registers that spelling on every volume. The draft and the
/// custody marker name the old spelling and recover to the same key, and no
/// I/O goes through the old spelling: on a case-sensitive volume that would
/// create a second file, on a folding one respell the entry. Both show in
/// the directory listing.
#[test]
fn an_old_spelling_draft_and_custody_marker_recover_through_the_entry_spelling() {
    let mut f = Fixture::new();
    fs::write(f.graph.join("foo.md"), b"disk").unwrap();
    f.host = binding(&f);
    f.host
        .register("Foo.md".into(), "foo.md", Arc::new(Mutex::new(())));
    f.edit("Foo.md", "draft");
    assert_eq!(f.host.pages["Foo.md"].base, Base::Known(text("disk")));
    draft_after_failed_save(&mut f, "Foo.md");
    // A crash before the save: the draft names `Foo.md`.
    relaunch_as(&mut f, &[("Foo.md", "foo.md")]);
    let page = &f.host.pages["Foo.md"];
    assert!(!page.conflict && page.buf == text("draft"), "{page:?}");
    assert_eq!(f.save("Foo.md"), Outcome::Published);
    assert_eq!(fs::read(f.graph.join("foo.md")).unwrap(), b"draft");
    assert_eq!(spelled(&f.graph, "foo.md"), ["foo.md"]);
    // Delete through the move, then crash holding the custody marker.
    assert_eq!(f.host.delete("Foo.md"), Disposition::Pending);
    f.drain();
    assert_eq!(f.host.start_save("Foo.md"), Disposition::Pending);
    f.host.advance_save(); // guard
    f.host.advance_save(); // marker
    f.host.advance_save(); // move
    assert!(spelled(&f.graph, "foo.md").is_empty());
    assert_eq!(markers(&mut f), 1);
    relaunch_as(&mut f, &[("Foo.md", "foo.md")]);
    assert!(f.host.custody.is_empty());
    assert_eq!(markers(&mut f), 0);
    assert!(trash_holds(&f, b"draft"));
    assert_eq!(f.host.pages["Foo.md"].buf, None);
    assert_eq!(f.host.observe("Foo.md"), Disposition::Applied);
    assert_eq!(f.save("Foo.md"), Outcome::Published);
    assert!(spelled(&f.graph, "foo.md").is_empty());
}

/// Q4, case-sensitive semantics: a case-only rename to an absent distinct
/// entry is a host rename between two keys with its operation custody. An
/// old-spelling draft does not recover a separate `Foo.md` after a crash.
/// On a folding volume no distinct `foo.md` can exist: the target reads as
/// the source's own entry, so the two-key rename refuses and writes nothing
/// (a case-only move there is the driver's single-key spelling command;
/// binding tests `a_folded_move_operation_keeps_its_key_and_rewrites_referrers`
/// and `a_spelling_move_with_pending_input_is_refused_and_preserves_input_and_spelling`
/// cover its success and pending-input refusal).
#[test]
fn a_case_only_rename_to_a_distinct_entry_is_a_two_key_host_rename() {
    let mut f = Fixture::new();
    fs::write(f.graph.join("Foo.md"), b"disk").unwrap();
    f.host = binding(&f);
    for key in ["Foo.md", "foo.md"] {
        f.host.register(key.into(), key, Arc::new(Mutex::new(())));
    }
    f.edit("Foo.md", "edited");
    draft_after_failed_save(&mut f, "Foo.md");
    assert_eq!(f.save("Foo.md"), Outcome::Published);
    let identity = |bytes: &Text, _: &str, _: bool| Ok(bytes.clone());
    let renamed = f
        .host
        .rename_with("Foo.md", "foo.md", &BTreeSet::new(), identity);
    if folds_case(&f.graph) {
        assert_eq!(renamed, Disposition::Refused);
        f.drain();
        assert_eq!(spelled(&f.graph, "foo.md"), ["Foo.md"]);
        assert_eq!(fs::read(f.graph.join("Foo.md")).unwrap(), b"edited");
        return;
    }
    assert_eq!(renamed, Disposition::Pending);
    f.drain();
    // A crash before either save of the operation.
    relaunch_as(&mut f, &[]);
    assert_eq!(f.host.pages["foo.md"].buf, text("edited"));
    assert_eq!(f.host.pages["Foo.md"].buf, None);
    assert_eq!(f.save("foo.md"), Outcome::Published);
    assert_eq!(f.save("Foo.md"), Outcome::Published);
    assert_eq!(fs::read(f.graph.join("foo.md")).unwrap(), b"edited");
    assert_eq!(spelled(&f.graph, "foo.md"), ["foo.md"]);
    assert!(trash_holds(&f, b"edited"));
}
fn twin_events(f: &Fixture) -> Vec<String> {
    f.host
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Twin { existing, .. } => Some(existing.clone()),
            _ => None,
        })
        .collect()
}

/// STEP3 §3.2 and Q9 on a real directory: an alternate-extension file
/// present before the rename fails the creating save and writes nothing;
/// one that appears after the Check phase is a notice beside Published, and
/// both files stay.
#[test]
fn a_real_alternate_extension_twin_fails_or_annotates_a_creating_save() {
    let mut f = Fixture::new();
    fs::write(f.graph.join("c.org"), b"* org").unwrap();
    f.edit("c.md", "created");
    assert_eq!(f.save("c.md"), Outcome::Failed);
    assert_eq!(twin_events(&f), vec!["c.org".to_string()]);
    assert!(!f.graph.join("c.md").exists());
    assert_eq!(fs::read(f.graph.join("c.org")).unwrap(), b"* org");
    assert!(f.host.pages["c.md"].risk);
    assert_eq!(f.host.pages["c.md"].buf, text("created"));
    assert_eq!(f.host.begin_draft("c.md"), Disposition::Pending);
    f.drain();
    let recovered = drafts::scan(f.host.fs.draft_files(false));
    assert_eq!(recovered.logical["c.md"].bytes, text("created"));

    let mut f = Fixture::new();
    f.edit("c.md", "created");
    // The twin arrives after the creation guard: during the publication's
    // own read, right after the rename (no step boundary comes earlier).
    let twin = f.graph.join("c.org");
    tine_store::test_host_probes::set_read_parse_bytes_hook(Some(Box::new(move || {
        fs::write(&twin, b"* org").unwrap()
    })));
    assert_eq!(f.host.start_save("c.md"), Disposition::Pending);
    while f.host.job.is_some() {
        f.host.advance_save();
    }
    assert!(f.host.events.iter().any(|event| matches!(
        event,
        Event::SaveOutcome {
            outcome: Outcome::Published,
            ..
        }
    )));
    assert_eq!(twin_events(&f), vec!["c.org".to_string()]);
    assert_eq!(fs::read(f.graph.join("c.md")).unwrap(), b"created");
    assert_eq!(fs::read(f.graph.join("c.org")).unwrap(), b"* org");
    assert_eq!(f.host.pages["c.md"].buf, text("created"));
}

/// A-R5: the reverse spelling map answers exactly the keys whose current
/// spelling differs from the key. Returning to its own spelling clears a
/// key's entry, and a key leaving a spelling another key has since taken
/// never erases that key's claim.
#[test]
fn the_reverse_spelling_map_follows_respell_and_return() {
    let mut f = Fixture::new();
    let fs = &mut f.host.fs;
    fs.spell("a.md", "a.md");
    assert_eq!(fs.respelled("a.md").as_deref(), None);
    fs.spell("a.md", "A.md");
    assert_eq!(
        (
            fs.respelled("A.md").as_deref(),
            fs.spelling("a.md").as_str()
        ),
        (Some("a.md"), "A.md")
    );
    fs.spell("a.md", "a.md");
    assert_eq!(
        (
            fs.respelled("A.md").as_deref(),
            fs.spelling("a.md").as_str()
        ),
        (None, "a.md")
    );
    fs.spell("a.md", "X.md");
    fs.spell("b.md", "X.md");
    fs.spell("a.md", "a.md");
    assert_eq!(fs.respelled("X.md").as_deref(), Some("b.md"));
    fs.spell("b.md", "b.md");
    assert_eq!(fs.respelled("X.md").as_deref(), None);
}

/// Every file directly in the drafts directory, with its bytes.
fn draft_dir(f: &Fixture) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(f.app.join("drafts-v2/test-graph"))
        .unwrap()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().unwrap().is_file())
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, fs::read(entry.path()).unwrap())
        })
        .collect()
}

/// Durable page vehicles for a.md, one per (wseq, bytes).
fn vehicles(f: &mut Fixture, records: &[(u64, &str)]) {
    for &(seq, bytes) in records {
        let mut vehicle = Vehicle::write(drafts::page_name("a.md"), &[record(seq, bytes)]);
        for _ in 0..3 {
            vehicle.advance(&mut f.host.fs);
        }
        assert_eq!(vehicle.stage, Stage::Present);
    }
}

/// A process restart whose launch must open the graph whatever draft I/O
/// does (plan v3 §4, B-Q1).
fn start_over(f: &mut Fixture, faults: &[(Phase, io::ErrorKind)]) {
    f.host.stop();
    f.host.fs = ProductionIo::attach(&f.graph, &f.app, "test-graph", &f.trash);
    for &(phase, kind) in faults {
        f.host.fs.faults.entry(phase).or_default().push_back(kind);
    }
    assert!(matches!(
        f.host.launch(),
        Disposition::Applied | Disposition::Pending
    ));
    assert!(f.host.alive, "B-Q1: the host always starts");
    f.drain();
}

/// A dirty page put at risk and its draft attempted: the draft error
/// events it caused.
fn attempt_draft(f: &mut Fixture, page: &str, bytes: &str) -> usize {
    f.edit(page, bytes);
    f.host.switch_request();
    let start = f.host.events.len();
    if f.host.begin_draft(page) == Disposition::Pending {
        f.drain();
    }
    f.host.switch_abort();
    f.host.events[start..]
        .iter()
        .filter(|event| matches!(event, Event::DraftError { .. }))
        .count()
}

/// B-Q1 creation stage (M1): a drafts directory that cannot be created
/// leaves draft I/O down. The graph opens and saves; no draft effect
/// touches the filesystem; Retry brings draft I/O up once it can.
#[test]
fn b_q1_a_drafts_directory_that_cannot_be_created_opens_the_graph_without_drafts() {
    let mut f = Fixture::new();
    let dir = f.app.join("drafts-v2/test-graph");
    fs::remove_dir_all(&dir).unwrap();
    fs::write(&dir, b"in the way").unwrap();
    start_over(&mut f, &[]);
    let status = f.host.fs.draft_status();
    assert!(status.unavailable.is_some(), "{status:?}");
    assert_eq!(attempt_draft(&mut f, "a.md", "mine"), 1);
    assert_eq!(f.save("a.md"), Outcome::Published, "saves proceed");
    assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"mine");
    assert_eq!(fs::read(&dir).unwrap(), b"in the way");
    assert!(f.host.drafts_retry().is_err());
    fs::remove_file(&dir).unwrap();
    assert_eq!(f.host.drafts_retry(), Ok(Disposition::Applied));
    assert_eq!(f.host.fs.draft_status(), DraftStatus::default());
    assert_eq!(attempt_draft(&mut f, "b.md", "drafted"), 0);
    assert_eq!(draft_dir(&f).len(), 1, "draft I/O is up again");
}

/// B-Q1 enumeration stage (M1): an unlistable drafts directory recovers
/// nothing and reads no vehicle; every vehicle in it keeps its bytes, and
/// the next launch that can list them recovers them. Recovery into a
/// running host is not specified, so a Retry that finds vehicles leaves
/// them to that launch.
#[cfg(unix)]
#[test]
fn b_q1_an_unlistable_drafts_directory_touches_no_vehicle_until_a_launch_lists_it() {
    use std::os::unix::fs::PermissionsExt;
    let mut f = Fixture::new();
    vehicles(&mut f, &[(1, "older"), (2, "newest")]);
    let before = draft_dir(&f);
    let dir = f.app.join("drafts-v2/test-graph");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o300)).unwrap();
    start_over(&mut f, &[]);
    assert!(f.host.fs.draft_status().unavailable.is_some());
    assert!(!f.host.pages.contains_key("a.md"), "nothing recovered");
    assert_eq!(attempt_draft(&mut f, "b.md", "mine"), 1);
    assert_eq!(f.save("b.md"), Outcome::Published);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(draft_dir(&f), before, "no vehicle touched");
    let retry = f.host.drafts_retry().unwrap_err();
    assert!(
        retry.contains("2 draft file(s)") && retry.contains("when Tine restarts"),
        "{retry}"
    );
    assert_eq!(draft_dir(&f), before, "a Retry touches none either");
    start_over(&mut f, &[]);
    assert_eq!(f.host.fs.draft_status(), DraftStatus::default());
    assert_eq!(
        f.host.pages["a.md"].buf.as_deref(),
        Some(b"newest".as_slice())
    );
}

/// B-Q1 quarantine stage: a vehicle that cannot be quarantined stays in
/// place, is never touched, and is named; the graph opens and recovers the
/// rest. Retry quarantines it.
#[test]
fn b_q1_a_failed_quarantine_leaves_the_vehicle_and_recovers_the_rest() {
    let mut f = Fixture::new();
    vehicles(&mut f, &[(1, "newest")]);
    let dir = f.app.join("drafts-v2/test-graph");
    let corrupt = b"unrecoverable bytes";
    fs::write(dir.join("p-broken.draft"), corrupt).unwrap();
    tine_files::no_replace::MOVE_ERRORS
        .with(|errors| *errors.borrow_mut() = [io::ErrorKind::PermissionDenied].into());
    start_over(&mut f, &[]);
    assert_eq!(
        f.host.pages["a.md"].buf.as_deref(),
        Some(b"newest".as_slice())
    );
    let status = f.host.fs.draft_status();
    assert_eq!(status.unavailable, None);
    assert_eq!(status.unreadable, ["p-broken.draft"]);
    assert_eq!(fs::read(dir.join("p-broken.draft")).unwrap(), corrupt);
    assert!(f.host.fs.draft_unlink("p-broken.draft").is_err());
    assert!(dir.join("p-broken.draft").exists(), "untouchable");
    assert_eq!(f.host.drafts_retry(), Ok(Disposition::Applied));
    assert_eq!(f.host.fs.draft_status(), DraftStatus::default());
    assert!(!dir.join("p-broken.draft").exists());
    let kept: Vec<_> = fs::read_dir(dir.join("unreadable")).unwrap().collect();
    assert_eq!(fs::read(kept[0].as_ref().unwrap().path()).unwrap(), corrupt);
}

/// B-Q1 sync stage (M2): launch could not make the recovered census
/// durable. The recovered buffer stays held, typed and at risk; no vehicle
/// is retired or rewritten while draft I/O is down, and the census claims
/// no durability. Retry (S3) re-probes in place: newer live input is never
/// replaced, and the cleanup launch skipped runs.
#[test]
fn b_q1_m2_an_unsynced_census_retires_nothing_until_retry_keeps_newer_input() {
    let mut f = Fixture::new();
    vehicles(&mut f, &[(1, "older"), (2, "newest")]);
    let before = draft_dir(&f);
    start_over(&mut f, &[(Phase::DraftSync, io::ErrorKind::Other)]);
    let page = &f.host.pages["a.md"];
    assert_eq!(page.buf.as_deref(), Some(b"newest".as_slice()));
    assert!(page.typed && page.risk && !page.conflict);
    assert!(f.host.fs.draft_status().unavailable.is_some());
    assert!(
        f.host.fs.draft_files(true).is_empty(),
        "M2: no durability claimed"
    );
    assert!(f.host.worker.is_none(), "M2: no retirement before a sync");
    assert_eq!(attempt_draft(&mut f, "a.md", "newer"), 1);
    assert_eq!(draft_dir(&f), before, "nothing retired or rewritten");
    assert_eq!(f.host.begin_draft("a.md"), Disposition::Pending);
    assert_eq!(
        f.host.drafts_retry(),
        Ok(Disposition::Waiting),
        "a Retry waits for the draft effect in flight"
    );
    assert_eq!(draft_dir(&f), before);
    f.drain();
    f.host
        .fs
        .faults
        .insert(Phase::DraftSync, [io::ErrorKind::Other].into());
    assert!(f.host.drafts_retry().is_err());
    assert_eq!(draft_dir(&f), before);
    assert_eq!(f.host.drafts_retry(), Ok(Disposition::Pending));
    f.drain();
    assert_eq!(f.host.fs.draft_status(), DraftStatus::default());
    assert_eq!(
        f.host.pages["a.md"].buf.as_deref(),
        Some(b"newer".as_slice())
    );
    assert_eq!(draft_dir(&f).len(), 1, "the superseded vehicle retired");
    assert_eq!(attempt_draft(&mut f, "a.md", "newest typed"), 0);
    let logical = f.host.logical_drafts();
    assert_eq!(
        logical["a.md"].bytes.as_deref(),
        Some(b"newest typed".as_slice())
    );
    assert_eq!(f.save("a.md"), Outcome::Published);
    assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"newest typed");
}

/// REVIEW-3b-P1 R2: a recovered page published while launch could not sync
/// the draft census. Its vehicle is known on disk and still unsynced:
/// cleanup debt, not recovery evidence. No switch may finish over it until
/// a Retry (S3) syncs the census, which then retires the vehicle.
#[test]
fn review_p1_m2_published_page_cannot_finish_with_known_unsynced_vehicle() {
    let mut f = Fixture::new();
    vehicles(&mut f, &[(1, "recovered")]);
    let before = draft_dir(&f);
    start_over(&mut f, &[(Phase::DraftSync, io::ErrorKind::Other)]);
    assert_eq!(
        f.host.pages["a.md"].buf.as_deref(),
        Some(b"recovered".as_slice())
    );
    assert_eq!(f.save("a.md"), Outcome::Published);
    assert!(f.host.pages["a.md"].clean());
    assert!(f.host.fs.draft_status().unavailable.is_some());
    assert_eq!(draft_dir(&f), before, "the vehicle survives byte-identical");
    let last = f.host.last_admitted;
    assert_eq!(f.host.switch_ready(last), Disposition::Applied);
    assert!(
        !f.host.can_switch(),
        "R2: the known vehicle is cleanup debt"
    );
    f.host.switch_abort();
    // Draft I/O repaired: Retry syncs the census and retires the copy.
    assert!(f.host.drafts_retry().is_ok());
    f.drain();
    assert_eq!(f.host.fs.draft_status(), DraftStatus::default());
    // The clean page's draft retires as progress schedules it (its logical
    // draft exists, the page is not at risk).
    assert_eq!(f.host.begin_draft("a.md"), Disposition::Pending);
    f.drain();
    assert!(
        draft_dir(&f).is_empty(),
        "the published page's copy retired"
    );
    let last = f.host.last_admitted;
    assert_eq!(f.host.switch_ready(last), Disposition::Applied);
    assert!(f.host.can_switch());
}

/// R2: an operation vehicle names several pages, and each is debt until
/// the census syncs, whichever of them was saved; after Retry the vehicle
/// retires whole.
#[test]
fn review_p1_m2_an_operation_vehicle_keeps_each_page_it_names_as_debt() {
    let mut f = Fixture::new();
    let mut b = record(2, "b recovered");
    b.page = "b.md".into();
    b.base = Base::Known(Some(Arc::from(b"B".as_slice())));
    let mut vehicle = Vehicle::write(drafts::op_name(), &[record(1, "a recovered"), b]);
    for _ in 0..3 {
        vehicle.advance(&mut f.host.fs);
    }
    assert_eq!(vehicle.stage, Stage::Present);
    start_over(&mut f, &[(Phase::DraftSync, io::ErrorKind::Other)]);
    for page in ["a.md", "b.md"] {
        assert_eq!(f.save(page), Outcome::Published);
        assert!(f.host.pages[page].clean());
    }
    let last = f.host.last_admitted;
    assert_eq!(f.host.switch_ready(last), Disposition::Applied);
    assert!(!f.host.can_switch(), "R2: the operation vehicle is debt");
    f.host.switch_abort();
    assert!(f.host.drafts_retry().is_ok());
    f.drain();
    assert_eq!(f.host.begin_draft_retiring("a.md"), Disposition::Pending);
    f.drain();
    assert!(draft_dir(&f).is_empty(), "the record left whole");
    let last = f.host.last_admitted;
    assert_eq!(f.host.switch_ready(last), Disposition::Applied);
    assert!(f.host.can_switch());
}

/// G1 timing probe, not a gate: the wall time of each step of a page deletion
/// on this platform's filesystem, next to a plain save of the same page. Run on
/// hosted Windows (`ci.yml` scope `windows`) to see whether the custody
/// marker's file flush is a material part of a deletion there (RO3 (b) is
/// decided by it, Martin 2026-10-11).
#[test]
#[ignore = "timing probe: cargo test -p tine-store --lib probe_deletion_step_timing -- --ignored --nocapture"]
fn probe_deletion_step_timing() {
    use std::collections::BTreeMap;
    use std::time::{Duration, Instant};
    const PAGES: usize = 30;
    let mut f = Fixture::new();
    let keys: Vec<String> = (0..PAGES).map(|i| format!("p{i:02}.md")).collect();
    for key in &keys {
        fs::write(f.graph.join(key), b"- seed\n").unwrap();
    }
    let locks = keys
        .iter()
        .map(|key| (key.clone(), Arc::new(Mutex::new(()))))
        .collect();
    let io = ProductionIo::attach(&f.graph, &f.app, "test-graph", &f.trash);
    f.host = Host::new(io, locks);
    let mut steps: BTreeMap<String, Vec<Duration>> = BTreeMap::new();
    let mut time = |label: &str, start: Instant| {
        steps.entry(label.into()).or_default().push(start.elapsed());
    };
    for key in &keys {
        f.edit(key, "- saved by Tine\n");
        let start = Instant::now();
        f.drain();
        time("save: draft", start);
        let start = Instant::now();
        assert_eq!(f.save(key), Outcome::Published);
        time("save: total", start);

        let deletion = Instant::now();
        assert_eq!(f.host.delete(key), Disposition::Pending);
        let start = Instant::now();
        f.drain();
        time("delete: draft", start);
        assert_eq!(f.host.start_save(key), Disposition::Pending);
        while let Some(job) = f.host.job.as_ref() {
            let label = format!("delete: {:?}", job.phase);
            let start = Instant::now();
            f.host.advance_save();
            time(&label, start);
        }
        let start = Instant::now();
        f.drain();
        time("delete: draft retire", start);
        time("delete: total", deletion);
        assert!(!f.graph.join(key).exists());
    }
    eprintln!("G1 deletion timing, {PAGES} pages, median / max in ms:");
    for (label, mut times) in steps {
        times.sort();
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        eprintln!(
            "  {label:<24} {:>8.3} / {:>8.3}  (n={})",
            ms(times[times.len() / 2]),
            ms(*times.last().unwrap()),
            times.len()
        );
    }
}

/// GH #685: the drafts listing syncs only the chain Tine owns. An OS-owned
/// ancestor above app data that is traversable but unreadable (Android's
/// `/data/user/0`) must not switch crash recovery off.
#[cfg(unix)]
#[test]
fn gh685_unreadable_os_ancestor_keeps_drafts_on() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let os_owned = root.path().join("data");
    let app = os_owned.join("page.tine.beta");
    let graph = root.path().join("graph");
    let trash = graph.join("logseq/.recycle");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&trash).unwrap();
    fs::set_permissions(&os_owned, fs::Permissions::from_mode(0o311)).unwrap();
    let unreadable = fs::read_dir(&os_owned).is_err();
    let io = ProductionIo::attach(&graph, &app, "g", &trash);
    let status = io.draft_status();
    fs::set_permissions(&os_owned, fs::Permissions::from_mode(0o755)).unwrap();
    if !unreadable {
        // Running as root: the ancestor stays readable, nothing to prove.
        return;
    }
    assert_eq!(
        status.unavailable, None,
        "GH #685: crash recovery must stay on"
    );
    assert!(app.join("drafts-v2/g").is_dir());
}

/// Backdate every trash ancestor's modification time past `SETTLED`, each to
/// a distinct time so a later entry change always moves it.
#[cfg(all(feature = "test-faults", unix))] // the witness is Unix-only; Windows cannot open a directory as a file
fn settle(f: &Fixture) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static AGE: AtomicU64 = AtomicU64::new(3_600);
    for dir in chain(f).iter().skip(1) {
        let age = AGE.fetch_add(1, Ordering::Relaxed);
        let time = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
        fs::File::open(dir).unwrap().set_modified(time).unwrap();
    }
}

/// GH3 step 2 (Martin 2026-10-11 "redundant post-move ancestor syncs"): once a
/// deletion has synced every trash ancestor durably in this incarnation, later
/// deletions sync only the trash directory. A failed chain sync, a recreated
/// chain directory and a relaunch each sync the whole chain again.
#[cfg(all(feature = "test-faults", unix))]
#[test]
fn trash_ancestors_are_synced_once_per_incarnation() {
    use tine_files::directory_durability::{take_synced_directories, SYNC_ERROR};
    let f = &mut Fixture::new();
    for name in ["p1", "p2", "p3", "p4", "p5"] {
        fs::write(f.trash.join(name), name).unwrap();
    }
    let whole = chain(f);
    assert_eq!(whole.len(), 3, "{whole:?}");
    // A sync the filesystem does not offer witnesses nothing either.
    settle(f);
    take_synced_directories();
    SYNC_ERROR.with(|error| error.set(Some(io::ErrorKind::InvalidInput)));
    assert_eq!(
        f.host.fs.trash_sync("a.md", ".recycle/p1"),
        Ok(Witness::Unsupported)
    );
    assert_eq!(take_synced_directories(), whole);
    assert_eq!(
        f.host.fs.trash_sync("a.md", ".recycle/p1"),
        Ok(Witness::Durable)
    );
    assert_eq!(
        take_synced_directories(),
        whole,
        "Unsupported recorded a witness"
    );
    // Start over with fresh times.
    fs::File::open(&whole[1])
        .unwrap()
        .set_modified(std::time::SystemTime::now())
        .unwrap();
    // Fresh modification times witness nothing (a same-tick change is invisible).
    take_synced_directories();
    assert_eq!(
        f.host.fs.trash_sync("a.md", ".recycle/p1"),
        Ok(Witness::Durable)
    );
    assert_eq!(take_synced_directories(), whole);
    assert_eq!(
        f.host.fs.trash_sync("a.md", ".recycle/p1"),
        Ok(Witness::Durable)
    );
    assert_eq!(take_synced_directories(), whole);
    settle(f);
    // A failed ancestor sync witnesses nothing.
    take_synced_directories();
    SYNC_ERROR.with(|error| error.set(Some(io::ErrorKind::Other)));
    assert!(f.host.fs.trash_sync("a.md", ".recycle/p1").is_err());
    take_synced_directories();
    assert_eq!(
        f.host.fs.trash_sync("a.md", ".recycle/p1"),
        Ok(Witness::Durable)
    );
    assert_eq!(take_synced_directories(), whole);
    assert_eq!(
        f.host.fs.trash_sync("b.md", ".recycle/p2"),
        Ok(Witness::Durable)
    );
    assert_eq!(take_synced_directories(), vec![f.trash.clone()]);
    // A tool that sets an ancestor's time back (`rsync -a`, `cp -a`) moves its
    // status-change time (on the kernel's coarse clock: wait out one tick so
    // the restore does not share the last change's).
    std::thread::sleep(std::time::Duration::from_millis(20));
    let parent = fs::File::open(&whole[1]).unwrap();
    parent
        .set_modified(parent.metadata().unwrap().modified().unwrap())
        .unwrap();
    assert_eq!(
        f.host.fs.trash_sync("b.md", ".recycle/p2"),
        Ok(Witness::Durable)
    );
    assert_eq!(take_synced_directories(), whole);
    assert_eq!(
        f.host.fs.trash_sync("b.md", ".recycle/p2"),
        Ok(Witness::Durable)
    );
    assert_eq!(take_synced_directories(), vec![f.trash.clone()]);
    // Another program recreates the trash directory: a new entry to make durable.
    fs::remove_dir_all(&f.trash).unwrap();
    fs::create_dir(&f.trash).unwrap();
    fs::write(f.trash.join("p3"), "p3").unwrap();
    settle(f); // even with every time settled, the parent's time moved
    assert_eq!(
        f.host.fs.trash_sync("a.md", ".recycle/p3"),
        Ok(Witness::Durable)
    );
    assert_eq!(take_synced_directories(), chain(f));
    assert_eq!(
        f.host.fs.trash_sync("a.md", ".recycle/p3"),
        Ok(Witness::Durable)
    );
    assert_eq!(take_synced_directories(), vec![f.trash.clone()]);
    // A new incarnation trusts no earlier witness.
    relaunch(f);
    fs::write(f.trash.join("p4"), "p4").unwrap();
    take_synced_directories();
    assert_eq!(
        f.host.fs.trash_sync("a.md", ".recycle/p4"),
        Ok(Witness::Durable)
    );
    assert_eq!(take_synced_directories(), chain(f));
}

/// D-20261021-GQ3: with marker files off (the Windows setting) a deletion
/// writes and unlinks no custody marker, and still publishes with the payload
/// in the trash.
#[test]
fn without_marker_files_a_deletion_leaves_no_custody_file() {
    let mut f = Fixture::new();
    f.host.fs.marker_files = false;
    f.send("a.md", RequestKind::Open);
    assert_eq!(f.host.delete("a.md"), Disposition::Pending);
    f.drain();
    reset_syncs();
    assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
    f.host.advance_save(); // guard
    f.host.advance_save(); // marker (named, not written)
    assert_eq!(markers(&mut f), 0);
    f.host.advance_save(); // move
    assert!(!f.graph.join("a.md").exists());
    assert_eq!(markers(&mut f), 0);
    while f.host.job.is_some() {
        f.host.advance_save();
    }
    assert_eq!(syncs(), 0, "no marker temp fsync");
    assert_eq!(markers(&mut f), 0);
    assert!(f.host.fs.unwritten.is_empty(), "retired");
    assert!(trash_holds(&f, b"A"));
}

/// Another program's save landing inside the publication, after its
/// comparison and before the exchange (develop overwrote it, and the page
/// was clean): the save publishes, the page holds Tine's text and stays
/// clean, and the other program's text is a conflict copy beside it.
#[cfg(unix)]
#[test]
fn a_write_inside_the_publication_after_its_comparison_is_kept_as_a_copy() {
    let mut f = Fixture::new();
    f.edit("a.md", "typed in Tine");
    let page = f.graph.join("a.md");
    tine_files::atomic_file::on_step(&page, "exchange", {
        let page = page.clone();
        move || fs::write(&page, b"another program")
    });
    assert_eq!(f.save("a.md"), Outcome::Published);
    assert_eq!(fs::read(&page).unwrap(), b"typed in Tine");
    assert!(!f.host.pages["a.md"].conflict);
    let copies: Vec<_> = fs::read_dir(&f.graph)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_str().unwrap().contains("a (Tine conflicted copy "))
        .collect();
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert_eq!(fs::read(&copies[0]).unwrap(), b"another program");
}

/// A failure after the exchange is still a published save: the host records
/// it, and the displaced file waits under its hidden name for launch.
#[cfg(unix)]
#[test]
fn a_failure_after_the_exchange_is_a_published_save() {
    let mut f = Fixture::new();
    f.edit("a.md", "typed in Tine");
    let page = f.graph.join("a.md");
    tine_files::atomic_file::on_step(&page, "inspect", || Err(io::Error::other("injected")));
    assert_eq!(f.save("a.md"), Outcome::Published);
    assert!(f.host.pages["a.md"].clean());
    assert_eq!(fs::read(&page).unwrap(), b"typed in Tine");
    let hidden: Vec<_> = fs::read_dir(&f.graph)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".displaced.tmp"))
        .collect();
    assert_eq!(hidden.len(), 1, "{hidden:?}");
    assert_eq!(fs::read(f.graph.join(&hidden[0])).unwrap(), b"A");
}

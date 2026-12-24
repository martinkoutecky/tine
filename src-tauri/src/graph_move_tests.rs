use super::*;
use serde_json::json;
use std::cell::Cell;
use std::sync::{mpsc, Arc};
use std::time::Duration;
use tine_names::PageId;
use tine_pagehost::PageHost;
use tine_store::{EditKind, Store};

thread_local! {
    pub(super) static KILL_AT: Cell<Option<&'static str>> = const { Cell::new(None) };
    /// Another app writes this file at this step.
    pub(super) static WRITE_AT: std::cell::RefCell<Option<(&'static str, PathBuf)>> =
        const { std::cell::RefCell::new(None) };
    /// The settings write that makes the copy the graph happens, then fails.
    pub(super) static REPORT_ERROR: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn at_step(name: &str) {
    KILL_AT.with(|at| assert_ne!(at.get(), Some(name), "killed"));
    if let Some((_, path)) = WRITE_AT.with(|at| at.borrow_mut().take_if(|at| at.0 == name)) {
        fs::write(path, "- late\n").unwrap();
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    /// The graph, inside the app data as on Android.
    root: PathBuf,
    data: PathBuf,
    shared: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let (data, shared) = (base.join("app"), base.join("Documents"));
        let root = data.join("notes");
        for folder in ["pages", "journals", "assets/empty", ".git/objects/ab"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::create_dir(&shared).unwrap();
        for (path, bytes) in [
            ("pages/a.md", &b"- one\n"[..]),
            ("pages/Zażółć ___ 日本.md", b"- crlf\r\n- kept\r\n"),
            ("journals/2026_12_23.org", b"* no newline at the end"),
            ("assets/pixel.png", &[0, 159, 146, 150, 255, 0]),
            ("assets/none.bin", b""),
            (".git/objects/ab/cd", b"object"),
            (".git/HEAD", b"ref: refs/heads/main\n"),
        ] {
            fs::write(root.join(path), bytes).unwrap();
        }
        let old = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
        File::options()
            .write(true)
            .open(root.join("assets/pixel.png"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        let fixture = Self {
            _dir: dir,
            root,
            data,
            shared,
        };
        fixture.seed_device_state();
        fixture
    }

    fn settings(&self) -> serde_json::Value {
        crate::settings::read_settings_value_at(&self.settings_path()).unwrap()
    }

    fn settings_path(&self) -> PathBuf {
        crate::settings::settings_path_in(&self.data)
    }

    fn seed_device_state(&self) {
        let root = self.root.display().to_string();
        crate::settings::update_settings_at(&self.settings_path(), |json| {
            json["last_graph_path"] = json!(root);
            json["known_graphs"] = json!([{ "path": root, "name": "notes" }]);
            json[format!("css_draft_graph_v1:{root}")] = json!("unsaved css");
            json["git_autocommit"] =
                json!({ root.as_str(): { "policy": "commit", "interval_minutes": 7 } });
        })
        .unwrap();
        for path in self.device_files(&self.root) {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"kept").unwrap();
        }
    }

    /// One file of each kind of device state kept by graph root.
    fn device_files(&self, root: &Path) -> [PathBuf; 5] {
        let id = crate::settings::host_graph_id(root);
        let backups = crate::backup::root_backup_id(root);
        [
            self.data.join(format!("backups/{backups}.zips/one.zip")),
            self.data.join(format!("sessions/{id}.json")),
            self.data.join(format!("sessions/{id}-notices.json")),
            self.data.join(format!("seen-git/{id}.json")),
            self.data.join(format!("drafts-v2/{id}/unreadable/damaged")),
        ]
    }

    fn slot(&self) -> GraphSlot {
        let store = Arc::new(Store::open(&self.root, Default::default()).unwrap().0);
        store.whole_graph().unwrap();
        let mut slot = GraphSlot::new(store, self.root.clone());
        let host = crate::graph::launch_host(
            &slot.store,
            &self.data,
            &self.root,
            tine_pagehost::DraftOwnership::Owned,
            |_| {},
        )
        .unwrap();
        *slot.host.get_mut().unwrap() = PageHostSlot::Running(host);
        slot
    }

    fn target(&self) -> PathBuf {
        self.shared.join("notes")
    }

    /// The settings and every kind of device state name `root`'s graph.
    fn assert_is_the_graph(&self, root: &Path) {
        let json = self.settings();
        let root_text = root.display().to_string();
        assert_eq!(json["last_graph_path"], json!(root_text));
        assert_eq!(json["known_graphs"][0]["path"], json!(root_text));
        let css_draft = format!("css_draft_graph_v1:{root_text}");
        assert_eq!(json[css_draft], json!("unsaved css"));
        let git = tine_owner::git_autocommit::settings_from_json(&json, root);
        assert_eq!(git.interval, Duration::from_secs(7 * 60));
        assert!(git.policy.commits());
        for path in self.device_files(root) {
            assert_eq!(fs::read(&path).unwrap(), b"kept", "{}", path.display());
        }
    }
}

fn files(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let entries = census(root).unwrap().into_iter();
    entries
        .map(|(path, file)| {
            let bytes = file.map(|_| fs::read(root.join(&path)).unwrap());
            (path, bytes)
        })
        .collect()
}

/// Type `body` into page a as a window does, and answer the id it consumed.
fn type_into_page_a(slot: &GraphSlot, body: &str, before_submit: impl FnOnce()) -> u64 {
    let host = slot.host.read().unwrap();
    let host: &PageHost = host.running().unwrap();
    let (sender, mail) = mpsc::channel();
    host.retarget(move |mail| {
        let _ = sender.send(serde_json::to_value(mail).unwrap());
    });
    let answered = |id: u64| loop {
        let mail = mail.recv_timeout(Duration::from_secs(20)).unwrap();
        if mail["answer"]["id"].as_u64() == Some(id) {
            return mail;
        }
    };
    let reloaded = serde_json::to_value(host.window_reloaded()).unwrap();
    let (session, id) = (
        reloaded["session"].as_u64().unwrap(),
        reloaded["nextId"].as_u64().unwrap(),
    );
    let page = PageId::from("pages/a.md");
    let opened = serde_json::to_value(host.open(session, id, &page, "a").unwrap()).unwrap();
    let version = answered(id)["page"]["version"].as_u64().unwrap();
    before_submit();
    let key = opened["key"].as_str().unwrap();
    let dto = slot.store.page_of(&page, body.as_bytes()).unwrap().doc;
    let kinds = [EditKind::SaveBlock];
    host.submit(session, id + 1, key, &dto, version, None, &kinds)
        .unwrap();
    answered(id + 1);
    id + 1
}

fn open(root: &Path) -> Result<Store, String> {
    Store::open(root, Default::default())
        .map(|opened| opened.0)
        .map_err(|error| error.to_string())
}

#[test]
fn every_file_unsaved_text_and_device_state_is_in_the_new_folder_and_the_old_one_waits() {
    let f = Fixture::new();
    let slot = f.slot();
    let consumed = type_into_page_a(&slot, "- typed\n", || {});
    let mut seen = None;
    let store = move_open_graph(&f.data, &slot, consumed, &f.shared, |root| {
        seen = Some(root.to_path_buf());
        f.assert_is_the_graph(root);
        open(root)
    })
    .unwrap();
    assert_eq!(seen, Some(f.target()));
    assert!(store.whole_graph().is_ok());
    let old = files(&f.root);
    assert_eq!(
        old[Path::new("pages/a.md")].as_deref(),
        Some(&b"- typed\n"[..])
    );
    assert_eq!(old[Path::new("assets/empty")], None);
    assert_eq!(files(&f.target()), old);
    let modified = |root: &Path| {
        let meta = fs::metadata(root.join("assets/pixel.png")).unwrap();
        meta.modified().unwrap()
    };
    assert_eq!(modified(&f.target()), modified(&f.root));
    assert_eq!(
        fs::read_dir(&f.shared).unwrap().count(),
        1,
        "no staging left"
    );
    assert!(
        slot.host.read().unwrap().running().is_err(),
        "nothing writes the old folder any more"
    );
    assert_eq!(
        graph_home_at(&f.data, &f.target(), true),
        GraphHome {
            in_app_storage: false,
            removed_with_app: false,
            old_copy: Some(f.root.display().to_string()),
        }
    );
}

#[test]
fn the_old_folder_goes_only_when_asked_for_the_graph_that_replaced_it() {
    let f = Fixture::new();
    let slot = f.slot();
    let old = f.root.display().to_string();
    assert!(
        delete_old_copy(&f.data, &slot, &old).is_err(),
        "a graph that was not moved has no old copy"
    );
    assert!(f.root.is_dir());
    let store = move_open_graph(&f.data, &slot, 0, &f.shared, open).unwrap();
    let moved = GraphSlot::new(Arc::new(store), f.target());
    let kept = files(&f.target());
    // A button for another graph's old copy, pressed while this one is open.
    for other in [&f.shared, &f.target()] {
        let other = other.display().to_string();
        assert!(delete_old_copy(&f.data, &moved, &other).is_err(), "{other}");
    }
    assert!(f.root.is_dir());
    assert_eq!(delete_old_copy(&f.data, &moved, &old), Ok(true));
    assert!(!f.root.exists());
    assert_eq!(files(&f.target()), kept);
    assert_eq!(graph_home_at(&f.data, &f.target(), true).old_copy, None);
    assert!(delete_old_copy(&f.data, &moved, &old).is_err());
}

/// Another app wrote to the old folder after it was copied: nothing goes.
#[test]
fn an_old_folder_with_anything_new_in_it_is_kept() {
    let change: [(&str, fn(&Path)); 5] = [
        ("pages/a.md", |at| fs::write(at, "- two\n").unwrap()),
        ("pages/a.md", |at| fs::write(at, "- much longer\n").unwrap()),
        ("pages/new.md", |at| fs::write(at, "- new\n").unwrap()),
        ("pages/new", |at| fs::create_dir(at).unwrap()),
        ("assets/none.bin", |at| {
            fs::remove_file(at).unwrap();
            fs::create_dir(at).unwrap();
        }),
    ];
    for (path, change) in change {
        let f = Fixture::new();
        let store = move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
        let moved = GraphSlot::new(Arc::new(store), f.target());
        // Edits in the open graph are its own and do not matter here.
        fs::write(f.target().join("pages/a.md"), "- edited since\n").unwrap();
        let old = f.root.display().to_string();
        change(&f.root.join(path));
        let kept = files(&f.root);
        let named = delete_old_copy(&f.data, &moved, &old);
        assert_eq!(named, Ok(false), "{path}");
        assert_eq!(files(&f.root), kept, "{path}");
    }
}

/// A kill between any two steps of a deletion, and a file that arrives while the
/// folder is read: the folder is whole or gone, never in between.
#[test]
fn a_deletion_that_is_cut_short_is_finished_or_undone() {
    for (step, gone) in [
        ("the old folder was read", false),
        ("the old folder is set aside", false),
        ("the old folder may go", true),
    ] {
        let f = Fixture::new();
        let store = move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
        let moved = GraphSlot::new(Arc::new(store), f.target());
        let (old, before) = (f.root.display().to_string(), files(&f.root));
        KILL_AT.with(|at| at.set(Some(step)));
        let killed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            delete_old_copy(&f.data, &moved, &old)
        }));
        KILL_AT.with(|at| at.set(None));
        assert!(killed.is_err(), "{step}");
        resume(&f.data, &f.target());
        assert_eq!(f.root.exists(), !gone, "{step}");
        let hidden = fs::read_dir(&f.data).unwrap().filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().starts_with(".tine-moving")
        });
        assert_eq!(hidden.count(), 0, "{step}");
        if !gone {
            assert_eq!(files(&f.root), before, "{step}");
            assert_eq!(delete_old_copy(&f.data, &moved, &old), Ok(true));
        }
        assert_eq!(now_at(&f.data, &f.root), f.target());
    }
    let f = Fixture::new();
    let store = move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
    let moved = GraphSlot::new(Arc::new(store), f.target());
    let late = f.root.join("pages/late.md");
    WRITE_AT.with(|at| at.replace(Some(("the old folder was read", late.clone()))));
    let old = f.root.display().to_string();
    assert_eq!(delete_old_copy(&f.data, &moved, &old), Ok(false));
    assert_eq!(fs::read(late).unwrap(), b"- late\n");
    assert!(f.root.join("pages/a.md").is_file());
}

#[test]
fn another_graph_at_the_new_path_is_not_offered_the_old_notes_for_deletion() {
    let f = Fixture::new();
    move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
    fs::rename(f.target(), f.shared.join("elsewhere")).unwrap();
    // The same names and even the same bytes, as Tine's own new files have.
    for folder in ["pages", "journals"] {
        fs::create_dir_all(f.target().join(folder)).unwrap();
    }
    fs::write(f.target().join("pages/a.md"), "- one\n").unwrap();
    resume(&f.data, &f.target());
    assert_eq!(graph_home_at(&f.data, &f.target(), true).old_copy, None);
    let other = GraphSlot::new(Arc::new(open(&f.target()).unwrap()), f.target());
    let old = f.root.display().to_string();
    assert!(delete_old_copy(&f.data, &other, &old).is_err());
    assert!(f.root.join("pages/a.md").is_file());
}

/// What still names the graph by its old path finds it, also after the old copy
/// is gone and after a second move, until that path is a graph again.
#[test]
fn a_graph_named_by_its_old_path_is_found_where_it_is_now() {
    let f = Fixture::new();
    assert_eq!(now_at(&f.data, &f.root), f.root);
    let store = move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
    assert_eq!(now_at(&f.data, &f.root), f.target());
    let moved = GraphSlot::new(Arc::new(store), f.target());
    delete_old_copy(&f.data, &moved, &f.root.display().to_string()).unwrap();
    assert_eq!(now_at(&f.data, &f.root), f.target());
    let second = f.shared.join("notes 2");
    relocate(&f.data, &f.target(), &second).unwrap();
    assert_eq!(now_at(&f.data, &f.root), second);
    assert_eq!(
        places(&f.data, &second),
        [second.clone(), f.target(), f.root.clone()]
    );
    relocate(&f.data, &second, &f.root).unwrap();
    resume(&f.data, &f.root);
    assert_eq!(now_at(&f.data, &second), f.root);
    assert_eq!(now_at(&f.data, &f.root), f.root);
    assert_eq!(places(&f.data, &f.root).len(), 3);
}

/// A recording started before the move, stopped after it.
#[test]
fn a_capture_started_before_the_move_lands_in_the_moved_graph() {
    let f = Fixture::new();
    let store = move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
    let window = Arc::new(GraphSlot::new(Arc::new(store), f.target()));
    let known = vec![f.settings()["known_graphs"][0]["path"]
        .as_str()
        .unwrap()
        .to_owned()];
    let origin = now_at(&f.data, &f.root).display().to_string();
    let target =
        crate::capture_target::resolve(window.clone(), Some(&origin), |_| None, &known, |_| None);
    assert!(
        matches!(&target, Ok(crate::capture_target::CaptureTarget::Bound(slot)) if Arc::ptr_eq(slot, &window))
    );
}

/// The settings file is replaced and only then does the write report an error.
#[test]
fn a_settings_write_that_reports_an_error_after_it_happened_is_a_move() {
    let f = Fixture::new();
    REPORT_ERROR.with(|at| at.set(true));
    let moved = relocate(&f.data, &f.root, &f.target());
    REPORT_ERROR.with(|at| at.set(false));
    assert_eq!(moved, Ok(()));
    f.assert_is_the_graph(&f.target());
}

#[test]
fn the_old_folder_opened_after_a_killed_move_is_the_graph_again() {
    for step in ["the settings name the copy", "the device state followed"] {
        let f = Fixture::new();
        KILL_AT.with(|at| at.set(Some(step)));
        let killed = std::panic::catch_unwind(|| relocate(&f.data, &f.root, &f.target()));
        KILL_AT.with(|at| at.set(None));
        assert!(killed.is_err(), "{step}");
        // The new folder is not there at the next launch (a removed card).
        let away = f.shared.join("away");
        fs::rename(f.target(), &away).unwrap();
        resume(&f.data, &f.root);
        f.assert_is_the_graph(&f.root);
        fs::write(f.root.join("pages/a.md"), "- newer here\n").unwrap();
        fs::rename(&away, f.target()).unwrap();
        resume(&f.data, &f.target());
        let home = graph_home_at(&f.data, &f.target(), true);
        assert_eq!(home.old_copy, None, "{step}");
        f.assert_is_the_graph(&f.root);
    }
}

#[test]
fn a_folder_of_the_user_beside_the_target_is_never_touched() {
    let f = Fixture::new();
    let theirs = f.shared.join(".notes.tine-moving");
    fs::create_dir(&theirs).unwrap();
    fs::write(theirs.join("theirs.md"), "theirs").unwrap();
    KILL_AT.with(|at| at.set(Some("a file is copied")));
    let killed = std::panic::catch_unwind(|| relocate(&f.data, &f.root, &f.target()));
    KILL_AT.with(|at| at.set(None));
    assert!(killed.is_err());
    resume(&f.data, &f.root);
    move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
    assert_eq!(fs::read(theirs.join("theirs.md")).unwrap(), b"theirs");
    assert_eq!(fs::read_dir(&f.shared).unwrap().count(), 2);
}

#[test]
fn an_old_folder_opened_as_a_graph_again_is_no_longer_offered_for_deletion() {
    let f = Fixture::new();
    let store = move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
    resume(&f.data, &f.target());
    assert!(graph_home_at(&f.data, &f.target(), true).old_copy.is_some());
    resume(&f.data, &f.root);
    fs::write(f.root.join("pages/a.md"), "- newer here\n").unwrap();
    assert_eq!(graph_home_at(&f.data, &f.target(), true).old_copy, None);
    let moved = GraphSlot::new(Arc::new(store), f.target());
    let old = f.root.display().to_string();
    assert!(delete_old_copy(&f.data, &moved, &old).is_err());
    assert_eq!(
        fs::read(f.root.join("pages/a.md")).unwrap(),
        b"- newer here\n"
    );
}

#[test]
fn a_graph_is_told_to_be_erased_with_an_app_wherever_android_does_that() {
    let f = Fixture::new();
    let home = |root: &Path, android| {
        let home = graph_home_at(&f.data, root, android);
        (home.in_app_storage, home.removed_with_app)
    };
    assert_eq!(home(&f.root, true), (true, false));
    assert_eq!(home(&f.root, false), (false, false));
    assert_eq!(home(&f.target(), true), (false, false));
    for owned in ["data", "media", "obb"] {
        let root = format!("/storage/emulated/0/Android/{owned}/page.tine.app/notes");
        assert_eq!(home(Path::new(&root), true), (false, true), "{root}");
        assert_eq!(home(Path::new(&root), false), (false, false), "{root}");
    }
}

#[test]
fn a_page_changed_on_disk_refuses_the_move_by_name_and_keeps_the_text() {
    let f = Fixture::new();
    let slot = f.slot();
    let consumed = type_into_page_a(&slot, "- mine\n", || {
        fs::write(f.root.join("pages/a.md"), "- theirs\n").unwrap();
    });
    let refused = move_open_graph(&f.data, &slot, consumed, &f.shared, open).err();
    let pages = vec!["pages/a.md".to_owned()];
    assert_eq!(refused, Some((MoveRefusal::Unsaved { pages }, false)));
    assert_eq!(fs::read_dir(&f.shared).unwrap().count(), 0);
    assert!(slot.host.read().unwrap().running().is_ok());
    f.assert_is_the_graph(&f.root);
}

#[test]
fn a_refused_move_leaves_the_old_graph_running_and_the_target_as_it_was() {
    let f = Fixture::new();
    let slot = f.slot();
    let before = files(&f.root);
    let refusal = |parent: &Path| {
        let refused = move_open_graph(&f.data, &slot, 0, parent, open)
            .err()
            .unwrap();
        assert_eq!(files(&f.root), before);
        assert!(slot.host.read().unwrap().running().is_ok());
        f.assert_is_the_graph(&f.root);
        assert_eq!(graph_home_at(&f.data, &f.root, true).old_copy, None);
        refused.0
    };
    let occupied = |path: PathBuf| MoveRefusal::Occupied {
        path: path.display().to_string(),
    };
    assert_eq!(
        refusal(&f.root.join("pages")),
        occupied(f.root.join("pages/notes"))
    );
    fs::create_dir(f.target()).unwrap();
    fs::write(f.target().join("theirs.md"), "theirs").unwrap();
    assert_eq!(refusal(&f.shared), occupied(f.target()));
    assert_eq!(files(&f.target()).len(), 1);
    assert!(matches!(
        refusal(&f.shared.join("missing")),
        MoveRefusal::Failed { .. }
    ));
    assert_eq!(fs::read_dir(&f.shared).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn a_link_refuses_the_move_and_leaves_no_partial_copy() {
    let f = Fixture::new();
    std::os::unix::fs::symlink(&f.shared, f.root.join("assets/link")).unwrap();
    let slot = f.slot();
    let refused = move_open_graph(&f.data, &slot, 0, &f.shared, open).err();
    let path = "assets/link".to_owned();
    assert_eq!(refused, Some((MoveRefusal::NotAFile { path }, true)));
    assert_eq!(fs::read_dir(&f.shared).unwrap().count(), 0);
    assert!(records(&f.data).is_empty());
}

/// A full disk stops at any write; here the copy's folder cannot be written.
#[cfg(unix)]
#[test]
fn a_target_that_takes_no_files_leaves_the_old_graph() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let slot = f.slot();
    fs::set_permissions(&f.shared, fs::Permissions::from_mode(0o500)).unwrap();
    let writable = fs::write(f.shared.join("probe"), "").is_ok();
    let refused = move_open_graph(&f.data, &slot, 0, &f.shared, open).err();
    fs::set_permissions(&f.shared, fs::Permissions::from_mode(0o700)).unwrap();
    if writable {
        return; // run as root
    }
    assert!(matches!(refused, Some((MoveRefusal::Failed { .. }, true))));
    assert!(records(&f.data).is_empty());
    f.assert_is_the_graph(&f.root);
    let full = failed(&f.root, io::Error::from(io::ErrorKind::StorageFull));
    assert_eq!(full, MoveRefusal::DiskFull);
}

#[test]
fn a_copy_that_does_not_open_gives_everything_back_to_the_old_folder() {
    let f = Fixture::new();
    let slot = f.slot();
    let refused = move_open_graph(&f.data, &slot, 0, &f.shared, |_| {
        Err::<(), _>("no".to_owned())
    });
    let refusal = MoveRefusal::NotOpened {
        path: f.target().display().to_string(),
        error: "no".into(),
    };
    assert_eq!(refused, Err((refusal, true)));
    f.assert_is_the_graph(&f.root);
    assert!(records(&f.data).is_empty());
    assert!(slot.host.read().unwrap().running().is_ok());
}

/// Every gap between two durable steps. Whatever the settings name after the
/// kill opens, is whole and has its device state; the old folder is whole.
#[test]
fn a_kill_at_any_step_leaves_one_whole_graph_with_its_device_state() {
    for (step, moved) in [
        ("a file is copied", false),
        ("the copy is complete", false),
        ("the copy has its name", false),
        ("the settings name the copy", true),
        ("the device state followed", true),
    ] {
        let f = Fixture::new();
        let before = files(&f.root);
        KILL_AT.with(|at| at.set(Some(step)));
        let killed = std::panic::catch_unwind(|| relocate(&f.data, &f.root, &f.target()));
        KILL_AT.with(|at| at.set(None));
        assert!(killed.is_err(), "{step}");
        assert_eq!(files(&f.root), before, "{step}");
        let named = PathBuf::from(f.settings()["last_graph_path"].as_str().unwrap());
        assert_eq!(named, if moved { f.target() } else { f.root.clone() });
        resume(&f.data, &named);
        assert_eq!(files(&named), before, "{step}");
        open(&named).unwrap();
        f.assert_is_the_graph(&named);
        let left = usize::from(f.target().exists());
        assert_eq!(fs::read_dir(&f.shared).unwrap().count(), left, "{step}");
        let old = graph_home_at(&f.data, &named, true).old_copy;
        assert_eq!(old.is_some(), moved, "{step}");
    }
}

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
    /// Something else happens at this step.
    pub(super) static DO_AT: std::cell::RefCell<Option<(&'static str, Box<dyn FnOnce()>)>> =
        const { std::cell::RefCell::new(None) };
    /// The settings write that makes the copy the graph happens, then fails.
    pub(super) static REPORT_ERROR: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn at_step(name: &str) {
    KILL_AT.with(|at| assert_ne!(at.get(), Some(name), "killed"));
    if let Some((_, path)) = WRITE_AT.with(|at| at.borrow_mut().take_if(|at| at.0 == name)) {
        fs::write(path, "- late\n").unwrap();
    }
    if let Some((_, run)) = DO_AT.with(|at| at.borrow_mut().take_if(|at| at.0 == name)) {
        run();
    }
}

/// An opened graph has its id, and so has the other one the tests put at its place.
const ID: &str = "logseq/tine-graph-id";
const OTHER: &str = "0b0e5d0c-7a0c-4f6e-9d43-5a6f1f6f2b11\n";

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
        for folder in [
            "pages",
            "journals",
            "logseq",
            "assets/empty",
            ".git/objects/ab",
        ] {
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
            (ID, b"7c9e6679-7425-40de-944b-e07fc1f90ae7\n"),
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
        for path in self.device_files() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"kept").unwrap();
        }
    }

    /// The graph's key: its folder before any move.
    fn key(&self) -> GraphKey {
        crate::state::first_key(&self.root)
    }

    /// Whose folder `root` is, by the settings.
    fn key_at(&self, root: &Path) -> GraphKey {
        Folder::read(root).graph(&self.settings()).0
    }

    /// Where the settings say the graph is.
    fn now(&self) -> PathBuf {
        let settings = self.settings();
        let known = GraphKey::whose(&settings, &[], |key| *key == self.key());
        known.unwrap().1.called().into()
    }

    fn home(&self, root: &Path) -> GraphHome {
        graph_home_at(&self.data, root, &self.key_at(root), true)
    }

    fn relocate(&self, from: &Path, to: &Path) -> Result<(), MoveRefusal> {
        relocate(&self.data, &self.key(), from, to)
    }

    fn moved_slot(&self, store: Store) -> GraphSlot {
        GraphSlot::of(Arc::new(store), self.target(), self.key_at(&self.target()))
    }

    /// One file of each kind of device state kept for the graph.
    fn device_files(&self) -> [PathBuf; 5] {
        let (id, backups) = (self.key().id(), self.key().backups());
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
            &slot.key,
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

    /// `root` is the graph, with every setting and store kept for it.
    fn assert_is_the_graph(&self, root: &Path) {
        let json = self.settings();
        let root_text = root.display().to_string();
        assert_eq!(json["last_graph_path"], json!(root_text));
        let known = json["known_graphs"].as_array().unwrap();
        assert_eq!(known.len(), 1);
        assert_eq!(known[0]["path"], json!(root_text));
        assert_eq!(Folder::read(root).graph(&json), (self.key(), None));
        assert_eq!(self.now(), root);
        let css_draft = format!("css_draft_graph_v1:{}", self.key().as_str());
        assert_eq!(json[css_draft], json!("unsaved css"));
        let git = tine_owner::git_autocommit::settings_from_json(&json, &self.key());
        assert_eq!(git.interval, Duration::from_secs(7 * 60));
        assert!(git.policy.commits());
        for path in self.device_files() {
            assert_eq!(fs::read(&path).unwrap(), b"kept", "{}", path.display());
        }
    }

    /// `root` is a graph of its own, that has nothing of the moved one.
    fn assert_is_another_graph(&self, root: &Path) {
        let key = self.key_at(root);
        assert_ne!(key, self.key());
        assert_ne!(key.id(), self.key().id());
        assert_ne!(key.backups(), self.key().backups());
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

/// Type `body` into page a as a window does, and answer the id it consumed. If
/// the page went on under it, it is sent again with the page it was typed on.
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
    let opened = serde_json::to_value(host.open(session, id, &page).unwrap()).unwrap();
    let key = opened["key"].as_str().unwrap();
    let admission = host.admitted(session, key).unwrap();
    let version = answered(id)["page"]["version"].as_u64().unwrap();
    let dto = |text: &[u8]| slot.store.page_of(&page, text).unwrap().doc;
    let from = dto(&fs::read(slot.root_key.as_path().join("pages/a.md")).unwrap());
    before_submit();
    let submit = |id, version, from| {
        let (dto, kinds) = (dto(body.as_bytes()), [EditKind::SaveBlock]);
        host.submit_admitted(&admission, id, &dto, version, None, from, &kinds)
            .unwrap();
        answered(id)["answer"].take()
    };
    let answer = submit(id + 1, version, None);
    if answer["outcome"]["reason"] != "behind" {
        return id + 1;
    }
    assert_eq!(submit(id + 2, 0, Some(&from))["took"], true);
    id + 2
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
        f.home(&f.target()),
        GraphHome {
            in_app_storage: false,
            removed_with_app: false,
            old_copy: Some(f.root.display().to_string()),
            left: None,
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
    let moved = f.moved_slot(store);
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
    assert_eq!(f.home(&f.target()).old_copy, None);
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
        let moved = f.moved_slot(store);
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

fn killed_at<T>(step: &'static str, run: impl FnOnce() -> T) {
    KILL_AT.with(|at| at.set(Some(step)));
    let killed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    KILL_AT.with(|at| at.set(None));
    assert!(killed.is_err(), "{step}");
}

/// A graph that was moved, with its slot at the new folder.
fn moved(f: &Fixture) -> GraphSlot {
    let store = move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
    f.moved_slot(store)
}

/// The hidden folders of a move beside the old one.
fn set_aside(f: &Fixture) -> Vec<PathBuf> {
    hidden_in(&f.data)
}

fn hidden_in(folder: &Path) -> Vec<PathBuf> {
    let beside = fs::read_dir(folder).unwrap().map(|e| e.unwrap().path());
    beside
        .filter(|path| path.display().to_string().contains("/.tine-moving"))
        .collect()
}

/// Killed before the first file is deleted, and a file that arrives while the
/// folder is read: the folder is whole and has its name.
#[test]
fn a_deletion_that_deleted_nothing_yet_is_undone() {
    for step in ["the old folder was read", "the old folder is set aside"] {
        let f = Fixture::new();
        let slot = moved(&f);
        let (old, before) = (f.root.display().to_string(), files(&f.root));
        killed_at(step, || delete_old_copy(&f.data, &slot, &old));
        resume(&f.data, &f.target()).unwrap();
        assert_eq!(files(&f.root), before, "{step}");
        assert_eq!(set_aside(&f).len(), 0, "{step}");
        let home = f.home(&f.target());
        assert_eq!((home.old_copy.as_ref(), home.left), (Some(&old), None));
        assert_eq!(delete_old_copy(&f.data, &slot, &old), Ok(true));
        assert_eq!(f.now(), f.target());
    }
    let f = Fixture::new();
    let slot = moved(&f);
    let late = f.root.join("pages/late.md");
    WRITE_AT.with(|at| at.replace(Some(("the old folder was read", late.clone()))));
    let old = f.root.display().to_string();
    assert_eq!(delete_old_copy(&f.data, &slot, &old), Ok(false));
    assert_eq!(fs::read(late).unwrap(), b"- late\n");
    assert!(f.root.join("pages/a.md").is_file());
}

/// Something else took the old name meanwhile: the old copy is offered where it is.
#[test]
fn an_old_folder_that_cannot_go_back_is_named_where_it_is() {
    let f = Fixture::new();
    let slot = moved(&f);
    let (old, before) = (f.root.display().to_string(), files(&f.root));
    killed_at("the old folder is set aside", || {
        delete_old_copy(&f.data, &slot, &old)
    });
    fs::create_dir(&f.root).unwrap();
    fs::write(f.root.join("theirs.md"), "theirs").unwrap();
    resume(&f.data, &f.target()).unwrap();
    let aside = set_aside(&f).pop().unwrap();
    assert_eq!(files(&aside), before);
    let named = aside.display().to_string();
    let home = f.home(&f.target());
    assert_eq!((home.old_copy.as_ref(), home.left), (Some(&named), None));
    assert_eq!(delete_old_copy(&f.data, &slot, &named), Ok(true));
    assert_eq!(set_aside(&f).len(), 0);
    assert_eq!(fs::read(f.root.join("theirs.md")).unwrap(), b"theirs");
}

/// Killed once files may be deleted: no open deletes anything, the rest is named
/// in Settings and is no graph, and another press compares it again.
#[test]
fn a_deletion_that_is_cut_short_waits_for_another_press() {
    let change: [Option<(&str, &str)>; 4] = [
        None,
        Some((".git/HEAD", "ref: refs/heads/mine\n")),
        Some((".git/objects/ab/new", "- added\n")),
        Some(("journals/late.md", "- added\n")),
    ];
    for (step, change) in ["the old folder may go", "a file is deleted"]
        .into_iter()
        .flat_map(|step| change.map(|change| (step, change)))
    {
        let f = Fixture::new();
        let slot = moved(&f);
        // An edit in the open graph does not make the old text a new one.
        fs::write(f.target().join(".git/HEAD"), "ref: refs/heads/open\n").unwrap();
        let (old, kept) = (f.root.display().to_string(), files(&f.target()));
        killed_at(step, || delete_old_copy(&f.data, &slot, &old));
        let aside = set_aside(&f).pop().unwrap();
        let deleted = usize::from(step == "a file is deleted");
        assert_eq!(files(&aside).len(), kept.len() - deleted);
        if let Some((path, text)) = change {
            fs::write(aside.join(path), text).unwrap();
        }
        let rest = files(&aside);

        for _ in 0..2 {
            resume(&f.data, &f.target()).unwrap();
        }
        assert_eq!(files(&aside), rest, "{step}: an open deletes nothing");
        assert!(!f.root.exists(), "not under a name that looks whole");
        let left = aside.display().to_string();
        let home = f.home(&f.target());
        assert_eq!((home.old_copy, home.left), (None, Some(left.clone())));
        let refused = resume(&f.data, &aside).unwrap_err();
        assert!(refused.contains("Files are missing"), "{refused}");

        let pressed = delete_old_copy(&f.data, &slot, &left);
        assert_eq!(pressed, Ok(change.is_none()), "{step} {change:?}");
        assert_eq!(files(&f.target()), kept);
        if change.is_some() {
            assert_eq!(files(&aside), rest, "{step} {change:?}");
            continue;
        }
        assert!(!aside.exists());
        assert_eq!(f.home(&f.target()).left, None);
        assert_eq!(f.now(), f.target());
        assert!(records(&f.data).is_empty(), "the rest is forgotten");
    }
}

/// What a cut-short deletion left stays named after the graph moves on, also
/// back to its first folder, and goes only while the graph holds the copy.
#[test]
fn what_is_left_of_an_old_copy_stays_in_sight() {
    let f = Fixture::new();
    let slot = moved(&f);
    let old = f.root.display().to_string();
    killed_at("a file is deleted", || {
        delete_old_copy(&f.data, &slot, &old)
    });
    let left = Some(set_aside(&f)[0].display().to_string());
    f.relocate(&f.target(), &f.root).unwrap();
    resume(&f.data, &f.root).unwrap();
    assert_eq!(f.home(&f.root).left, left);
    let second = f.shared.join("notes 2");
    f.relocate(&f.root, &second).unwrap();
    resume(&f.data, &second).unwrap();
    assert_eq!(f.home(&second).left, left);
    // Another graph at that path: the rest may be all there is of the notes.
    fs::rename(&second, f.shared.join("elsewhere")).unwrap();
    for folder in ["pages", "logseq"] {
        fs::create_dir_all(second.join(folder)).unwrap();
    }
    fs::write(second.join(ID), OTHER).unwrap();
    let (store, left) = (Arc::new(open(&second).unwrap()), left.unwrap());
    let other = GraphSlot::of(store.clone(), second.clone(), f.key_at(&second));
    assert!(delete_old_copy(&f.data, &other, &left).is_err());
    // The graph itself, but no file of the copy is in it any more.
    let emptied = GraphSlot::of(store, second, f.key());
    assert_eq!(delete_old_copy(&f.data, &emptied, &left), Ok(false));
}

/// Only what was read and proved goes, also when a writer is still at work.
#[test]
fn a_file_that_changes_during_a_deletion_stays_and_stops_it() {
    for path in ["assets/new.md", "assets/none.bin"] {
        let f = Fixture::new();
        let entries = census(&f.root).unwrap();
        fs::write(f.root.join(path), "- new\n").unwrap();
        assert!(remove_entries(&f.root, &entries).is_err());
        assert_eq!(fs::read(f.root.join(path)).unwrap(), b"- new\n");
    }
}

#[test]
fn another_graph_at_the_new_path_is_not_offered_the_old_notes_for_deletion() {
    let f = Fixture::new();
    move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
    fs::rename(f.target(), f.shared.join("elsewhere")).unwrap();
    // The same names and even the same bytes, as Tine's own new files have.
    for folder in ["pages", "journals", "logseq"] {
        fs::create_dir_all(f.target().join(folder)).unwrap();
    }
    fs::write(f.target().join("pages/a.md"), "- one\n").unwrap();
    fs::write(f.target().join(ID), OTHER).unwrap();
    resume(&f.data, &f.target()).unwrap();
    assert_eq!(f.home(&f.target()).old_copy, None);
    f.assert_is_another_graph(&f.target());
    let other = f.moved_slot(open(&f.target()).unwrap());
    let old = f.root.display().to_string();
    assert!(delete_old_copy(&f.data, &other, &old).is_err());
    assert!(f.root.join("pages/a.md").is_file());
}

/// What names the graph by its key finds it, also after the old copy is gone and
/// after a second move.
#[test]
fn a_graph_named_by_its_key_is_found_where_it_is_now() {
    let f = Fixture::new();
    assert_eq!(f.now(), f.root);
    let store = move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
    f.assert_is_the_graph(&f.target());
    let moved = f.moved_slot(store);
    delete_old_copy(&f.data, &moved, &f.root.display().to_string()).unwrap();
    f.assert_is_the_graph(&f.target());
    let second = f.shared.join("notes 2");
    f.relocate(&f.target(), &second).unwrap();
    f.assert_is_the_graph(&second);
    f.assert_is_another_graph(&f.target());
    f.relocate(&second, &f.root).unwrap();
    resume(&f.data, &f.root).unwrap();
    f.assert_is_the_graph(&f.root);
}

/// A recording started before the move, stopped after it.
#[test]
fn a_capture_started_before_the_move_lands_in_the_moved_graph() {
    let f = Fixture::new();
    let store = move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
    let window = Arc::new(f.moved_slot(store));
    let origin = f.key();
    let target = crate::capture_target::resolve(&[window.clone()], origin.as_str(), || {
        panic!("the open graph is asked, not its settings")
    });
    assert!(
        matches!(&target, Ok(crate::capture_target::CaptureTarget::Bound(slot)) if Arc::ptr_eq(slot, &window))
    );
}

/// The settings file is replaced and only then does the write report an error.
#[test]
fn a_settings_write_that_reports_an_error_after_it_happened_is_a_move() {
    let f = Fixture::new();
    REPORT_ERROR.with(|at| at.set(true));
    let moved = f.relocate(&f.root, &f.target());
    REPORT_ERROR.with(|at| at.set(false));
    assert_eq!(moved, Ok(()));
    f.assert_is_the_graph(&f.target());
}

/// The settings write is the move: an old folder opened after it is a graph of its
/// own, also while the new folder is away (a removed card), and takes nothing.
#[test]
fn the_old_folder_opened_after_the_move_is_a_graph_of_its_own() {
    let f = Fixture::new();
    killed_at("the settings name the copy", || {
        f.relocate(&f.root, &f.target())
    });
    let away = f.shared.join("away");
    fs::rename(f.target(), &away).unwrap();
    resume(&f.data, &f.root).unwrap();
    f.assert_is_another_graph(&f.root);
    fs::write(f.root.join("pages/a.md"), "- newer here\n").unwrap();
    fs::rename(&away, f.target()).unwrap();
    resume(&f.data, &f.target()).unwrap();
    assert_eq!(f.home(&f.target()).old_copy, None);
    f.assert_is_the_graph(&f.target());
}

#[test]
fn a_folder_of_the_user_beside_the_target_is_never_touched() {
    let f = Fixture::new();
    let theirs = f.shared.join(".notes.tine-moving");
    fs::create_dir(&theirs).unwrap();
    fs::write(theirs.join("theirs.md"), "theirs").unwrap();
    KILL_AT.with(|at| at.set(Some("a file is copied")));
    let killed = std::panic::catch_unwind(|| f.relocate(&f.root, &f.target()));
    KILL_AT.with(|at| at.set(None));
    assert!(killed.is_err());
    resume(&f.data, &f.root).unwrap();
    move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
    assert_eq!(fs::read(theirs.join("theirs.md")).unwrap(), b"theirs");
    assert_eq!(fs::read_dir(&f.shared).unwrap().count(), 2);
}

#[test]
fn an_old_folder_opened_as_a_graph_again_is_no_longer_offered_for_deletion() {
    let f = Fixture::new();
    let store = move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
    resume(&f.data, &f.target()).unwrap();
    assert!(f.home(&f.target()).old_copy.is_some());
    resume(&f.data, &f.root).unwrap();
    fs::write(f.root.join("pages/a.md"), "- newer here\n").unwrap();
    assert_eq!(f.home(&f.target()).old_copy, None);
    let moved = f.moved_slot(store);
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
        let home = graph_home_at(&f.data, root, &f.key(), android);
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
        assert_eq!(f.home(&f.root).old_copy, None);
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

/// The copy does not open and the settings cannot be written back: they still
/// name the copy, so it is the graph, and nothing may be typed anywhere else.
#[cfg(unix)]
#[test]
fn a_copy_that_does_not_open_with_settings_that_cannot_be_written_stops_all_editing() {
    use std::os::unix::fs::PermissionsExt;
    let writable = |f: &Fixture, mode| {
        fs::set_permissions(&f.data, fs::Permissions::from_mode(mode)).unwrap();
    };
    let next_launch = |f: &Fixture| {
        let root = PathBuf::from(f.settings()["last_graph_path"].as_str().unwrap());
        resume(&f.data, &root).map(|()| root)
    };
    for full_at_restart in [true, false] {
        let f = Fixture::new();
        let (slot, before) = (f.slot(), files(&f.root));
        writable(&f, 0o500);
        let probe = fs::write(f.data.join("probe"), "").is_ok();
        writable(&f, 0o700);
        if probe {
            return; // run as root
        }
        let refused = move_open_graph(&f.data, &slot, 0, &f.shared, |_| {
            writable(&f, 0o500);
            Err::<(), _>("no".to_owned())
        });
        assert!(
            matches!(refused, Err((MoveRefusal::Halted { .. }, false))),
            "{refused:?}"
        );
        assert!(slot.host.read().unwrap().running().is_err());

        if !full_at_restart {
            writable(&f, 0o700);
        }
        assert_eq!(next_launch(&f), Ok(f.target()));
        assert_eq!(files(&f.target()), before);
        f.assert_is_the_graph(&f.target());
        // The user picks the old folder instead.
        let old = resume(&f.data, &f.root);
        assert_eq!(old.is_err(), full_at_restart, "{old:?}");
        if full_at_restart {
            fs::write(f.target().join("pages/a.md"), "- typed\n").unwrap();
            writable(&f, 0o700);
            assert_eq!(next_launch(&f), Ok(f.target()));
            assert_eq!(
                fs::read(f.target().join("pages/a.md")).unwrap(),
                b"- typed\n"
            );
            f.assert_is_the_graph(&f.target());
        }
        assert_eq!(files(&f.root), before);
    }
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
    ] {
        let f = Fixture::new();
        let before = files(&f.root);
        KILL_AT.with(|at| at.set(Some(step)));
        let killed = std::panic::catch_unwind(|| f.relocate(&f.root, &f.target()));
        KILL_AT.with(|at| at.set(None));
        assert!(killed.is_err(), "{step}");
        assert_eq!(files(&f.root), before, "{step}");
        let named = PathBuf::from(f.settings()["last_graph_path"].as_str().unwrap());
        assert_eq!(named, if moved { f.target() } else { f.root.clone() });
        resume(&f.data, &named).unwrap();
        assert_eq!(files(&named), before, "{step}");
        open(&named).unwrap();
        f.assert_is_the_graph(&named);
        let left = usize::from(f.target().exists());
        assert_eq!(fs::read_dir(&f.shared).unwrap().count(), left, "{step}");
        let old = f.home(&named).old_copy;
        assert_eq!(old.is_some(), moved, "{step}");
    }
}

/// Leave a copy that is not finished, once by a move that fails and once by a
/// kill, do `change` in it, and clear it away as Tine does. Answers what is in
/// the chosen folder's hidden copy afterwards, if it is still there.
fn cleared_copy(f: &Fixture, killed: bool, change: fn(&Path)) -> Option<PathBuf> {
    let (shared, before) = (f.shared.clone(), files(&f.root));
    if killed {
        killed_at("the copy is complete", || f.relocate(&f.root, &f.target()));
        change(&hidden_in(&shared)[0]);
        resume(&f.data, &f.root).unwrap();
    } else {
        let target = f.target();
        let meanwhile = Box::new(move || {
            change(&hidden_in(&shared)[0]);
            fs::create_dir(target).unwrap();
        });
        DO_AT.with(|at| at.replace(Some(("the copy is complete", meanwhile))));
        let refused = f.relocate(&f.root, &f.target());
        assert!(matches!(refused, Err(MoveRefusal::Occupied { .. })));
        fs::remove_dir(f.target()).unwrap();
    }
    assert_eq!(files(&f.root), before);
    f.assert_is_the_graph(&f.root);
    assert!(records(&f.data).is_empty(), "the next open reads nothing");
    hidden_in(&f.shared).pop()
}

/// What Tine did not put into a half-made copy stays where it is, with the
/// folders it lies in and nothing else, and does not stop another move.
#[test]
fn clearing_a_half_made_copy_keeps_what_tine_did_not_put_there() {
    let cases: [(fn(&Path), &[&str]); 6] = [
        (
            |copy| fs::write(copy.join("pages/mine.md"), "- mine\n").unwrap(),
            &["pages", "pages/mine.md"],
        ),
        (
            |copy| fs::write(copy.join("pages/a.md"), "- two\n").unwrap(),
            &["pages", "pages/a.md"],
        ),
        (
            |copy| fs::write(copy.join("pages/a.md"), "- one\n- more\n").unwrap(),
            &["pages", "pages/a.md"],
        ),
        (
            |copy| fs::create_dir(copy.join("journals/new")).unwrap(),
            &["journals", "journals/new"],
        ),
        (
            |copy| {
                fs::remove_file(copy.join("assets/none.bin")).unwrap();
                fs::create_dir(copy.join("assets/none.bin")).unwrap();
                fs::write(copy.join("assets/none.bin/x"), "x").unwrap();
            },
            &["assets", "assets/none.bin", "assets/none.bin/x"],
        ),
        (
            |copy| {
                fs::rename(copy, copy.with_file_name("elsewhere")).unwrap();
                fs::create_dir(copy).unwrap();
                fs::write(copy.join("theirs.md"), "theirs").unwrap();
            },
            &["theirs.md"],
        ),
    ];
    for (change, kept) in cases {
        for killed in [false, true] {
            let f = Fixture::new();
            let copy = cleared_copy(&f, killed, change).expect("their file is there");
            let left = files(&copy);
            let names: Vec<_> = left.keys().map(|path| path.to_str().unwrap()).collect();
            assert_eq!(names, kept, "killed: {killed}");
            // The bytes are theirs too.
            let again = tempfile::tempdir().unwrap();
            let again = again.path().join("copy");
            copy_verified(&f.root, &again).unwrap();
            change(&again);
            for (path, bytes) in &left {
                let theirs = files(&again).remove(path);
                assert_eq!(theirs.as_ref(), Some(bytes), "{}", path.display());
            }
            move_open_graph(&f.data, &f.slot(), 0, &f.shared, open).unwrap();
            assert_eq!(files(&f.target()), files(&f.root));
            assert_eq!(files(&copy), left);
        }
    }
}

#[cfg(unix)]
#[test]
fn clearing_a_half_made_copy_keeps_and_never_follows_a_link() {
    for killed in [false, true] {
        let f = Fixture::new();
        let copy = cleared_copy(&f, killed, |copy| {
            let theirs = copy.with_file_name("theirs");
            fs::rename(copy.join("pages"), &theirs).unwrap();
            std::os::unix::fs::symlink(&theirs, copy.join("pages")).unwrap();
        });
        let link = copy.unwrap().join("pages");
        assert!(fs::symlink_metadata(link).unwrap().is_symlink());
        assert!(f.shared.join("theirs/a.md").is_file());
    }
}

/// Nothing foreign inside: a whole copy, one cut off within a file, whose rest
/// has either the file's name or the name it is written under, and empty folders.
#[test]
fn clearing_a_half_made_copy_leaves_nothing_of_it() {
    let cut: [fn(&Path); 4] = [
        |_| {},
        |copy| fs::write(copy.join("pages/a.md"), "- o").unwrap(),
        |copy| fs::write(copy.join("pages/a.md"), "").unwrap(),
        |copy| {
            for (page, bytes) in [("a".to_owned(), "- o"), ("日".repeat(60), "- lo")] {
                let page = copy.join(format!("pages/{page}.md"));
                fs::remove_file(&page).unwrap();
                let part = tine_files::atomic_file::temp_path(&page, 7, TempTag::New);
                fs::write(part, bytes).unwrap();
            }
        },
    ];
    for cut in cut {
        for killed in [false, true] {
            let f = Fixture::new();
            let long = format!("pages/{}.md", "日".repeat(60));
            fs::write(f.root.join(long), "- long\n").unwrap();
            assert_eq!(cleared_copy(&f, killed, cut), None, "killed: {killed}");
        }
    }
}

/// The old folder cannot be read: nothing goes, and a later open clears it.
#[test]
fn a_half_made_copy_stays_while_the_old_folder_cannot_be_read() {
    let f = Fixture::new();
    killed_at("the copy is complete", || f.relocate(&f.root, &f.target()));
    let copy = hidden_in(&f.shared).pop().unwrap();
    let before = files(&copy);
    let away = f.data.join("away");
    fs::rename(&f.root, &away).unwrap();
    resume(&f.data, &f.root).unwrap();
    assert_eq!(files(&copy), before);
    fs::rename(&away, &f.root).unwrap();
    resume(&f.data, &f.root).unwrap();
    assert!(!copy.exists());
}

/// A real SIGKILL at some moment of a move. The graph is whole at one end.
#[test]
fn a_killed_move_is_at_one_end() {
    if let Some(base) = std::env::var_os("TINE_TEST_KILLED_MOVE") {
        let base = PathBuf::from(base);
        let (from, to, data) = (
            base.join("notes"),
            base.join("shared/notes"),
            base.join("app"),
        );
        let key = Folder::read(&from)
            .graph(
                &crate::settings::read_settings_value_at(&crate::settings::settings_path_in(&data))
                    .unwrap(),
            )
            .0;
        fs::write(base.join("started"), b"").unwrap();
        relocate(&data, &key, &from, &to).unwrap();
        fs::write(base.join("finished"), b"").unwrap();
        std::thread::sleep(Duration::from_secs(60));
        return;
    }
    for round in 0..24u64 {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let (from, to, data) = (
            base.join("notes"),
            base.join("shared/notes"),
            base.join("app"),
        );
        for folder in [
            from.join("pages"),
            from.join("logseq"),
            base.join("shared"),
            data.clone(),
        ] {
            fs::create_dir_all(folder).unwrap();
        }
        fs::write(
            from.join("logseq/tine-graph-id"),
            "7b0e2c1a-5d3f-4e8a-9c41-0123456789ab\n",
        )
        .unwrap();
        for n in 0..3 {
            fs::write(from.join(format!("pages/{n}.md")), "- x\n".repeat(500)).unwrap();
        }
        let settings = crate::settings::settings_path_in(&data);
        let folder = Folder::read(&from);
        let key = folder.graph(&serde_json::Value::Null).0;
        crate::settings::update_settings_at(&settings, |json| {
            crate::settings::arrive(json, &folder, &folder)
        })
        .unwrap();
        let mut child = std::process::Command::new(tine_store::test_binary::own_test_binary())
            .args(["--exact", "graph_move::tests::a_killed_move_is_at_one_end"])
            .env("TINE_TEST_KILLED_MOVE", &base)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        while !base.join("started").exists() {
            std::thread::sleep(Duration::from_micros(200));
        }
        // Half of the rounds: near the settings write, found by the copy's name.
        if round % 2 == 0 {
            while !to.exists() {
                std::hint::spin_loop();
            }
            std::thread::sleep(Duration::from_micros(round * 200));
        } else {
            std::thread::sleep(Duration::from_micros(round * 750));
        }
        child.kill().unwrap();
        child.wait().unwrap();
        let json =
            crate::settings::read_settings_value_at(&settings).expect("settings are readable");
        let last = PathBuf::from(json["last_graph_path"].as_str().unwrap());
        assert_eq!(
            Folder::read(&last).graph(&json),
            (key.clone(), None),
            "round {round}"
        );
        assert_eq!(json["known_graphs"].as_array().unwrap().len(), 1);
        for n in 0..3 {
            assert_eq!(
                fs::read_to_string(last.join(format!("pages/{n}.md"))).unwrap(),
                "- x\n".repeat(500)
            );
        }
        if last == from {
            // A complete copy can be left beside it, and is another graph.
            if to.exists() {
                assert_ne!(Folder::read(&to).graph(&json).0, key);
            }
        } else {
            assert_eq!(last, to);
            assert_ne!(Folder::read(&from).graph(&json).0, key);
        }
    }
}

/// The settings cannot be written when the copy is ready.
#[cfg(unix)]
#[test]
fn the_settings_write_of_a_move_fails() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let data = f.data.clone();
    DO_AT.with(|at| {
        *at.borrow_mut() = Some((
            "the copy has its name",
            Box::new(move || {
                fs::set_permissions(&data, fs::Permissions::from_mode(0o555)).unwrap()
            }),
        ))
    });
    let moved = f.relocate(&f.root, &f.target());
    fs::set_permissions(&f.data, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        matches!(moved, Err(MoveRefusal::NotOpened { .. })),
        "{moved:?}"
    );
    f.assert_is_the_graph(&f.root);
    f.assert_is_another_graph(&f.target());
}

use super::*;
use serde_json::json;
use std::fs;
use tine_engine::link_identity::ensure_link_identity;

const ID: &str = "7b0e2c1a-5d3f-4e8a-9c41-0123456789ab";
const THIRD: &str = "22222222-2222-4222-8222-222222222222";
const OTHER: &str = "11111111-2222-4333-8444-555555555555";

thread_local! {
    /// The iOS cases run on every host: a test says that this is iOS.
    static IOS: std::cell::Cell<bool> = const { std::cell::Cell::new(cfg!(target_os = "ios")) };
}

pub(super) fn on_ios() -> bool {
    IOS.get()
}

thread_local! {
    /// The app's documents of today, where a test says that this is iOS.
    static DOCUMENTS: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn documents() -> Option<PathBuf> {
    DOCUMENTS.with_borrow(Clone::clone)
}

fn first(settings: &Value) -> Entry {
    written(settings).next().unwrap()
}

/// The key of a graph no settings know.
pub(crate) fn first_key(root: &Path) -> GraphKey {
    Folder::read(root).graph(&Value::Null).0
}

struct Disk {
    dir: tempfile::TempDir,
    settings: Value,
}

impl Disk {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let settings = json!({});
        Self { dir, settings }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(path)
    }

    fn graph(&self, path: &str, id: Option<&str>) {
        let logseq = self.at(path).join("logseq");
        fs::create_dir_all(&logseq).unwrap();
        if let Some(id) = id {
            fs::write(logseq.join("tine-graph-id"), format!("{id}\n")).unwrap();
        }
    }

    fn rename(&self, from: &str, to: &str) {
        fs::rename(self.at(from), self.at(to)).unwrap();
    }

    /// Open the folder as Tine does, answering whose it is. The key spells the folder as
    /// the system does, which is checked here; the tests write it with `/`.
    fn open(&mut self, path: &str) -> String {
        let folder = Folder::read(&self.at(path));
        let (key, _) = folder.graph(&self.settings);
        folder.arrive(&mut self.settings, &key);
        assert_eq!(folder.graph(&self.settings), (key.clone(), None));
        let key = key.as_str().to_owned();
        let base = self.at("").display().to_string();
        let named = key.strip_prefix(&base).unwrap();
        let folder = named.split("//").next().unwrap();
        assert!(!cfg!(windows) || !folder.contains('/'), "{named}");
        named.replace(std::path::MAIN_SEPARATOR, "/")
    }

    fn place(&self, key: &str) -> String {
        let key = self.at("").display().to_string() + key;
        let mut all = written(&self.settings);
        all.find(|entry| entry.key == key).unwrap().place
    }

    fn lacks_numbers(&mut self) {
        for entry in self.settings["graphs"].as_array_mut().unwrap() {
            entry["folder"] = Value::Null;
        }
    }
}

/// The names beta.2 and beta.3 gave the files of `/home/me/My notes` and of a
/// graph with letters outside ASCII, by their released code.
#[test]
fn the_names_are_those_of_earlier_versions() {
    let named = |path: &str| {
        let folder = Folder {
            place: path.into(),
            id: None,
            number: (None, None),
        };
        let key = folder.graph(&Value::Null).0;
        assert_eq!(key.as_str(), path);
        (key.id(), key.backups())
    };
    assert_eq!(
        named("/home/me/My notes"),
        (
            "My_notes-a46f0ffac9f85b3e".into(),
            "My_notes-4782699276242388259e10986328bb3f".into()
        )
    );
    assert_eq!(
        named("/home/me/Zápis-ky"),
        (
            "Z_pis_ky-a3e39196b9d59c4a".into(),
            "Zápis-ky-5758ede4361e312f0ef250aeafb05215".into()
        )
    );
}

#[test]
fn a_folder_renamed_outside_is_followed_with_its_parent_and_back() {
    let mut disk = Disk::new();
    disk.graph("docs/notes", Some(ID));
    assert_eq!(disk.open("docs/notes"), "docs/notes");
    disk.rename("docs/notes", "docs/diary");
    assert_eq!(disk.open("docs/diary"), "docs/notes");
    disk.rename("docs", "papers");
    assert_eq!(disk.open("papers/diary"), "docs/notes");
    // The name it had is free for another graph, which has nothing of it.
    disk.graph("docs/notes", Some(OTHER));
    assert_eq!(disk.open("docs/notes"), format!("docs/notes//{OTHER}"));
    assert_eq!(disk.open("papers/diary"), "docs/notes");
    assert_eq!(written(&disk.settings).count(), 2);
}

#[test]
fn a_copy_starts_with_nothing_and_the_original_keeps_all() {
    let mut disk = Disk::new();
    disk.graph("notes", Some(ID));
    disk.open("notes");
    disk.graph("copy", Some(ID));
    for _ in 0..2 {
        assert_eq!(disk.open("copy"), "copy");
        assert_eq!(disk.open("notes"), "notes");
    }
}

/// Another graph in a folder that one used: moved away, deleted, or swapped.
#[test]
fn a_folder_another_graph_used_belongs_to_the_new_one() {
    let mut disk = Disk::new();
    disk.graph("a", Some(ID));
    disk.graph("b", Some(OTHER));
    disk.open("a");
    disk.open("b");
    disk.rename("a", "c");
    disk.rename("b", "a");
    disk.rename("c", "b");
    assert_eq!(disk.open("a"), "b");
    assert_eq!(disk.open("b"), "a");
    assert_eq!(disk.place("a"), disk.at("b").display().to_string());

    // The first graph is on no known place; another one is put there.
    disk.rename("b", "gone");
    disk.graph("b", Some(THIRD));
    assert_eq!(disk.open("b"), format!("b//{THIRD}"));
    assert_eq!(disk.place("a"), "");
    assert_eq!(disk.open("gone"), "a");
}

/// Put back from a copy made before it had an id: a backup, a stick, a Git clone.
#[test]
fn a_graph_without_an_id_at_a_known_place_is_that_graph() {
    let mut disk = Disk::new();
    disk.graph("notes", Some(ID));
    disk.open("notes");
    disk.rename("notes", "old");
    disk.graph("notes", None);
    assert_eq!(disk.open("notes"), "notes");
    // It takes the place of the old one, which is a copy now.
    assert_eq!(disk.open("old"), "old");
    assert_eq!(disk.open("notes"), "notes");
}

/// No two graphs get one key, also when nothing remembers the one before (`tine serve`,
/// a failed write), when copies of one graph are put in one folder, or without an id.
#[test]
fn a_key_is_never_given_twice() {
    let mut disk = Disk::new();
    disk.graph("notes", Some(ID));
    disk.open("notes");
    disk.rename("notes", "moved");
    disk.open("moved");
    let mut given = vec![];
    for (n, id) in [Some(ID), Some(ID), Some(OTHER), None, None]
        .iter()
        .enumerate()
    {
        disk.graph("notes", *id);
        let key = Folder::read(&disk.at("notes")).graph(&disk.settings).0;
        disk.rename("notes", &format!("notes{n}"));
        // The copy of the moved graph is remembered; a second copy differs from it.
        if n == 0 {
            let copy = Folder::read(&disk.at("notes0"));
            copy.arrive(&mut disk.settings, &key);
        }
        assert!(!given.contains(&key.id()), "{n}: {key:?}");
        given.push(key.id());
    }
    assert!(!given.contains(&first(&disk.settings).key().id()));
}

/// Two devices made an id each, and the folder now has the other one.
#[test]
fn a_new_id_in_the_same_folder_is_the_same_graph() {
    let mut disk = Disk::new();
    disk.graph("notes", Some(ID));
    disk.open("notes");
    disk.graph("notes", Some(OTHER));
    assert_eq!(disk.open("notes"), "notes");
    assert_eq!(first(&disk.settings).id.as_deref(), Some(OTHER));
    disk.rename("notes", "diary");
    assert_eq!(disk.open("diary"), "notes", "by the new id");
    disk.rename("diary", "away");
    disk.graph("diary", Some(ID));
    assert_eq!(disk.open("diary"), "diary", "another folder at that place");
}

/// A damaged id and a system without lasting numbers say nothing against the
/// graph where it was, and nothing for a graph elsewhere.
#[test]
fn what_cannot_be_told_keeps_a_graph_at_its_own_place_only() {
    let mut disk = Disk::new();
    disk.graph("notes", Some(ID));
    disk.open("notes");
    disk.graph("notes", Some("not an id"));
    assert!(Folder::read(&disk.at("notes")).id.is_none());
    assert_eq!(disk.open("notes"), "notes");
    assert_eq!(first(&disk.settings).id.as_deref(), Some(ID));
    disk.lacks_numbers();
    disk.graph("notes", Some(OTHER));
    assert_eq!(
        Folder::read(&disk.at("notes")).graph(&disk.settings).1,
        None
    );
    disk.lacks_numbers();
    disk.rename("notes", "diary");
    assert_eq!(disk.open("diary"), "diary");
}

#[test]
fn a_disconnected_drive_loses_nothing_to_an_empty_mount_folder() {
    let mut disk = Disk::new();
    disk.graph("drive/notes", Some(ID));
    disk.open("drive/notes");
    disk.rename("drive", "unplugged");
    disk.graph("local/notes", Some(ID));
    fs::create_dir(disk.at("drive")).unwrap();
    assert_eq!(disk.open("local/notes"), "local/notes");
    fs::remove_dir(disk.at("drive")).unwrap();
    disk.rename("unplugged", "drive");
    assert_eq!(disk.open("drive/notes"), "drive/notes");
}

#[cfg(unix)]
#[test]
fn a_link_left_at_the_old_place_changes_no_name() {
    let mut disk = Disk::new();
    disk.graph("notes", Some(ID));
    disk.open("notes");
    disk.rename("notes", "synced");
    std::os::unix::fs::symlink(disk.at("synced"), disk.at("notes")).unwrap();
    assert_eq!(disk.open("synced"), "notes");
    assert!(!first(&disk.settings).is_gone());
}

/// iOS gives the app another container, before and after the first entry.
#[test]
fn the_graph_of_an_earlier_container_keeps_its_name() {
    IOS.set(true);
    let prefix = if cfg!(windows) { "C:" } else { "" };
    let path = |n: &str| {
        let id = n.repeat(8) + "-1111-1111-1111-111111111111";
        format!("{prefix}/private/var/mobile/Containers/Data/Application/{id}/Documents/g")
    };
    let folder = |n: &str| Folder {
        place: path(n),
        id: None,
        number: (None, None),
    };
    let mut settings = json!({ "known_graphs": [{ "path": path("1") }] });
    for n in ["2", "3"] {
        let (key, _) = folder(n).graph(&settings);
        assert_eq!(key.as_str(), path("1"));
        folder(n).arrive(&mut settings, &key);
        // A new graph in the settings of a later day does not change it.
        settings["known_graphs"] = json!([]);
        // Its backups state the container of the day they were made.
        assert!(["1", "2", "3"]
            .iter()
            .all(|day| key.is_stated_by(&path(day))));
        assert!(!key.is_stated_by(&format!("{}/other", path("1"))));
    }
    assert_eq!(written(&settings).count(), 1);
}

/// Two paths that differ only in the container's id are one graph on iOS and two anywhere
/// else, whatever is known about the first and whatever the second says of itself.
#[test]
fn only_ios_gives_a_graph_another_container() {
    for ios in [true, false] {
        IOS.set(ios);
        for registered in [true, false] {
            for id in [Some(ID), None] {
                let mut disk = Disk::new();
                let at = |n: &str| {
                    let container = n.repeat(8) + "-1111-1111-1111-111111111111";
                    format!("Containers/Data/Application/{container}/Documents/Notes")
                };
                disk.graph(&at("1"), Some(ID));
                disk.graph(&at("2"), id);
                let path = disk.at(&at("1")).display().to_string();
                if registered {
                    disk.open(&at("1"));
                } else {
                    disk.settings = json!({ "known_graphs": [{ "path": path }] });
                }
                let second = disk.open(&at("2"));
                let own = if ios { "1" } else { "2" };
                assert_eq!(second, at(own), "{ios} {registered} {id:?}");
                let key = first_key(&disk.at(&at("2")));
                assert_eq!(key.is_stated_by(&path), ios);
            }
        }
    }
}

/// The app got another container, and the graph was not opened since.
#[test]
fn a_graph_in_the_container_of_today_is_not_missing() {
    let mut disk = Disk::new();
    let at = |n: &str| {
        let container = n.repeat(8) + "-1111-1111-1111-111111111111";
        format!("Containers/Data/Application/{container}")
    };
    let graph = |n: &str| at(n) + "/Documents/Notes";
    disk.graph(&graph("1"), Some(ID));
    disk.open(&graph("1"));
    disk.graph("here", None);
    disk.rename(&at("1"), &at("2"));
    let here = Folder::read(&disk.at("here"));
    let says = |disk: &Disk| {
        let entry = first(&disk.settings);
        (entry.is_missing(), entry.is_offered(&here))
    };
    assert_eq!(says(&disk), (true, true), "two folders on any other system");
    IOS.set(true);
    assert_eq!(says(&disk), (false, false), "the container is not known");
    DOCUMENTS.set(Some(disk.at(&(at("2") + "/Documents"))));
    assert_eq!(says(&disk), (false, false));
    disk.rename(&graph("2"), "deleted");
    assert_eq!(says(&disk), (true, true));
}

/// A Tine before the register knew a graph only by the list the user sees.
#[test]
fn a_graph_of_the_old_list_stays_known_when_it_is_taken_off() {
    let mut disk = Disk::new();
    disk.graph("old", Some(ID));
    disk.graph("here", Some(OTHER));
    let old = disk.at("old").display().to_string();
    disk.settings = json!({ "known_graphs": [{ "path": old }, { "path": old }] });
    disk.open("here");
    disk.settings["known_graphs"] = json!([]);
    let (_, entry) = GraphKey::whose(&disk.settings, &[], |key| key.as_str() == old).unwrap();
    assert!(!entry.is_missing());
    assert_eq!(written(&disk.settings).count(), 2);
    // It is named as before, and followed from its next opening on.
    assert_eq!(disk.open("old"), "old");
    disk.rename("old", "moved");
    assert_eq!(disk.open("moved"), "old");
    assert_eq!(written(&disk.settings).count(), 2);
}

/// Damaged or lost settings, and a list an unknown version wrote.
#[test]
fn without_a_list_a_graph_has_the_name_of_its_path() {
    let mut disk = Disk::new();
    disk.graph("notes", Some(ID));
    for settings in [Value::Null, json!([]), json!({ "graphs": "?" })] {
        let key = Folder::read(&disk.at("notes")).graph(&settings).0;
        assert_eq!(key.as_str(), disk.at("notes").display().to_string());
    }
    disk.open("notes");
    disk.settings["graphs"][0]["later"] = json!({ "kept": true });
    let strange = json!({ "key": 1, "place": "/x" });
    disk.settings["graphs"]
        .as_array_mut()
        .unwrap()
        .insert(0, strange.clone());
    disk.rename("notes", "diary");
    assert_eq!(disk.open("diary"), "notes");
    assert_eq!(disk.settings["graphs"][0], strange);
    assert_eq!(disk.settings["graphs"][1]["later"], json!({ "kept": true }));
    // A list that is none stays too.
    let mut settings = json!({ "graphs": "?" });
    let folder = Folder::read(&disk.at("diary"));
    let key = folder.graph(&settings).0;
    folder.arrive(&mut settings, &key);
    assert_eq!(settings, json!({ "graphs": "?" }));
}

/// The old backups of a graph are offered by the register, not by the disk.
#[test]
fn only_what_nobody_finds_is_abandoned() {
    let mut disk = Disk::new();
    disk.graph("notes", Some(ID));
    disk.open("notes");
    let key = first(&disk.settings).key();
    let (origin, stored) = (key.as_str().to_owned(), key.backups());
    let asked = |settings: &Value| {
        let folders = ["/another/graph", origin.as_str()];
        let (_, owner) = GraphKey::whose(settings, &folders, |key| key.backups() == stored)?;
        let here = Folder::read(Path::new(folders[0]));
        owner.is_offered(&here).then(|| owner.called())
    };
    assert_eq!(asked(&disk.settings), None);
    disk.rename("notes", "moved");
    disk.open("moved");
    assert_eq!(asked(&disk.settings), None, "it lives elsewhere");
    disk.rename("moved", "gone");
    let last = disk.at("moved").display().to_string();
    assert_eq!(asked(&disk.settings), Some(last));
    // No entry: as an earlier version decided, by the path the backup names.
    assert_eq!(asked(&Value::Null), Some(origin.clone()));
}

/// Two graphs of one name in two containers of the iOS app, and the id
/// of the second cannot be read for once.
#[test]
fn an_unreadable_id_after_a_container_change() {
    IOS.set(true);
    let prefix = if cfg!(windows) { "C:" } else { "" };
    let folder = |n: &str, id: Option<String>, number: &str| {
        Folder {
        place: format!("{prefix}/private/var/mobile/Containers/Data/Application/{}-1111-1111-1111-111111111111/Documents/g", n.repeat(8)),
        id,
        number: (None, Some(number.into())),
    }
    };
    let mut settings = json!({});
    let first = folder("1", Some(ID.into()), "5.0");
    let a = first.graph(&settings).0;
    first.arrive(&mut settings, &a);
    // The app is updated, that graph deleted, another made under its name.
    let second = folder("2", Some(OTHER.into()), "6.0");
    let b = second.graph(&settings).0;
    second.arrive(&mut settings, &b);
    assert_ne!(a, b);
    let blurred = folder("2", None, "6.0");
    assert_eq!(blurred.graph(&settings).0, b, "the second graph");
}

/// Only the user's word lets the things of a graph be deleted.
#[test]
fn a_graph_is_given_up_when_the_list_of_graphs_can_be_read_and_lacks_it() {
    let entry = Entry::new("/a");
    let is = |known: Value| entry.is_given_up(&json!({ "known_graphs": known }));
    assert!(is(json!([{ "path": "/b" }])));
    assert!(!is(json!([{ "path": "/b" }, { "path": "/a" }])));
    assert!(!is(json!([{ "path": "/b" }, { "path": 1 }])));
    assert!(!is(json!("?")));
    assert!(!entry.is_given_up(&json!({})));
    // Its place went to another graph, whose listing is not its own.
    let mut lost = Entry::new("/a");
    lost.place.clear();
    assert!(!lost.is_given_up(&json!({ "known_graphs": [] })));
}

/// Another graph took the place of a renamed one: nobody knows where that one is, and it
/// is found again by its own folder.
#[test]
fn a_graph_whose_place_was_taken_is_not_gone() {
    let mut disk = Disk::new();
    disk.graph("notes", Some(ID));
    disk.open("notes");
    let key = first(&disk.settings).key();
    disk.rename("notes", "diary");
    disk.graph("notes", Some(OTHER));
    assert_ne!(disk.open("notes"), "notes");
    let lost = first(&disk.settings);
    assert_eq!((lost.key(), lost.place()), (key.clone(), None));
    assert!(!lost.is_gone());
    for here in ["notes", "third"] {
        assert!(!is_offered(
            &disk.settings,
            &Folder::read(&disk.at(here)),
            &key
        ));
    }
    assert_eq!(disk.open("diary"), "notes");
}

fn is_offered(settings: &Value, here: &Folder, key: &GraphKey) -> bool {
    GraphKey::whose(settings, &[&here.place], |of| of == key)
        .is_some_and(|(_, of)| of.is_offered(here))
}

/// Android and network drives give no folder numbers. What is known about a graph stays
/// when another one is put in its folder, and only a graph with its id is offered its things.
#[test]
fn a_graph_displaced_where_folders_have_no_numbers_keeps_its_id() {
    let mut disk = Disk::new();
    let read = |disk: &Disk, path: &str| {
        let mut folder = Folder::read(&disk.at(path));
        folder.number = (None, None);
        folder
    };
    disk.graph("docs/notes", Some(ID));
    disk.graph("b/notes", Some(OTHER));
    disk.graph("third", Some(THIRD));
    let mut keys = vec![];
    for path in ["docs/notes", "b/notes", "third"] {
        let folder = read(&disk, path);
        let key = folder.graph(&disk.settings).0;
        folder.arrive(&mut disk.settings, &key);
        keys.push(key);
    }
    disk.rename("docs/notes", "docs/diary");
    // Tine moves B to where A was.
    disk.rename("b/notes", "docs/notes");
    let moved = read(&disk, "docs/notes");
    moved.arrive(&mut disk.settings, &keys[1]);
    assert_eq!(moved.graph(&disk.settings).0, keys[1]);
    let back = read(&disk, "docs/diary");
    assert_ne!(back.graph(&disk.settings).0, keys[0], "nothing is attached");
    assert!(is_offered(&disk.settings, &back, &keys[0]));
    assert!(!is_offered(&disk.settings, &moved, &keys[0]));
    assert!(!is_offered(&disk.settings, &read(&disk, "third"), &keys[0]));
}

/// A folder number of one disk is no evidence on another.
#[cfg(target_os = "linux")]
#[test]
fn a_rename_is_followed_on_one_disk_only() {
    let mut disk = Disk::new();
    let other = tempfile::tempdir_in("/dev/shm").unwrap();
    let copy = other.path().canonicalize().unwrap().join("notes");
    let device = |path: &Path| folder_number(path).unwrap().0;
    assert_ne!(device(disk.dir.path()), device(other.path()), "two disks");
    disk.graph("docs/notes", Some(ID));
    disk.open("docs/notes");
    disk.graph("local", Some(ID));
    fs::create_dir_all(copy.join("logseq")).unwrap();
    fs::write(copy.join("logseq/tine-graph-id"), format!("{ID}\n")).unwrap();
    let there = |disk: &mut Disk, folder: &Folder| {
        // The two folders happen to have one number.
        disk.settings["graphs"][0]["folder"] = json!(folder.number.1);
        folder.graph(&disk.settings).0 == first(&disk.settings).key()
    };
    // The place alone is gone, or the folder above it too.
    for gone in ["docs/notes", "docs"] {
        disk.rename(gone, &format!("{}-away", gone.replace('/', "-")));
        assert!(!there(&mut disk, &Folder::read(&copy)));
        let local = disk.at("local");
        assert!(there(&mut disk, &Folder::read(&local)));
    }
}

/// Two devices that each made an id would have to be merged by hand. A repository above
/// the graph counts, and so does a remote that Tine cannot sync with.
#[test]
fn a_graph_under_git_with_a_remote_gets_no_id_at_its_opening() {
    let disk = Disk::new();
    let id = |path: &str| {
        let root = disk.at(path);
        let store = Store::open(&root, Default::default()).unwrap().0;
        let due = Folder::read(&root).may_get_id();
        let made = due.then(|| ensure_link_identity(&store, || {})).transpose();
        store.close();
        (made.is_ok(), root.join("logseq/tine-graph-id").exists())
    };
    disk.graph("plain", None);
    assert_eq!(id("plain"), (true, true));
    disk.graph("local", None);
    git2::Repository::init(disk.at("local")).unwrap();
    assert_eq!(id("local"), (true, true));
    disk.graph("vault/notes", None);
    let repo = git2::Repository::init(disk.at("vault")).unwrap();
    repo.remote("server", "git@example.org:me/vault.git")
        .unwrap();
    assert_eq!(id("vault/notes"), (true, false));
    // Git cannot say.
    disk.graph("broken", None);
    fs::write(disk.at("broken/.git"), "gitdir: /nowhere\n").unwrap();
    assert_eq!(id("broken"), (true, false));
}

/// A name is that of the graph with this key, or else of the graph in that folder now.
#[test]
fn a_name_belongs_to_one_graph() {
    let mut disk = Disk::new();
    for (path, id) in [("a", ID), ("b", OTHER)] {
        disk.graph(path, Some(id));
        disk.open(path);
    }
    disk.rename("a", "c");
    disk.open("c");
    disk.settings["known_graphs"] = json!([{ "path": disk.at("c") }, { "path": disk.at("b") }]);
    let of = |path: &str| {
        let path = disk.at(path).display().to_string();
        GraphKey::whose(&disk.settings, &[], |key| key.as_str() == path)
            .map(|(under, graph)| (under.0 == path, graph.key))
    };
    let a = Some((true, disk.at("a").display().to_string()));
    assert_eq!((of("a"), of("c")), (a.clone(), a));
    assert_eq!(of("b"), Some((true, disk.at("b").display().to_string())));
    assert_eq!(of("d"), None, "no graph this device knows");
}

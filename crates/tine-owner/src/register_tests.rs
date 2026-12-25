use super::*;
use serde_json::json;
use std::fs;

const ID: &str = "7b0e2c1a-5d3f-4e8a-9c41-0123456789ab";
const OTHER: &str = "11111111-2222-4333-8444-555555555555";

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

    /// Open the folder as Tine does, answering whose it is.
    fn open(&mut self, path: &str) -> String {
        let folder = Folder::read(&self.at(path));
        let (key, _) = folder.graph(&self.settings);
        arrive(&mut self.settings, &key, &folder);
        assert_eq!(folder.graph(&self.settings), (key.clone(), None));
        let key = key.as_str().to_owned();
        let base = self.at("").display().to_string();
        key.strip_prefix(&base).unwrap().to_owned()
    }

    fn place(&self, key: &str) -> String {
        let key = self.at("").display().to_string() + key;
        let mut all = written(&self.settings).into_iter();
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
            id: Ok(None),
            number: None,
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
    assert_eq!(disk.open("docs/notes"), "docs/notes//2");
    assert_eq!(disk.open("papers/diary"), "docs/notes");
    assert_eq!(written(&disk.settings).len(), 2);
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

    // The first graph is on no known place; a graph without an id is put there.
    disk.rename("b", "gone");
    disk.graph("b", None);
    assert_eq!(disk.open("b"), "b//2".to_owned());
    assert_eq!(disk.place("a"), "");
    assert_eq!(disk.open("gone"), "a");
}

/// Two devices made an id each, and the folder now has the other one.
#[test]
fn a_new_id_in_the_same_folder_is_the_same_graph() {
    let mut disk = Disk::new();
    disk.graph("notes", Some(ID));
    disk.open("notes");
    disk.graph("notes", Some(OTHER));
    assert_eq!(disk.open("notes"), "notes");
    assert_eq!(written(&disk.settings)[0].id.as_deref(), Some(OTHER));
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
    assert!(Folder::read(&disk.at("notes")).id.is_err());
    assert_eq!(disk.open("notes"), "notes");
    assert_eq!(written(&disk.settings)[0].id.as_deref(), Some(ID));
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
    assert!(!written(&disk.settings)[0].is_gone());
}

/// iOS gives the app another container, before and after the first entry.
#[test]
fn the_graph_of_an_earlier_container_keeps_its_name() {
    let prefix = if cfg!(windows) { "C:" } else { "" };
    let path = |n: &str| {
        let id = n.repeat(8) + "-1111-1111-1111-111111111111";
        format!("{prefix}/private/var/mobile/Containers/Data/Application/{id}/Documents/g")
    };
    let folder = |n: &str| Folder {
        place: path(n),
        id: Ok(None),
        number: None,
    };
    let mut settings = json!({ "known_graphs": [{ "path": path("1") }] });
    for n in ["2", "3"] {
        let (key, _) = folder(n).graph(&settings);
        assert_eq!(key.as_str(), path("1"));
        arrive(&mut settings, &key, &folder(n));
        // A new graph in the settings of a later day does not change it.
        settings["known_graphs"] = json!([]);
    }
    assert_eq!(written(&settings).len(), 1);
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
    disk.open("notes");
    assert_eq!(disk.settings["graphs"][0]["later"], json!({ "kept": true }));
}

/// The old backups of a graph are offered by the register, not by the disk.
#[test]
fn only_what_nobody_finds_is_abandoned() {
    let mut disk = Disk::new();
    disk.graph("notes", Some(ID));
    disk.open("notes");
    let key = written(&disk.settings)[0].key();
    let (origin, stored) = (key.as_str().to_owned(), key.backups());
    let asked = |settings: &Value| {
        let entry = entries(settings, Some(&origin)).find(|graph| graph.key().backups() == stored);
        entry.filter(Entry::is_gone).map(|entry| entry.called())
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

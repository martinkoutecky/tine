//! What Tine keeps for a graph, on real folders: whose it is after folders were renamed,
//! replaced or lost, and with settings that cannot be read, and what is offered to whom.
use super::old_locations::{delete_old_snapshots, old_backup_roots, OldBackups};
use super::*;
use crate::root_identity::find_orphans;
use crate::settings::{read_settings_at, settings_path_in, update_settings_at};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use tine_owner::git_autocommit as git;

const ID: &str = "7b0e2c1a-5d3f-4e8a-9c41-0123456789ab";
const OTHER: &str = "11111111-2222-4333-8444-555555555555";

struct Disk {
    _dir: tempfile::TempDir,
    base: PathBuf,
    data: PathBuf,
}

impl Disk {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let data = base.join("app");
        fs::create_dir(&data).unwrap();
        Self {
            _dir: dir,
            base,
            data,
        }
    }
    fn graph(&self, at: &str, id: Option<&str>) -> PathBuf {
        let root = self.base.join(at);
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::create_dir_all(root.join("logseq")).unwrap();
        fs::write(root.join("pages/A.md"), "- a\n").unwrap();
        if let Some(id) = id {
            fs::write(root.join("logseq/tine-graph-id"), format!("{id}\n")).unwrap();
        }
        root
    }
    fn file(&self) -> PathBuf {
        settings_path_in(&self.data)
    }
    fn settings(&self) -> Value {
        read_settings_at(&self.file()).unwrap().unwrap_or_default()
    }
    /// What `load_graph_locked` does with the settings: read, name, then one update,
    /// which a data folder that takes no file refuses.
    fn open(&self, root: &Path) -> GraphKey {
        let read = read_settings_at(&self.file());
        let folder = Folder::read(root);
        let settings = read.as_ref().ok().cloned().flatten().unwrap_or_default();
        if read.is_ok() {
            self.remember(&folder);
        }
        folder.graph(&settings).0
    }
    fn remember(&self, folder: &Folder) {
        let _ = update_settings_at(&self.file(), |json| {
            crate::settings::arrive(json, folder, folder)
        });
    }
    #[cfg(desktop)]
    fn serve(&self, at: &str) -> Result<GraphKey, String> {
        let (settings, folder) = (self.settings(), Folder::read(&self.base.join(at)));
        let (key, _) = folder.graph(&settings);
        crate::owner::settle(&self.file(), &settings, &folder, &key).map(|()| key)
    }
    fn give_up(&self, root: &Path) {
        let path = root.display().to_string();
        update_settings_at(&self.file(), |json| {
            let known = json["known_graphs"].as_array_mut().unwrap();
            known.retain(|graph| graph["path"] != path.as_str());
        })
        .unwrap();
    }
    fn text(&self, key: &GraphKey, text: &str) {
        let dir = self.data.join("drafts-v2").join(key.id());
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("vehicle"), text).unwrap();
    }
    fn has_text(&self, key: &GraphKey) -> Option<String> {
        fs::read_to_string(self.data.join("drafts-v2").join(key.id()).join("vehicle")).ok()
    }
    fn backup(&self, root: &Path, key: &GraphKey) {
        let store = Store::open(root, Default::default()).unwrap().0;
        let source = BackupSource::from_store(&store, root, key).unwrap();
        assert!(backup_into(Some(&self.data), &store, source, "", &|| false)
            .failure
            .is_none());
        store.close();
    }
    fn backups(&self, key: &GraphKey) -> usize {
        let base = self.data.join("backups").join(key.backups());
        list_backups_from_base(&base, key).len()
    }
    fn offers(&self, root: &Path, key: &GraphKey) -> Vec<crate::root_identity::Orphan> {
        find_orphans(&self.data, &self.settings(), key, &Folder::read(root))
    }
    fn old(&self, root: &Path, key: &GraphKey) -> Vec<OldBackups> {
        let backups = self.data.join("backups");
        old_backup_roots(&backups, &self.settings(), key, &Folder::read(root))
    }
    /// Presses Delete wherever it is shown.
    fn delete_old(&self, root: &Path, key: &GraphKey) {
        for old in self.old(root, key).iter().filter(|old| old.deletable) {
            delete_old_snapshots(&self.data.join("backups").join(old.graph.backups()), || {
                true
            })
            .unwrap();
        }
    }
    fn away(&self, from: &str, to: &str) {
        fs::create_dir_all(self.base.join(to).parent().unwrap()).unwrap();
        fs::rename(self.base.join(from), self.base.join(to)).unwrap();
    }
}

fn sync() -> git::GitSettings {
    git::GitSettings {
        policy: git::Policy::SyncAutomatically,
        ..Default::default()
    }
}

/// The folder is deleted and put back at the same path from a copy made before Tine
/// wrote an id (a backup, a zip, a Git clone that never had the file committed).
#[test]
fn a_graph_put_back_from_a_copy_without_the_id() {
    let d = Disk::new();
    let root = d.graph("notes", Some(ID));
    let key = d.open(&root);
    d.text(&key, "typed");
    d.backup(&root, &key);
    update_settings_at(&d.file(), |json| {
        git::settings_into_json(json, &key, sync())
    })
    .unwrap();
    d.away("notes", "trash");
    let root = d.graph("notes", None);
    let now = d.open(&root);
    assert_eq!(d.backups(&now), 1);
    assert_eq!(
        git::settings_from_json(&d.settings(), &now).policy,
        git::Policy::SyncAutomatically
    );
    assert_eq!(now, key);
}

/// Neither folder ever had an id: read-only, or synced with Git before its first good cycle.
#[test]
fn a_graph_without_an_id_is_cloned_again_at_its_place() {
    let d = Disk::new();
    let key = d.open(&d.graph("notes", None));
    d.away("notes", "trash");
    assert_eq!(d.open(&d.graph("notes", None)), key);
}

/// A file system whose folder numbers change at each mount, and a graph with no id.
#[test]
fn a_graph_without_an_id_on_a_disk_that_numbers_anew() {
    let d = Disk::new();
    let root = d.graph("stick/notes", None);
    let key = d.open(&root);
    let mut keys = vec![];
    for n in 0..3 {
        update_settings_at(&d.file(), |json| {
            for entry in json["graphs"].as_array_mut().unwrap() {
                entry["folder"] = json!(format!("{n}.0"));
            }
        })
        .unwrap();
        keys.push(d.open(&root));
    }
    assert!(keys.iter().all(|now| *now == key));
}

/// One failed read of the settings while a moved graph opens; the write after it works.
#[cfg(unix)]
#[test]
fn one_failed_read_of_the_settings() {
    use std::os::unix::fs::PermissionsExt;
    let d = Disk::new();
    let key = d.open(&d.graph("a", Some(ID)));
    d.text(&key, "typed");
    d.away("a", "b");
    let root = d.base.join("b");
    assert_eq!(d.open(&root), key);
    let mode = |mode| fs::set_permissions(d.file(), fs::Permissions::from_mode(mode)).unwrap();
    let before = d.settings();
    mode(0o000);
    let folder = Folder::read(&root);
    assert_ne!(d.open(&root), key, "it goes by the path");
    mode(0o600);
    assert_eq!(d.settings(), before);
    // The file can be read again at the end of that opening.
    d.remember(&folder);
    assert_eq!(d.settings()["graphs"][0]["key"], key.as_str());
    assert_eq!(d.open(&root), key);
}

/// The settings are cut off, a moved graph is used, the file is put right again.
#[test]
fn texts_typed_while_the_settings_were_damaged() {
    let d = Disk::new();
    let key = d.open(&d.graph("a", Some(ID)));
    d.away("a", "b");
    let root = d.base.join("b");
    d.open(&root);
    let good = fs::read_to_string(d.file()).unwrap();
    fs::write(d.file(), &good[..good.len() / 2]).unwrap();
    let during = d.open(&root);
    d.text(&during, "typed while damaged");
    fs::write(d.file(), &good).unwrap();
    assert_eq!(d.open(&root), key);
    let offers = d.offers(&root, &key);
    assert!(offers.iter().any(|offer| offer.id == during.id()));
}

/// One entry of the list is malformed, and any graph is opened.
#[test]
fn one_malformed_entry() {
    let d = Disk::new();
    let key = d.open(&d.graph("a", Some(ID)));
    d.text(&key, "typed");
    d.backup(&d.base.join("a"), &key);
    d.away("a", "b/a");
    let root = d.base.join("b/a");
    assert_eq!(d.open(&root), key);
    let other = d.graph("c/a", Some(OTHER));
    let theirs = d.open(&other);
    update_settings_at(&d.file(), |json| {
        json["graphs"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "key": 1 }))
    })
    .unwrap();
    assert_eq!(d.open(&other), theirs);
    let kept = d.settings();
    let kept = kept["graphs"].as_array().unwrap();
    assert!(kept.contains(&json!({ "key": 1 })), "it stays as it is");
    assert_eq!(d.offers(&other, &theirs), vec![]);
    assert_eq!(d.old(&other, &theirs), vec![]);
    assert_eq!(d.open(&root), key);
}

/// `notes` and its clone are both known. The original is moved away, the clone takes its name.
#[test]
fn a_clone_renamed_to_the_name_of_the_original() {
    let d = Disk::new();
    let original = d.open(&d.graph("notes", Some(ID)));
    let clone = d.open(&d.graph("clone", Some(ID)));
    d.text(&original, "typed in the original");
    d.away("notes", "archive");
    d.away("clone", "notes");
    let clone_now = d.open(&d.base.join("notes"));
    let original_now = d.open(&d.base.join("archive"));
    assert_eq!(d.has_text(&clone_now), None);
    assert_eq!((clone_now, original_now), (clone, original));
}

/// The same with the original opened first.
#[test]
fn the_same_with_the_original_opened_first() {
    let d = Disk::new();
    let original = d.open(&d.graph("notes", Some(ID)));
    let clone = d.open(&d.graph("clone", Some(ID)));
    d.away("notes", "archive");
    d.away("clone", "notes");
    let original_now = d.open(&d.base.join("archive"));
    let clone_now = d.open(&d.base.join("notes"));
    assert_eq!((clone_now, original_now), (clone, original));
}

/// A parent folder is renamed; before that graph is opened again, another graph of
/// the same folder name shows Backups and deletes the "old" ones.
#[test]
fn backups_of_a_healthy_graph_deleted_from_another() {
    let d = Disk::new();
    let root = d.graph("work/notes", Some(ID));
    let key = d.open(&root);
    d.backup(&root, &key);
    d.text(&key, "typed");
    let other = d.graph("home/notes", Some(OTHER));
    d.open(&other);
    d.away("work", "job");
    let theirs = d.open(&other);
    // Offered to be restored, by the name of the folder that is gone, and not to be deleted.
    assert_eq!(
        d.offers(&other, &theirs)[0].old_root,
        root.display().to_string()
    );
    assert_eq!(d.old(&other, &theirs)[0].called, root.display().to_string());
    d.delete_old(&other, &theirs);
    assert_eq!(d.open(&d.base.join("job/notes")), key);
    assert_eq!(d.backups(&key), 1, "the healthy graph kept its backups");
    // Given up by the user, and gone: now they can be deleted.
    d.away("job", "trash");
    d.give_up(&d.base.join("job/notes"));
    d.delete_old(&other, &theirs);
    assert_eq!(d.backups(&key), 0);
}

/// The graph is where it was; its parent cannot be entered for a moment.
#[cfg(unix)]
#[test]
fn a_place_that_cannot_be_looked_at() {
    use std::os::unix::fs::PermissionsExt;
    let d = Disk::new();
    let root = d.graph("work/notes", Some(ID));
    let key = d.open(&root);
    d.backup(&root, &key);
    d.text(&key, "typed");
    let theirs = d.open(&d.graph("home/notes", Some(OTHER)));
    let mode =
        |mode| fs::set_permissions(d.base.join("work"), fs::Permissions::from_mode(mode)).unwrap();
    mode(0o000);
    let other = d.base.join("home/notes");
    let (old, offers) = (d.old(&other, &theirs), d.offers(&other, &theirs));
    mode(0o755);
    assert_eq!((old, offers), (vec![], vec![]));
}

/// A graph new in a used folder whose settings write fails, or that only the command
/// line opened: its key is given again to the next one there.
#[test]
fn a_key_that_was_never_written_is_given_twice() {
    let d = Disk::new();
    let first = d.open(&d.graph("notes", Some(ID)));
    d.away("notes", "first");
    let root = d.graph("notes", Some(OTHER));
    let second = Folder::read(&root).graph(&d.settings()).0; // `tine serve`
    d.text(&second, "typed in the second");
    d.away("notes", "second");
    let third = d.open(&d.graph("notes", Some("22222222-2222-4222-8222-222222222222")));
    assert_eq!(d.has_text(&third), None);
    assert!(first != second && second != third && first != third);
}

/// The data folder takes no file: nothing changes hands, now or later.
#[cfg(unix)]
#[test]
fn a_read_only_data_folder() {
    use std::os::unix::fs::PermissionsExt;
    let d = Disk::new();
    let key = d.open(&d.graph("a", Some(ID)));
    d.away("a", "b");
    let new = d.graph("a", Some(OTHER));
    let mode = |mode| fs::set_permissions(&d.data, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    for _ in 0..2 {
        assert_eq!(d.open(&d.base.join("b")), key);
        assert_ne!(d.open(&new), key);
    }
    mode(0o755);
    assert_ne!(d.open(&new), key);
    assert_eq!(d.open(&d.base.join("b")), key);
}

/// An older Tine took a backup and kept a text under the name of the folder's path, in a
/// graph that has another key. They are offered in that graph and in no other.
#[test]
fn what_an_older_tine_kept_in_a_renamed_graph_is_offered_there() {
    let d = Disk::new();
    let key = d.open(&d.graph("g/notes", Some(ID)));
    let other = d.graph("h/notes", Some(OTHER));
    let theirs = d.open(&other);
    d.away("g/notes", "k/diary");
    let root = d.base.join("k/diary");
    assert_eq!(d.open(&root), key);
    let by_path = Folder::read(&root).graph(&Value::Null).0;
    assert_ne!(by_path, key);
    d.text(&by_path, "typed in the older Tine");
    d.backup(&root, &by_path);
    let place = root.display().to_string();
    let offers = d.offers(&root, &key);
    assert_eq!(
        (&offers[0].id, &offers[0].old_root),
        (&by_path.id(), &place)
    );
    let old = d.old(&root, &key);
    assert_eq!((&old[0].called, old[0].deletable), (&place, false));
    assert_eq!(d.offers(&other, &theirs), vec![]);
    assert_eq!(d.old(&other, &theirs), vec![]);
}

/// Nobody can say whose a store is when the settings were lost: it waits for its folder.
#[test]
fn a_store_nobody_can_name_is_not_offered_and_waits_for_its_folder() {
    let d = Disk::new();
    let root = d.graph("work/notes", Some(ID));
    let key = d.open(&root);
    d.text(&key, "typed");
    let other = d.graph("home/notes", Some(OTHER));
    fs::write(d.file(), "").unwrap();
    let theirs = d.open(&other);
    assert_eq!(d.offers(&other, &theirs), vec![]);
    let again = d.open(&root);
    assert_eq!(d.has_text(&again).as_deref(), Some("typed"));
}

/// A renamed outside, B with its own id at A's old path: nobody knows where A is. Its
/// things are offered neither in B nor in a third graph, and A has them when it is opened.
#[test]
fn a_graph_whose_old_place_another_one_took() {
    let d = Disk::new();
    let root = d.graph("work/notes", Some(ID));
    let key = d.open(&root);
    d.text(&key, "typed");
    d.backup(&root, &key);
    d.away("work/notes", "work/diary");
    let theirs = d.open(&d.graph("work/notes", Some(OTHER)));
    let third = d.graph("home/notes", Some("22222222-2222-4222-8222-222222222222"));
    let thirds = d.open(&third);
    d.give_up(&root);
    for (at, graph) in [(&root, &theirs), (&third, &thirds)] {
        assert_eq!(d.offers(at, graph), vec![]);
        assert_eq!(d.old(at, graph), vec![]);
        d.delete_old(at, graph);
    }
    let elsewhere = d.settings();
    assert_eq!(d.open(&d.base.join("work/diary")), key);
    assert_eq!(
        (d.has_text(&key).as_deref(), d.backups(&key)),
        (Some("typed"), 1)
    );

    // Instead of that, A comes back from another disk, under another name: only its id
    // agrees. It is offered both, and neither can be deleted there.
    d.away("work/diary", "lost");
    let back = d.graph("back/journal", Some(ID));
    fs::write(d.file(), elsewhere.to_string()).unwrap();
    let copy = d.open(&back);
    assert_ne!(copy, key);
    assert_eq!(d.offers(&back, &copy)[0].id, key.id());
    let old = d.old(&back, &copy);
    assert_eq!(
        (&old[0].graph, old[0].deletable, old.len()),
        (&key, false, 1)
    );
}

/// Two copied iPhone backups side by side on a desktop, whose paths differ only in the
/// container's id. Both folders are there, so they are two graphs, whether the second has
/// the same id or none, and whether the first is in the register or an earlier Tine knew it.
#[cfg(not(target_os = "ios"))]
#[test]
fn two_copied_iphone_containers_on_a_desktop_are_two_graphs() {
    for id in [Some(ID), None] {
        for registered in [true, false] {
            let d = Disk::new();
            let at = |n: &str| {
                let container = n.repeat(8) + "-1111-1111-1111-111111111111";
                format!("Containers/Data/Application/{container}/Documents/Notes")
            };
            let first = d.graph(&at("1"), Some(ID));
            let key = d.open(&first);
            d.text(&key, "typed");
            d.backup(&first, &key);
            if !registered {
                update_settings_at(&d.file(), |json| json["graphs"] = json!([])).unwrap();
            }
            let second = d.graph(&at("2"), id);
            let copy = d.open(&second);
            assert_ne!(copy, key, "{id:?} {registered}");
            assert_eq!((d.has_text(&copy), d.backups(&copy)), (None, 0));
            assert!(!copy.is_stated_by(key.as_str()));
            assert_eq!(d.offers(&second, &copy), vec![]);
            assert_eq!(d.old(&second, &copy), vec![]);
            assert_eq!(d.open(&first), key);
            assert_eq!(d.has_text(&key).as_deref(), Some("typed"));
            assert_eq!(d.backups(&key), 1);
        }
    }
}

/// B lives elsewhere and its first path is its name for good. A, renamed to that path,
/// never gets B's things from `tine serve`, also when the settings take no write.
#[cfg(all(unix, not(any(target_os = "ios", target_os = "android"))))]
#[test]
fn the_command_line_where_another_graph_got_its_name() {
    use std::os::unix::fs::PermissionsExt;
    let d = Disk::new();
    let b = d.open(&d.graph("b", Some(OTHER)));
    d.away("b", "elsewhere");
    assert_eq!(d.open(&d.base.join("elsewhere")), b);
    d.open(&d.graph("a", Some(ID)));
    d.away("a", "b");
    let mode = |mode| fs::set_permissions(&d.data, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    let served = d.serve("b");
    mode(0o755);
    assert!(served.is_err(), "{served:?}");
}

/// A graph that only the command line uses is known from then on, and stays out of the
/// list of graphs. Settings that take no write do not keep it from being served.
#[cfg(all(unix, not(any(target_os = "ios", target_os = "android"))))]
#[test]
fn the_command_line_in_a_graph_the_app_never_opened() {
    use std::os::unix::fs::PermissionsExt;
    let d = Disk::new();
    let other = d.graph("c", Some(OTHER));
    let theirs = d.open(&other);
    let served = d.graph("a", None);
    let mode = |mode| fs::set_permissions(&d.data, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    let unwritten = d.serve("a");
    mode(0o755);
    let key = d.serve("a").unwrap();
    assert_eq!(unwritten, Ok(key.clone()));
    d.text(&key, "typed");
    let listed = || {
        let folder = Folder::read(&other);
        crate::root_identity::elsewhere::listed(&d.data, &d.settings(), &theirs, &folder)
    };
    assert_eq!(listed(), vec![]);
    assert_eq!(d.settings()["known_graphs"].as_array().unwrap().len(), 1);
    assert_eq!(d.settings()["last_graph_path"], other.display().to_string());
    fs::remove_dir_all(&served).unwrap();
    assert_eq!(listed()[0].name.as_deref(), Some("a"));
}

/// `tine serve` in a renamed graph writes its place first, so that no other graph is
/// offered the texts it works on. When it cannot, nothing is
/// served.
#[cfg(all(unix, not(any(target_os = "ios", target_os = "android"))))]
#[test]
fn the_command_line_in_a_renamed_graph() {
    use std::os::unix::fs::PermissionsExt;
    for writable in [true, false] {
        for taken in [false, true] {
            let d = Disk::new();
            let key = d.open(&d.graph("a", Some(ID)));
            d.text(&key, "typed");
            let other = d.graph("c", Some(OTHER));
            let theirs = d.open(&other);
            d.away("a", "b");
            if taken {
                let third = "22222222-2222-4222-8222-222222222222";
                d.open(&d.graph("a", Some(third)));
            }
            let mode = |mode| {
                fs::set_permissions(&d.data, fs::Permissions::from_mode(mode)).unwrap();
            };
            let before = fs::read(d.file()).unwrap();
            mode(if writable { 0o755 } else { 0o555 });
            let served = d.serve("b");
            mode(0o755);
            if writable {
                assert_eq!(served, Ok(key));
                assert_eq!(d.offers(&other, &theirs), vec![]);
                // Once: the next start finds it there and writes nothing.
                let written = fs::read(d.file()).unwrap();
                d.open(&other);
                let before = fs::read(d.file()).unwrap();
                assert_ne!(before, written);
                assert_eq!(d.serve("b"), served);
                assert_eq!(fs::read(d.file()).unwrap(), before);
            } else {
                assert!(served.unwrap_err().contains("renamed"));
                assert_eq!(fs::read(d.file()).unwrap(), before);
                assert_eq!(
                    d.offers(&other, &theirs).len(),
                    usize::from(!taken),
                    "rule E offers what it left"
                );
            }
        }
    }
}

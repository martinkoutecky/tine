use super::*;
use crate::root_identity::tests::{graph_with_id, kept, open, ID};
use crate::root_identity::{find_orphans, Orphan};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

const TEXT: &str = "* typed :tag:\n  :PROPERTIES:\n";

struct Device {
    data: tempfile::TempDir,
    _dir: tempfile::TempDir,
    base: PathBuf,
    settings: Value,
    /// The graph that is open.
    here: GraphKey,
}

impl Device {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(dir.path()).unwrap();
        let mut settings = json!({});
        fs::create_dir(base.join("here")).unwrap();
        let here = open(&mut settings, &base.join("here"));
        let data = tempfile::tempdir().unwrap();
        Self {
            data,
            _dir: dir,
            base,
            settings,
            here,
        }
    }

    /// A graph that was opened, with a text waiting in a box and a damaged page record.
    fn graph(&mut self, name: &str) -> GraphKey {
        fs::create_dir(self.base.join(name)).unwrap();
        let key = open(&mut self.settings, &self.base.join(name));
        kept(self.data.path(), &key);
        self.box_text(&key, "a.json", TEXT);
        key
    }

    fn box_text(&self, key: &GraphKey, file: &str, text: &str) {
        let dir = self.data.path().join("kept-text").join(key.id());
        fs::create_dir_all(&dir).unwrap();
        let stored = json!({ "version": 1, "rev": "r", "at": 1, "text": text,
            "place": { "kind": "capture", "title": "Plan" } });
        fs::write(dir.join(file), stored.to_string()).unwrap();
    }

    fn folder(&self) -> Folder {
        Folder::read(&self.base.join("here"))
    }

    fn listed(&self) -> Vec<Elsewhere> {
        listed(self.data.path(), &self.settings, &self.here, &self.folder())
    }

    fn ids(&self) -> Vec<String> {
        self.listed().into_iter().map(|graph| graph.id).collect()
    }

    /// Whose texts the notice offers.
    fn offers(&self) -> Vec<Orphan> {
        find_orphans(self.data.path(), &self.settings, &self.here, &self.folder())
    }

    fn read(&self, key: &GraphKey) -> ElsewhereTexts {
        let graph = self.listed().into_iter().find(|g| g.id == key.id());
        texts(self.data.path(), graph.unwrap())
    }

    /// Every file under the app folder, with its bytes.
    fn app_folder(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut dirs = vec![self.data.path().to_path_buf()];
        let mut files = vec![];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                } else {
                    files.push((path.clone(), fs::read(path).unwrap()));
                }
            }
        }
        files.sort();
        files
    }
}

#[test]
fn every_graph_that_is_not_here_is_listed_and_no_other() {
    let mut device = Device::new();
    assert_eq!(device.listed(), vec![]);
    let gone = device.graph("gone");
    let there = device.graph("there");
    // Off the list of graphs, and its folder still there.
    device.settings["known_graphs"] = json!([]);
    assert_eq!(device.ids(), Vec::<String>::new());

    // Another graph stands in its place.
    let replaced = device.base.join("replaced");
    graph_with_id(&replaced, ID);
    let old = open(&mut device.settings, &replaced);
    device.box_text(&old, "a.json", TEXT);
    fs::rename(&replaced, device.base.join("moved-away")).unwrap();
    graph_with_id(&replaced, "11111111-2222-4333-8444-555555555555");
    let next = open(&mut device.settings, &replaced);
    assert_ne!(next, old);

    // A graph Tine cannot name.
    let unnamed = crate::state::first_key(Path::new("/nowhere/lost"));
    kept(device.data.path(), &unnamed);
    fs::rename(device.base.join("gone"), device.base.join("unplugged")).unwrap();

    let mut expected = vec![gone.id(), old.id(), unnamed.id()];
    expected.sort();
    assert_eq!(device.ids(), expected);
    assert!(device.listed().iter().all(|graph| graph.missing));
    let named = |key: &GraphKey| {
        let found = device.listed().into_iter().find(|g| g.id == key.id());
        found.map(|g| (g.name, g.folder)).unwrap()
    };
    let at = |name: &str| Some(device.base.join(name).display().to_string());
    assert_eq!(named(&gone), (Some("gone".into()), at("gone")));
    assert_eq!(named(&old), (Some("replaced".into()), at("replaced")));
    assert_eq!(named(&unnamed), (None, None));

    // The drive is back.
    fs::rename(device.base.join("unplugged"), device.base.join("gone")).unwrap();
    assert!(!device.ids().contains(&gone.id()));
    assert!(!device.ids().contains(&there.id()));
}

#[test]
fn the_texts_are_read_as_typed_and_nothing_changes() {
    let mut device = Device::new();
    let gone = device.graph("gone");
    fs::remove_dir(device.base.join("gone")).unwrap();
    let before = device.app_folder();

    let read = device.read(&gone);

    assert_eq!(read.texts.len(), 2);
    assert_eq!(read.texts[0].text.as_deref(), Some(TEXT));
    assert_eq!(read.texts[0].place["title"], "Plan");
    let damaged = read.texts[1].unreadable.as_deref().unwrap();
    assert!(damaged.ends_with("vehicle"), "{damaged}");
    assert_eq!(device.app_folder(), before);
}

/// The texts are listed while another graph stands in the place, opened or not, and no
/// longer once the graph's own folder is back there, also when nobody opened it yet.
#[test]
fn texts_are_listed_while_another_graph_is_in_the_place() {
    const NEXT: &str = "11111111-2222-4333-8444-555555555555";
    let mut device = Device::new();
    let place = device.base.join("place");
    let away = device.base.join("away");
    graph_with_id(&place, ID);
    let key = open(&mut device.settings, &place);
    device.box_text(&key, "a.json", TEXT);
    assert_eq!(device.ids(), Vec::<String>::new());
    fs::rename(&place, &away).unwrap();
    graph_with_id(&place, NEXT);
    assert_eq!(device.ids(), [key.id()]);
    let next = open(&mut device.settings, &place);
    assert_ne!(next, key);
    assert_eq!(device.ids(), [key.id()]);
    assert_eq!(
        device.listed()[0].remind,
        None,
        "no notice offers them here"
    );
    fs::rename(&place, device.base.join("aside")).unwrap();
    fs::rename(&away, &place).unwrap();
    assert_eq!(device.ids(), Vec::<String>::new());
}

/// The user's word ends the notice for one graph, and brings it back. Its texts stay listed.
#[test]
fn a_reminder_is_ended_for_one_graph_and_can_come_back() {
    let mut device = Device::new();
    let (gone, other) = (device.graph("gone"), device.graph("other"));
    fs::remove_dir(device.base.join("gone")).unwrap();
    fs::remove_dir(device.base.join("other")).unwrap();
    let before = device.app_folder();
    let offered = |device: &Device| -> Vec<_> {
        device
            .offers()
            .into_iter()
            .map(|orphan| orphan.id)
            .collect()
    };
    let reminds = |device: &Device| -> Vec<_> {
        let listed = device.listed().into_iter();
        listed
            .map(|graph| (graph.id, graph.missing, graph.remind))
            .collect()
    };
    assert_eq!(offered(&device), [gone.id(), other.id()]);
    for _twice in 0..2 {
        set_reminder(&mut device.settings, &gone.id(), false);
        assert_eq!(offered(&device), [other.id()]);
        let listed = [
            (gone.id(), true, Some(false)),
            (other.id(), true, Some(true)),
        ];
        assert_eq!(reminds(&device), listed);
    }
    assert_eq!(device.read(&gone).texts.len(), 2);
    set_reminder(&mut device.settings, &gone.id(), true);
    assert_eq!(offered(&device), [gone.id(), other.id()]);
    assert_eq!(device.app_folder(), before);
}

/// What cannot be listed is named, and hides neither the graph's other texts nor another's.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_read_hides_no_other() {
    let mut device = Device::new();
    let (closed, other) = (device.graph("closed"), device.graph("other"));
    for name in ["closed", "other"] {
        fs::remove_dir(device.base.join(name)).unwrap();
    }
    let unreadable = |device: &Device| -> Vec<String> {
        let texts = device.read(&closed).texts.into_iter();
        texts.filter_map(|text| text.unreadable).collect()
    };
    // A link that leads nowhere to go: listing it fails, for root too.
    let stand_in = |store: &str| {
        let dir = device.data.path().join(store).join(closed.id());
        fs::remove_dir_all(&dir).unwrap();
        std::os::unix::fs::symlink(&dir, &dir).unwrap();
        dir.display().to_string()
    };
    let boxes = stand_in("kept-text");
    assert_eq!(unreadable(&device).last(), Some(&boxes));
    assert_eq!(unreadable(&device).len(), 2);
    assert_eq!(device.read(&other).texts[0].text.as_deref(), Some(TEXT));
    let quarantine = device.data.path().join("drafts-v2").join(closed.id());
    let quarantine = quarantine.join("unreadable");
    std::os::unix::fs::symlink(&quarantine, &quarantine).unwrap();
    assert_eq!(unreadable(&device).len(), 3);
}

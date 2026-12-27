use super::*;
use crate::root_identity::tests::{graph_with_id, kept, open, ID};
use crate::root_identity::{find_orphans, HELD};
use serde_json::{json, Value};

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

    fn read(&self, key: &GraphKey) -> ElsewhereTexts {
        let graph = self.listed().into_iter().find(|g| g.id == key.id());
        texts(self.data.path(), graph.unwrap()).unwrap()
    }

    fn throw_away(&self, key: &GraphKey, files: &[String], held: bool) -> Result<bool, String> {
        let folder = self.folder();
        let (data, settings) = (self.data.path(), &self.settings);
        // The folder that is claimed is the graph's own last one.
        let claim = |place: Option<&Path>| {
            assert_eq!(place.and_then(Path::file_name), Some("gone".as_ref()));
            held.then(|| Err(HELD.into())).unwrap_or(Ok(()))
        };
        throw_away(data, settings, &self.here, &folder, &key.id(), files, claim)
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

    assert_eq!(read.files.len(), 2);
    assert_eq!(read.texts.len(), 2);
    assert_eq!(read.texts[0].text.as_deref(), Some(TEXT));
    assert_eq!(read.texts[0].place["title"], "Plan");
    let damaged = read.texts[1].unreadable.as_deref().unwrap();
    assert!(damaged.ends_with("vehicle"), "{damaged}");
    assert_eq!(device.app_folder(), before);
}

#[test]
fn throwing_away_removes_what_was_shown_and_nothing_else() {
    let mut device = Device::new();
    let gone = device.graph("gone");
    let other = device.graph("other");
    fs::remove_dir(device.base.join("gone")).unwrap();
    fs::remove_dir(device.base.join("other")).unwrap();
    let shown = device.read(&gone).files;
    let before = device.app_folder();

    // Held by a window of this process, or by another Tine.
    assert_eq!(device.throw_away(&gone, &shown, true), Err(HELD.into()));
    // The folder is back.
    fs::create_dir(device.base.join("gone")).unwrap();
    assert_eq!(device.throw_away(&gone, &shown, false), Err(BACK.into()));
    assert_eq!(device.app_folder(), before);
    fs::remove_dir(device.base.join("gone")).unwrap();

    // A text that came later, and one that changed since, stay.
    device.box_text(&gone, "b.json", "later");
    device.box_text(&gone, "a.json", "typed on");
    assert_eq!(device.throw_away(&gone, &shown, false), Ok(false));
    let left = device.read(&gone);
    let texts: Vec<_> = left
        .texts
        .iter()
        .filter_map(|t| t.text.as_deref())
        .collect();
    assert_eq!(texts.len(), 2);
    assert!(texts.contains(&"later") && texts.contains(&"typed on"));

    assert_eq!(device.throw_away(&gone, &left.files, false), Ok(true));
    assert_eq!(device.ids(), vec![other.id()]);
    let offered = find_orphans(
        device.data.path(),
        &device.settings,
        &device.here,
        &device.folder(),
    );
    assert_eq!(offered.len(), 1, "the other graph's texts are kept");
}

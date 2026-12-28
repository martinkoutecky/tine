//! Live config under the writer. Only external reads can reject a baseline.
use super::*;
use crate::model::{config_of_read, memory_graph::CONFIG_FILE, read_config_file};
use std::{borrow::Cow, io};

/// `last` is the stamp of the last reading taken in. One reading
/// (`read_config_file`) gives what is remembered, announced and installed.
pub(super) struct Observation {
    last: Option<Stamp>,
    from_file: bool,
}

pub(super) struct Change {
    pub(super) build_changed: bool,
    pub(super) file: (FileId, ChangeKind, Option<FileRev>),
}

impl Observation {
    /// From the reading the graph opened with.
    pub(super) fn start(last: Option<Stamp>) -> Mutex<Self> {
        let from_file = last.is_some();
        Mutex::new(Self { last, from_file })
    }

    fn install(
        &mut self,
        core: &Core,
        path: &Path,
        text: io::Result<Cow<str>>,
    ) -> Result<bool, LoadError> {
        let read = config_of_read(&core.graph.source, path, text, self.from_file);
        let Some((config, problem, source)) = read else {
            return Ok(false);
        };
        self.from_file |= source.is_some();
        let reload = core.graph.reload_config(config.clone());
        let rebuild = reload.map_err(|e| LoadError::Failed {
            reason: e.to_string(),
        })?;
        let mut state = ConfigState::of(&core.graph, Arc::new(config), problem);
        state.source = source;
        *core.config.write().unwrap() = state;
        Ok(rebuild)
    }
}

impl Core {
    pub(super) fn config_entry(&self) -> Option<(PathBuf, Stamp)> {
        let path = self.graph.root.join(CONFIG_FILE);
        stamp(&path).map(|s| (path, s))
    }

    pub(super) fn restore_config(&self, path: &Path, rev: Option<&FileRev>) -> bool {
        if path != self.graph.root.join(CONFIG_FILE) {
            return false;
        }
        self.commit_config(path, rev);
        true
    }

    /// Take in the file whose revision `rev` the caller announces. `false`: the
    /// file is another one by now, and is left for the next check to announce.
    pub(super) fn commit_config(&self, path: &Path, rev: Option<&FileRev>) -> bool {
        let mut state = self.observation.lock().unwrap();
        let (current, text) = read_config_file(&self.graph.source, path);
        if current.as_ref().and_then(Stamp::rev) != rev {
            return false;
        }
        let _ = state.install(self, path, text);
        state.last = current;
        true
    }

    pub(super) fn check_config(&self, trigger: DiffTrigger) -> Result<Option<Change>, LoadError> {
        let path = self.graph.root.join(CONFIG_FILE);
        let mut state = self.observation.lock().unwrap();
        let old = state.last.as_ref();
        let (mut current, mut text) = read_config_file(&self.graph.source, &path);
        // Another program may be replacing the file: look once more.
        if old.is_some() && current.as_ref().and_then(Stamp::rev).is_none() {
            (current, text) = read_config_file(&self.graph.source, &path);
        }
        let Some((kind, rev)) = byte_change(old, current.as_ref()) else {
            state.last = current;
            return Ok(None);
        };
        let build_changed = match state.install(self, &path, text) {
            Ok(changed) => changed,
            // A caller that asked is told; a background cycle keeps the config
            // it has and goes on.
            Err(e)
                if matches!(
                    trigger,
                    DiffTrigger::Rescan
                        | DiffTrigger::Recovery
                        | DiffTrigger::Rebuild
                        | DiffTrigger::Bytes
                ) =>
            {
                return Err(e)
            }
            Err(_) => return Ok(None),
        };
        state.last = current;
        let file = (FileId::from(CONFIG_FILE.to_owned()), kind, rev);
        Ok(Some(Change {
            build_changed,
            file,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{OpenOptions, Store};

    fn fake_stamp(rev: Option<&[u8]>) -> Stamp {
        Stamp {
            modified: None,
            len: 0,
            identity: 0,
            changed: 0,
            rev: rev.map(FileRev::from_bytes),
        }
    }

    fn temp_graph(tag: &str) -> PathBuf {
        let root = crate::test_support::fresh_dir(&format!("tine-watch-config-{tag}-"));
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::create_dir_all(root.join("journals")).unwrap();
        fs::create_dir_all(root.join("logseq")).unwrap();
        root
    }

    #[test]
    fn byte_change_and_checked_stamp_rules() {
        let hashless = fake_stamp(None);
        let rev_a = fake_stamp(Some(b"a"));
        let rev_b = fake_stamp(Some(b"b"));

        // Absent and hashless compare equal and yield no event.
        assert_eq!(byte_change(None, None), None);
        assert_eq!(byte_change(None, Some(&hashless)), None);
        assert_eq!(byte_change(Some(&hashless), None), None);
        assert_eq!(byte_change(Some(&hashless), Some(&hashless)), None);
        assert_eq!(byte_change(Some(&rev_a), Some(&rev_a)), None);

        // Differing revisions classify by stamp presence and carry the new rev.
        assert_eq!(
            byte_change(None, Some(&rev_a)),
            Some((ChangeKind::Created, Some(FileRev::from_bytes(b"a"))))
        );
        assert_eq!(
            byte_change(Some(&rev_a), None),
            Some((ChangeKind::Removed, None))
        );
        assert_eq!(
            byte_change(Some(&rev_a), Some(&rev_b)),
            Some((ChangeKind::Modified, Some(FileRev::from_bytes(b"b"))))
        );
        assert_eq!(
            byte_change(Some(&rev_a), Some(&hashless)),
            Some((ChangeKind::Modified, None))
        );
        assert_eq!(
            byte_change(Some(&hashless), Some(&rev_a)),
            Some((ChangeKind::Modified, Some(FileRev::from_bytes(b"a"))))
        );

        // checked_stamp retries once on absence after presence, and not on absence after absence.
        let root = temp_graph("checked-stamp");
        let missing = root.join(CONFIG_FILE);
        let before = STAMPS_BY_PATH.with(|c| c.get());
        assert!(checked_stamp(&missing, None).is_none());
        assert_eq!(STAMPS_BY_PATH.with(|c| c.get()) - before, 1);

        let before = STAMPS_BY_PATH.with(|c| c.get());
        assert!(checked_stamp(&missing, Some(&rev_a)).is_none());
        assert_eq!(STAMPS_BY_PATH.with(|c| c.get()) - before, 2);

        fs::write(&missing, "{}\n").unwrap();
        let before = STAMPS_BY_PATH.with(|c| c.get());
        let present = checked_stamp(&missing, None);
        assert!(present.as_ref().and_then(Stamp::rev).is_some());
        assert_eq!(STAMPS_BY_PATH.with(|c| c.get()) - before, 1);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn commit_config_and_restore_remember_what_they_read() {
        let root = fs::canonicalize(temp_graph("commit")).unwrap();
        let config_path = root.join(CONFIG_FILE);
        fs::write(&config_path, "{:favorites [\"A\"]}\n").unwrap();
        fs::write(root.join("blocker"), b"file").unwrap();

        let (store, _, _) = Store::open(
            &root,
            OpenOptions {
                watch: WatchMode::Poll,
                ..OpenOptions::default()
            },
        )
        .unwrap();
        store.whole_graph().unwrap();
        // The test writes the file in place, which the poller may read half-written.
        store.watch.stop_background_for_test();
        let core = &store.watch.core;

        // An own commit reads the file once and stamps nothing by path.
        let new_bytes = b"{:favorites [\"B\"]}\n";
        fs::write(&config_path, new_bytes).unwrap();
        let supplied = FileRev::from_bytes(new_bytes);
        let remembered = || {
            let state = core.observation.lock().unwrap();
            state.last.as_ref().and_then(Stamp::rev).cloned()
        };
        let hashes_before = STAMP_HASHES.with(|c| c.get());
        let stats_before = STAMPS_BY_PATH.with(|c| c.get());
        assert!(core.commit_config(&config_path, Some(&supplied)));
        assert_eq!(STAMP_HASHES.with(|c| c.get()) - hashes_before, 0);
        assert_eq!(STAMPS_BY_PATH.with(|c| c.get()) - stats_before, 0);
        assert_eq!(store.config().favorites, ["B"]);
        assert_eq!(remembered(), Some(supplied));

        // Even on layout refusal, commit_config still remembers what it read.
        let refused = "{:pages-directory \"blocker/sub\"}\n";
        fs::write(&config_path, refused).unwrap();
        let refused = FileRev::from_bytes(refused.as_bytes());
        assert!(core.commit_config(&config_path, Some(&refused)));
        assert_eq!(store.config().favorites, ["B"]);
        assert_eq!(remembered(), Some(refused));

        // restore_config ignores non-config paths and takes the restored file in.
        assert!(!core.restore_config(&root.join("pages/Other.md"), None));
        let restored = "{:favorites [\"C\"]}\n";
        fs::write(&config_path, restored).unwrap();
        let restored = FileRev::from_bytes(restored.as_bytes());
        assert!(core.restore_config(&config_path, Some(&restored)));
        assert_eq!(store.config().favorites, ["C"]);
        assert_eq!(remembered(), Some(restored));

        // Own mismatch enters the raced branch without advancing the config observation.
        let id = FileId::from(CONFIG_FILE.to_owned());
        let stale_rev = FileRev::from_bytes(b"{:favorites [\"stale\"]}\n");
        let raced = core.note_own(&[(id, Some(stale_rev))], &HashMap::new());
        assert!(raced.contains(&config_path));

        store.close();
        fs::remove_dir_all(root).unwrap();
    }

    /// A settings file written by another program while a restore takes the
    /// restored one in is in force after the next check.
    #[test]
    fn a_config_written_while_a_restore_reads_it_is_not_missed() {
        let root = fs::canonicalize(temp_graph("restore-race")).unwrap();
        let path = root.join(CONFIG_FILE);
        fs::write(&path, "{:favorites [\"A\"]}\n").unwrap();
        let (store, _, _) = Store::open(&root, OpenOptions::default()).unwrap();
        store.whole_graph().unwrap();
        store.watch.stop_background_for_test();
        let core = &store.watch.core;
        fs::write(&path, "{:favorites [\"B\"]}\n").unwrap();
        let restored = FileRev::from_bytes(b"{:favorites [\"B\"]}\n");
        std::thread::scope(|scope| {
            // Holds the restore between its read of the file and its end.
            let served = core.config.read().unwrap();
            scope.spawn(|| core.restore_config(&path, Some(&restored)));
            while core.graph.current_config().favorites != ["B"] {
                std::thread::yield_now();
            }
            fs::write(&path, "{:favorites [\"C\"]}\n").unwrap();
            drop(served);
        });
        store.refresh(crate::Depth::Stamps).unwrap();
        assert_eq!(store.config().favorites, ["C"]);
        store.close();
        fs::remove_dir_all(root).unwrap();
    }

    /// Another program writes the file, in place, while Tine reads it next.
    fn write_during_next_read(path: &Path, text: &'static str) {
        let path = path.to_owned();
        crate::model::READ_PARSE_BYTES_HOOK.with(|hook| {
            *hook.borrow_mut() = Some(Box::new(move || fs::write(path, text).unwrap()));
        });
    }

    fn open_without_watcher(root: &Path) -> Store {
        let (store, _, _) = Store::open(root, OpenOptions::default()).unwrap();
        store.whole_graph().unwrap();
        store.watch.stop_background_for_test();
        store
    }

    /// What is announced and remembered is what was read: a file written while
    /// Tine looks, and then put back, is in force as it is in the end.
    #[test]
    fn a_config_written_while_a_check_reads_it_is_announced_as_read() {
        let root = fs::canonicalize(temp_graph("check-race")).unwrap();
        let path = root.join(CONFIG_FILE);
        let (b, c) = ("{:favorites [\"B\"]}\n", "{:favorites [\"C\"]}\n");
        fs::write(&path, "{:favorites [\"A\"]}\n").unwrap();
        let store = open_without_watcher(&root);
        let subscription = store.subscribe();
        fs::write(&path, b).unwrap();
        write_during_next_read(&path, c);
        store.refresh(crate::Depth::Stamps).unwrap();
        assert_eq!(store.config().favorites, ["C"]);
        let announced = subscription.try_recv().unwrap().unwrap().files;
        fs::write(&path, b).unwrap();
        store.refresh(crate::Depth::Stamps).unwrap();
        assert_eq!(store.config().favorites, ["B"]);
        assert_eq!(announced[0].2, Some(FileRev::from_bytes(c.as_bytes())));
        store.close();
        fs::remove_dir_all(root).unwrap();
    }

    /// The same around Tine's own write: the saved setting stays in force.
    #[test]
    fn a_config_written_while_a_save_reads_it_back_does_not_stay_in_force() {
        let root = fs::canonicalize(temp_graph("own-race")).unwrap();
        let path = root.join(CONFIG_FILE);
        let saved = "{:favorites [\"B\"]}\n";
        fs::write(&path, "{:favorites [\"A\"]}\n").unwrap();
        let store = open_without_watcher(&root);
        fs::write(&path, saved).unwrap();
        write_during_next_read(&path, "{:favorites [\"C\"]}\n");
        let own = [(
            FileId::from(CONFIG_FILE.to_owned()),
            Some(FileRev::from_bytes(saved.as_bytes())),
        )];
        let raced = store.watch.core.note_own(&own, &HashMap::new());
        fs::write(&path, saved).unwrap();
        store.refresh(crate::Depth::Stamps).unwrap();
        assert_eq!(store.config().favorites, ["B"]);
        assert!(
            raced.contains(&path),
            "the other program's text is looked at"
        );
        store.close();
        fs::remove_dir_all(root).unwrap();
    }

    /// A file delivered between the open's reading and the watcher's start.
    #[test]
    fn a_config_written_while_the_graph_opens_is_not_missed() {
        let root = fs::canonicalize(temp_graph("open-race")).unwrap();
        let path = root.join(CONFIG_FILE);
        fs::write(&path, "{:favorites [\"A\"]}\n").unwrap();
        let graph = Arc::new(crate::model::Graph::open(&root));
        fs::write(&path, "{:favorites [\"B\"]}\n").unwrap();
        let store = Store::from_graph_for_tests(graph);
        store.watch.stop_background_for_test();
        store.refresh(crate::Depth::Stamps).unwrap();
        assert_eq!(store.config().favorites, ["B"]);
        store.close();
        fs::remove_dir_all(root).unwrap();
    }
}

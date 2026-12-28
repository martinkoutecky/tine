//! Live config under the writer. Only external reads can reject a baseline.
use super::*;
use crate::model::{memory_graph::CONFIG_FILE, read_config_at, FileSource};

pub(super) struct Observation {
    last: Option<Stamp>,
    from_file: bool,
}

pub(super) struct Change {
    pub(super) build_changed: bool,
    pub(super) file: (FileId, ChangeKind, Option<FileRev>),
}

impl Observation {
    pub(super) fn start(root: &Path) -> Mutex<Self> {
        let last = stamp(&root.join(CONFIG_FILE));
        let from_file = last.is_some();
        Mutex::new(Self { last, from_file })
    }

    fn install(&mut self, core: &Core, path: &Path) -> Result<bool, LoadError> {
        let read = read_config_at(&FileSource::Disk, path, self.from_file);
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

    pub(super) fn restore_config(&self, path: &Path) -> bool {
        if path != self.graph.root.join(CONFIG_FILE) {
            return false;
        }
        self.commit_config(path, stamp(path));
        true
    }

    // `observed` is older than the reading it stands for, as in `check_config`: a
    // write between the two is found by the next check, never taken as read.
    pub(super) fn commit_config(&self, path: &Path, observed: Option<Stamp>) {
        let mut state = self.observation.lock().unwrap();
        let _ = state.install(self, path);
        state.last = observed;
    }

    pub(super) fn check_config(&self, trigger: DiffTrigger) -> Result<Option<Change>, LoadError> {
        let path = self.graph.root.join(CONFIG_FILE);
        let mut state = self.observation.lock().unwrap();
        let old = state.last.as_ref();
        let current = checked_stamp(&path, old);
        let Some((kind, rev)) = byte_change(old, current.as_ref()) else {
            state.last = current;
            return Ok(None);
        };
        let build_changed = match state.install(self, &path) {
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
    fn commit_config_reuses_own_stamp_and_restore_takes_one() {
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

        // Own commit with a pre-checked stamp takes zero extra hashes or path stats.
        let new_bytes = b"{:favorites [\"B\"]}\n";
        fs::write(&config_path, new_bytes).unwrap();
        let supplied = stamp(&config_path);
        let hashes_before = STAMP_HASHES.with(|c| c.get());
        let stats_before = STAMPS_BY_PATH.with(|c| c.get());
        core.commit_config(&config_path, supplied.clone());
        assert_eq!(STAMP_HASHES.with(|c| c.get()) - hashes_before, 0);
        assert_eq!(STAMPS_BY_PATH.with(|c| c.get()) - stats_before, 0);
        assert_eq!(store.config().favorites, ["B"]);
        assert_eq!(core.observation.lock().unwrap().last, supplied);

        // Even on layout refusal, commit_config still records the supplied stamp.
        fs::write(&config_path, "{:pages-directory \"blocker/sub\"}\n").unwrap();
        let refused_stamp = stamp(&config_path);
        core.commit_config(&config_path, refused_stamp.clone());
        assert_eq!(store.config().favorites, ["B"]);
        assert_eq!(core.observation.lock().unwrap().last, refused_stamp);

        // restore_config ignores non-config paths and takes one stamp for config.
        assert!(!core.restore_config(&root.join("pages/Other.md")));
        fs::write(&config_path, "{:favorites [\"C\"]}\n").unwrap();
        let hashes_before = STAMP_HASHES.with(|c| c.get());
        assert!(core.restore_config(&config_path));
        assert_eq!(STAMP_HASHES.with(|c| c.get()) - hashes_before, 1);
        assert_eq!(store.config().favorites, ["C"]);
        assert_eq!(
            core.observation
                .lock()
                .unwrap()
                .last
                .as_ref()
                .and_then(Stamp::rev),
            Some(&FileRev::from_bytes(b"{:favorites [\"C\"]}\n"))
        );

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
        std::thread::scope(|scope| {
            // Holds the restore between its read of the file and its end.
            let served = core.config.read().unwrap();
            scope.spawn(|| core.restore_config(&path));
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
}

//! Hearing of changes on the real system (D12), by `notify`.
//!
//! On Linux and Android a folder is watched, not all that is below it. `notify` could go through all folders by itself,
//! but it would enter those too that are not part of the graph, such as another program's. So we do it, and leave them out.

use crate::eyes::is_left_out;
use crate::log::is_missing;
use crate::machine::Machine;
use calls::{Files, Kind, Notice};
use notify::event::{EventKindMask, ModifyKind};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, WatchPathConfig, Watcher};
use std::collections::VecDeque;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// Apple's systems and Windows tell of everything below a folder without going through it.
const TELLS_OF_ALL_BELOW: bool = cfg!(any(target_vendor = "apple", windows));

pub(crate) struct Watch {
    /// As the program named it, and where it really is.
    folder: PathBuf,
    place: PathBuf,
    ear: Mutex<Ear>,
    /// `None`: nobody is to wait any longer.
    sender: Sender<Option<notify::Result<notify::Event>>>,
}

struct Ear {
    watcher: RecommendedWatcher,
    events: Receiver<Option<notify::Result<notify::Event>>>,
    waiting: VecDeque<Notice>,
}

impl Watch {
    pub(crate) fn new(machine: &Machine, folder: &Path, place: PathBuf) -> Result<Watch> {
        let (sender, events) = channel();
        // Without those of reading, which our own looks would cause.
        let kinds = EventKindMask::CORE | EventKindMask::ACCESS_CLOSE;
        let config = notify::Config::default().with_event_kinds(kinds).with_follow_symlinks(false);
        let tell = sender.clone();
        let watcher = RecommendedWatcher::new(move |event| drop(tell.send(Some(event))), config).map_err(io_error)?;
        let ear = Mutex::new(Ear { watcher, events, waiting: VecDeque::new() });
        let watch = Watch { folder: folder.into(), place, ear, sender };
        watch.add(machine, &mut watch.ear().watcher, "")?;
        Ok(watch)
    }

    pub(crate) fn next(&self, machine: &Machine, wait: Duration) -> Option<Notice> {
        let mut ear = self.ear();
        while ear.waiting.is_empty() {
            let event = ear.events.recv_timeout(wait).ok()??;
            if event.as_ref().is_ok_and(|event| self.is_of_a_folder(machine, event)) {
                continue;
            }
            let may_be_new = event.as_ref().map_or(true, |event| brings_a_folder(&event.kind));
            for notice in notices_of(event, &self.place) {
                // Before the notice is handed on: whoever looks at the new folder then misses nothing that comes later.
                let added = match &notice {
                    Notice::At(path) if may_be_new => self.add_if_folder(machine, &mut ear.watcher, path),
                    // Notices were lost, perhaps those of new folders.
                    Notice::Everywhere => self.add(machine, &mut ear.watcher, ""),
                    Notice::At(_) | Notice::NotAll => Ok(()),
                };
                ear.waiting.push_back(notice);
                // Most often the user has used up what the system allows.
                ear.waiting.extend(added.is_err().then_some(Notice::NotAll));
            }
        }
        ear.waiting.pop_front()
    }

    /// Who tells of all below may say too that a folder has changed when something in it has, which it names besides. Whoever
    /// heard that would go through the whole folder after each page that is saved.
    fn is_of_a_folder(&self, machine: &Machine, event: &notify::Event) -> bool {
        let is_folder = |path: &PathBuf| {
            let stat = path.strip_prefix(&self.place).map(|path| machine.stat(&self.folder.join(path)));
            matches!(stat, Ok(Ok(stat)) if stat.kind == Kind::Folder)
        };
        let is_change = matches!(event.kind, EventKind::Modify(ModifyKind::Any | ModifyKind::Data(_)));
        TELLS_OF_ALL_BELOW && is_change && event.paths.iter().all(is_folder)
    }

    pub(crate) fn wake(&self) {
        let _ = self.sender.send(None);
    }

    fn ear(&self) -> std::sync::MutexGuard<'_, Ear> {
        self.ear.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add_if_folder(&self, machine: &Machine, watcher: &mut RecommendedWatcher, path: &Path) -> Result<()> {
        // A name that is no text is no name in a graph.
        let Some(path) = path.to_str().filter(|path| !TELLS_OF_ALL_BELOW && !is_left_out(path)) else {
            return Ok(());
        };
        match machine.stat(&self.folder.join(path)) {
            Ok(stat) if stat.kind == Kind::Folder => self.add(machine, watcher, path),
            _ => Ok(()),
        }
    }

    /// Watches the folder and all below it that belong to the graph. One that is watched already stays so.
    fn add(&self, machine: &Machine, watcher: &mut RecommendedWatcher, folder: &str) -> Result<()> {
        if TELLS_OF_ALL_BELOW {
            return watcher.watch(&self.place, RecursiveMode::Recursive).map_err(io_error);
        }
        let one = WatchPathConfig::new(RecursiveMode::NonRecursive).with_dereference_symlinks(false);
        let mut folders = vec![folder.to_string()];
        while let Some(folder) = folders.pop() {
            // Watched first, then listed: so no folder that comes meanwhile is missed.
            let watched = watcher.watch_with(&self.place.join(&folder), one.clone()).map_err(io_error);
            let listed = match watched.and_then(|()| machine.list(&self.folder.join(&folder))) {
                Ok(listed) => listed,
                // Gone meanwhile, or closed to us: it costs only itself.
                Err(e) if !folder.is_empty() && (is_missing(&e) || e.kind() == ErrorKind::PermissionDenied) => continue,
                Err(e) => return Err(e),
            };
            let below = listed.into_iter().filter(|one| one.kind == Kind::Folder);
            let paths = below.map(|one| if folder.is_empty() { one.name } else { format!("{folder}/{}", one.name) });
            folders.extend(paths.filter(|path| !is_left_out(path)));
        }
        Ok(())
    }
}

/// Also a folder that was closed to us and is open now.
fn brings_a_folder(kind: &EventKind) -> bool {
    use ModifyKind::{Metadata, Name};
    matches!(kind, EventKind::Create(_) | EventKind::Modify(Name(_) | Metadata(_)))
}

fn notices_of(event: notify::Result<notify::Event>, below: &Path) -> Vec<Notice> {
    // in a graph the parts of a path are parted by `/`
    let plain =
        |path: &Path| path.to_str().filter(|_| cfg!(windows)).map_or(path.into(), |p| p.replace('\\', "/").into());
    let at = |path: &PathBuf| path.strip_prefix(below).map_or(Notice::Everywhere, |path| Notice::At(plain(path)));
    match event {
        Ok(event) if event.need_rescan() => vec![Notice::Everywhere],
        Ok(event) => event.paths.iter().map(at).collect(),
        Err(_) => vec![Notice::NotAll],
    }
}

fn io_error(e: notify::Error) -> Error {
    match e.kind {
        notify::ErrorKind::Io(e) => e,
        notify::ErrorKind::PathNotFound => ErrorKind::NotFound.into(),
        _ => Error::other(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calls::Clock;
    use std::fs;

    /// A graph in a new folder beside the test program; it stays until somebody clears the builds.
    fn graph(folders: &[&str]) -> (PathBuf, Machine, Watch) {
        let program = std::env::current_exe().unwrap();
        let graph = program.with_file_name(format!("watch-{}-{:x}", std::process::id(), Machine::default().random()));
        fs::create_dir(&graph).unwrap();
        folders.iter().for_each(|folder| fs::create_dir_all(graph.join(folder)).unwrap());
        let machine = Machine::default().inside(&graph).unwrap();
        let watch = machine.watch(Path::new("")).unwrap();
        (graph, machine, watch)
    }

    /// All places named until nothing has come for a while.
    fn heard(machine: &Machine, watch: &Watch) -> Vec<String> {
        let next = || machine.next_notice(watch, Duration::from_millis(300));
        let mut all: Vec<_> = std::iter::from_fn(next)
            .map(|notice| match notice {
                Notice::At(path) => path.to_str().unwrap().to_string(),
                other => format!("{other:?}"),
            })
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// The numbers of all files and folders that this program watches.
    #[cfg(target_os = "linux")]
    fn watched() -> Vec<u64> {
        let of_one = |file: fs::DirEntry| fs::read_to_string(file.path()).unwrap_or_default();
        let all: String = fs::read_dir("/proc/self/fdinfo").unwrap().map(|file| of_one(file.unwrap())).collect();
        let number =
            |line: &str| line.split_whitespace().find_map(|word| word.strip_prefix("ino:")).map(str::to_string);
        let lines = all.lines().filter(|line| line.starts_with("inotify"));
        lines.filter_map(number).map(|n| u64::from_str_radix(&n, 16).unwrap()).collect()
    }

    #[test]
    fn a_watch_that_fails_is_told() {
        let heard = |event| notices_of(event, Path::new("/g"));
        let event = |path: &str| notify::Event::new(EventKind::Any).add_path(path.into());
        assert_eq!(heard(Ok(event("/g/pages/a.md"))), [Notice::At("pages/a.md".into())]);
        assert_eq!(heard(Ok(event("/elsewhere"))), [Notice::Everywhere]);
        assert_eq!(heard(Ok(event("/g/a").set_flag(notify::event::Flag::Rescan))), [Notice::Everywhere]);
        assert_eq!(heard(Err(notify::Error::new(notify::ErrorKind::MaxFilesWatch))), [Notice::NotAll]);
    }

    #[test]
    fn a_change_is_noticed_but_not_a_look() {
        let (graph, machine, watch) = graph(&["pages/deep"]);
        heard(&machine, &watch); // some systems still tell of what was made just before
        fs::read_dir(graph.join("pages")).unwrap().for_each(drop);
        assert_eq!(heard(&machine, &watch), [""; 0]);
        fs::write(graph.join("pages/deep/b.md"), "b").unwrap();
        assert_eq!(heard(&machine, &watch), ["pages/deep/b.md"]);
        fs::read(graph.join("pages/deep/b.md")).unwrap();
        assert_eq!(heard(&machine, &watch), [""; 0]);
    }

    #[test]
    fn folders_that_come_move_and_go() {
        let (graph, machine, watch) = graph(&["pages"]);
        let changes = |file: &str| {
            fs::write(graph.join(file), "text").unwrap();
            assert_eq!(heard(&machine, &watch), [file]);
        };
        fs::create_dir_all(graph.join("pages/new/deep")).unwrap();
        assert!(heard(&machine, &watch).contains(&"pages/new".into()));
        changes("pages/new/deep/a.md");

        fs::rename(graph.join("pages/new"), graph.join("moved")).unwrap();
        assert_eq!(heard(&machine, &watch), ["moved", "pages/new"]);
        changes("moved/deep/b.md");
        fs::create_dir_all(graph.join("pages/new")).unwrap();
        heard(&machine, &watch);
        changes("pages/new/c.md");
        changes("moved/deep/d.md");

        fs::remove_dir_all(graph.join("moved")).unwrap();
        fs::create_dir_all(graph.join("moved/deep")).unwrap();
        heard(&machine, &watch);
        changes("moved/deep/e.md");
    }

    /// Q27: another program's folders, the installed Tine's above all, are neither entered nor watched.
    #[test]
    #[cfg(target_os = "linux")]
    fn what_is_not_of_the_graph_is_not_watched() {
        use std::os::unix::fs::MetadataExt;
        let foreign = ["logseq/.tine-old/deep", "logseq/.tine-tmpx", "logseq/bak", ".git/objects"];
        let (graph, machine, watch) = graph(&[&foreign[..], &["pages"]].concat());
        for later in ["logseq/.tine-later/deep", "pages/node_modules/x"] {
            fs::create_dir_all(graph.join(later)).unwrap();
        }
        heard(&machine, &watch);
        let watched = watched();
        let is_watched = |folder: &str| watched.contains(&fs::metadata(graph.join(folder)).unwrap().ino());
        assert!(["", "logseq", "pages"].into_iter().all(is_watched));
        let left_out =
            ["logseq/.tine-old", "logseq/.tine-later", "logseq/.tine-later/deep", "pages/node_modules", ".git"];
        assert_eq!(left_out.into_iter().chain(foreign).find(|folder| is_watched(folder)), None);
    }
}

//! The Guide (chapter 18): a small graph of Tine's own beside the drawers, which the user may write in as in any other.
//!
//! To start afresh is to make another one: nothing of the one before is moved or changed, so nothing written there can
//! be lost, whether it stands in its files, its log or its kept texts, and whether or not it is open.

use crate::drawer::{Drawer, make_folder};
use crate::log::is_missing;
use crate::machine::Machine;
use crate::outside::exchange;
use calls::{Files, Kind, Make, Open, Rename, knows_no_locks, read_all};
use std::collections::BTreeMap;
use std::io::Result;
use std::path::{Path, PathBuf};
use xxhash_rust::xxh3::xxh3_128;

const READ: Open = Open { write: false, make: Make::No, empty: false, follow: false };
const LOCK: Open = Open { write: true, make: Make::IfMissing, empty: false, follow: false };

/// `guide`, `guide 2`, `guide 3` …: no drawer has a blank in its name.
fn named(number: u32) -> String {
    if number == 1 { "guide".into() } else { format!("guide {number}") }
}

/// The highest number of a Guide that is there, and the highest there ever was: `guide 2.written`, which says what Tine wrote
/// there, outlives its Guide, so that no other one gets the name and with it the drawer. A link is none: it may lead to the
/// user's notes.
fn numbers(system: &Machine, drawers: &Path) -> Result<(Option<u32>, u32)> {
    let listed = match system.list(drawers) {
        Err(e) if is_missing(&e) => vec![],
        listed => listed?,
    };
    let (mut now, mut ever) = (None, 0);
    for one in listed {
        let name = one.name.strip_suffix(".written").unwrap_or(&one.name);
        let number = if name == "guide" { Some(1) } else { name.strip_prefix("guide ").and_then(|n| n.parse().ok()) };
        let Some(number) = number else { continue };
        ever = ever.max(number);
        if one.kind == Kind::Folder {
            now = now.max(Some(number));
        }
    }
    Ok((now, ever))
}

/// The folder of the newest one. `None`: there is none yet.
pub fn newest_guide(drawers: &Path) -> Result<Option<PathBuf>> {
    let (now, _) = numbers(&Machine::default(), drawers)?;
    Ok(now.map(|number| drawers.join(named(number))))
}

/// The newest Guide, with those pages renewed that nobody has changed; or another one if there is none or it is to be
/// `afresh`. `pages`: their ways and texts, for a Guide in this folder.
pub fn ready_guide(
    drawers: &Path,
    afresh: bool,
    pages: impl Fn(&Path) -> Vec<(&'static str, String)>,
) -> Result<PathBuf> {
    let system = Machine::default();
    make_folder(&system, drawers)?;
    let lock = system.open(&drawers.join("guide.lock"), LOCK)?;
    match system.lock(&lock, true) {
        Err(e) if !knows_no_locks(&e) => return Err(e),
        _ => {}
    }
    let (now, ever) = numbers(&system, drawers)?;
    if let Some(number) = now.filter(|_| !afresh) {
        let folder = drawers.join(named(number));
        // The old pages are good, too, and the next start tries again.
        let _ = renew(&system, drawers, &folder, &pages(&folder));
        return Ok(folder);
    }
    let folder = drawers.join(named(ever + 1));
    // It gets its name when it is whole. What one who died has left there is written over.
    let part = drawers.join("guide.part");
    fill(&system, &part, &folder, &pages(&folder), true)?;
    system.rename(&part, &folder, Rename::Over)?;
    system.flush_folder(drawers)?;
    Ok(folder)
}

/// Only while nobody has it open, and that is certain.
fn renew(system: &Machine, drawers: &Path, folder: &Path, pages: &[(&'static str, String)]) -> Result<()> {
    let lock = Drawer::folder_in(system, folder, drawers).map(|drawer| system.open(&drawer.join("lock"), READ));
    let lock = lock.transpose()?; // none: it was never open
    if let Some(lock) = &lock {
        system.lock(lock, false)?;
    }
    fill(system, folder, folder, pages, false)
}

/// Writes the pages into `into`, which is `folder` or is to become it. If it is not new, only those that are still as Tine
/// wrote them, and those that it never wrote there. Fails if a link leads out of it.
fn fill(system: &Machine, into: &Path, folder: &Path, pages: &[(&'static str, String)], is_new: bool) -> Result<()> {
    let list = folder.with_added_extension("written");
    let before = if is_new { BTreeMap::new() } else { written(system, &list)? };
    let mut now = before.clone();
    make_folder(system, into)?;
    let inside = system.inside(into)?;
    for (way, text) in pages {
        let (file, text) = (Path::new(way), text.as_bytes());
        let within = file.parent().unwrap_or(Path::new(""));
        make_folder(&inside, within)?;
        let there = match inside.open(file, READ) {
            Err(e) if is_missing(&e) => None,
            file => Some(xxh3_128(&read_all(&inside, &file?)?)),
        };
        let wanted = xxh3_128(text);
        if there != Some(wanted) {
            if !is_new && there != before.get(*way).copied() {
                continue; // changed or deleted by the user
            }
            exchange(&inside, file, "part", text, true)?;
            inside.flush_folder(within)?;
        }
        now.insert((*way).to_owned(), wanted);
    }
    if is_new || now != before {
        let lines: String = now.iter().map(|(way, hash)| format!("{hash:032x}\t{way}\n")).collect();
        exchange(system, &list, "part", lines.as_bytes(), true)?;
    }
    Ok(())
}

fn written(system: &Machine, list: &Path) -> Result<BTreeMap<String, u128>> {
    let text = match system.open(list, READ) {
        Err(e) if is_missing(&e) => return Ok(BTreeMap::new()),
        file => String::from_utf8_lossy(&read_all(system, &file?)?).into_owned(),
    };
    let line = |line: &str| {
        let (hash, way) = line.split_once('\t')?;
        Some((way.to_owned(), u128::from_str_radix(hash, 16).ok()?))
    };
    Ok(text.lines().filter_map(line).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn drawers(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("tine-guide-{name}-{}", crate::outside::new_id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn made(drawers: &Path, afresh: bool, version: &str) -> PathBuf {
        let pages = |folder: &Path| {
            let text = |of: &str| format!("- {of} {version}\n");
            let own = format!("- {}\n", folder.display());
            vec![
                ("logseq/config.edn", "{}\n".to_owned()),
                ("pages/a.md", text("a")),
                ("pages/b.md", text("b")),
                ("pages/own.md", own),
            ]
        };
        ready_guide(drawers, afresh, pages).unwrap()
    }

    fn read(path: PathBuf) -> String {
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[test]
    fn a_newer_tine_renews_what_nobody_has_changed() {
        let drawers = drawers("renewed");
        let guide = made(&drawers, false, "1");
        assert_eq!(read(guide.join("pages/own.md")), format!("- {}\n", drawers.join("guide").display()));
        fs::write(guide.join("pages/b.md"), "- mine\n").unwrap();
        fs::remove_file(guide.join("pages/own.md")).unwrap();
        assert_eq!(made(&drawers, false, "2"), guide);
        assert_eq!(read(guide.join("pages/a.md")), "- a 2\n");
        assert_eq!(read(guide.join("pages/b.md")), "- mine\n");
        assert!(!guide.join("pages/own.md").exists(), "deleted stays deleted");
    }

    #[test]
    fn afresh_touches_nothing_of_the_one_before_and_no_name_comes_twice() {
        let drawers = drawers("afresh");
        let first = made(&drawers, false, "1");
        fs::write(first.join("pages/a.md"), "- mine\n").unwrap();
        fs::write(first.join("pages/c.md"), "- mine, too\n").unwrap();
        let second = made(&drawers, true, "1");
        assert_eq!((second.clone(), newest_guide(&drawers).unwrap()), (drawers.join("guide 2"), Some(second.clone())));
        assert_eq!(read(second.join("pages/a.md")), "- a 1\n");
        assert!(!second.join("pages/c.md").exists());
        assert_eq!(read(first.join("pages/a.md")), "- mine\n");
        assert_eq!(read(first.join("pages/c.md")), "- mine, too\n");
        fs::remove_dir_all(&second).unwrap();
        assert_eq!(made(&drawers, false, "1"), first);
        assert_eq!(made(&drawers, true, "1"), drawers.join("guide 3"));
    }

    #[test]
    fn a_link_is_never_followed() {
        let drawers = drawers("link");
        let notes = drawers.join("notes");
        fs::create_dir_all(notes.join("pages")).unwrap();
        fs::write(notes.join("pages/a.md"), "- a 1\n").unwrap();
        conformance::system::symlink(&notes, drawers.join("guide")).unwrap();
        assert_eq!(made(&drawers, false, "1"), drawers.join("guide 2"));
        fs::rename(drawers.join("guide 2/pages"), drawers.join("elsewhere")).unwrap();
        conformance::system::symlink(notes.join("pages"), drawers.join("guide 2/pages")).unwrap();
        made(&drawers, false, "2");
        assert_eq!(read(notes.join("pages/a.md")), "- a 1\n");
        assert_eq!(fs::read_dir(notes.join("pages")).unwrap().count(), 1);
    }

    #[test]
    fn what_a_dead_start_has_left_is_no_guide() {
        let drawers = drawers("half");
        fs::create_dir_all(drawers.join("guide.part/pages")).unwrap();
        fs::write(drawers.join("guide.part/pages/a.md"), "- a, ha").unwrap();
        assert_eq!(newest_guide(&drawers).unwrap(), None);
        assert_eq!(read(made(&drawers, false, "1").join("pages/a.md")), "- a 1\n");
        assert!(!drawers.join("guide.part").exists());
    }

    #[test]
    fn an_open_guide_is_not_renewed() {
        let drawers = drawers("open");
        let guide = made(&drawers, false, "1");
        let graph = crate::graph::Graph::hold(Machine::default(), &guide).unwrap();
        let open = Drawer::open(&graph, &drawers, false, &|| false).ok().unwrap();
        made(&drawers, false, "2");
        assert_eq!(read(guide.join("pages/a.md")), "- a 1\n");
        drop(open);
        made(&drawers, false, "2");
        assert_eq!(read(guide.join("pages/a.md")), "- a 2\n");
    }
}

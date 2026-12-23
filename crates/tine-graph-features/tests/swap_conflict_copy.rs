//! Another program's save landing in the instant Tine replaces a page is kept
//! as a conflict copy beside it (where the exchange is honoured: Linux,
//! Android, macOS, iOS). The copy is the existing sync-copy surface: the
//! conflict queue pairs it with the page, and it reaches the window as an
//! external change naming a sync copy (the app's `conflicts-changed`), while
//! the saved page itself never comes back as an external change.
#![cfg(unix)]

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::test_host_writer::HostWriter;
use tine_engine::WriteEngine;
use tine_names::PageId;
use tine_pagehost::conflicts;
use tine_store::{ChangeKind, EditKind, Origin, Store};

const PAGE: &str = "pages/Foo.md";
const MINE: &[u8] = b"- typed in Tine\n";
const EXT: &[u8] = b"- another program\n";

#[test]
fn a_write_landing_in_the_replace_is_a_listed_sync_copy() {
    let _integration_guard = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-swap-copy-");
    for dir in ["pages", "journals", "logseq"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    fs::write(root.join(PAGE), b"- base\n").unwrap();
    let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let subscription = store.subscribe();
    let host = HostWriter::start(&store);

    let page = root.join(PAGE);
    tine_files::atomic_file::on_step(&page, "exchange", {
        let page = page.clone();
        move || fs::write(&page, EXT)
    });
    let id = PageId::from(PAGE);
    let rev = store.read(&id.file(), None).unwrap().1;
    let mut plan = store.page_plan(Some(EditKind::ReplacePage));
    plan.replace_page_bytes(&id, rev, MINE.to_vec());
    host.apply(plan.plan().unwrap()).unwrap();
    assert_eq!(fs::read(&page).unwrap(), MINE);

    let copies: Vec<String> = fs::read_dir(root.join("pages"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "Foo.md")
        .collect();
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert!(
        copies[0].starts_with("Foo (Tine conflicted copy "),
        "{copies:?}"
    );
    let copy = format!("pages/{}", copies[0]);
    assert_eq!(fs::read(root.join(&copy)).unwrap(), EXT);
    assert!(tine_names::file_kind::path_is_sync_conflict(Path::new(
        &copy
    )));

    // The arrival: an external change creating the copy, none for the page.
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut arrived = false;
    while !arrived {
        assert!(Instant::now() < deadline, "the copy never arrived");
        store.refresh(tine_store::Depth::Stamps).unwrap();
        while let Some(change) = subscription.try_recv().unwrap() {
            if change.origin != Origin::External {
                continue;
            }
            for (file, kind, _) in &change.files {
                assert_ne!(file.as_str(), PAGE, "the saved page came back as external");
                arrived |= file.as_str() == copy && *kind == ChangeKind::Created;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    let inventory = conflicts::conflict_inventory(&store).unwrap();
    let ids: Vec<_> = inventory.queue.iter().map(|object| &object.id).collect();
    assert!(ids.contains(&&format!("copy:{copy}")), "{ids:?}");
    let listed = inventory.sync_conflicts.iter().find(|c| c.path == copy);
    assert_eq!(
        listed.and_then(|c| c.base_path.as_deref()),
        Some(PAGE),
        "{:?}",
        inventory.sync_conflicts
    );
    drop(host);
    store.close();
    fs::remove_dir_all(root).unwrap();
}

/// Which page a displaced file belongs to, over every name class a cut name
/// could confuse: ASCII stems across the byte lengths where the displaced and
/// copy names would be cut, three- and four-byte characters cut mid-way, all
/// three page extensions, pages, journals and a nested namespace folder, with
/// pages beside it that a cut name could stand for (the stem one character
/// shorter, and one differing only in its last character). Another program's
/// save lands in the replace; the copy is made live or, after a crash right
/// after the exchange, at launch. Either way every copy pairs, by the
/// conflicts surface's own answer, with the page it was displaced from and
/// holds that save; where no swap can carry the name, the save is the rename
/// and nothing is attributed. No other file is touched.
#[test]
fn a_displaced_file_pairs_only_with_its_own_page() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use tine_files::atomic_file::{self as af, Mode, PreparedWrite, Published, Source, TempTag};
    let _integration_guard = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-swap-names-");
    let base: &[u8] = b"- base\n";
    let mut stems: Vec<String> = [
        10, 50, 60, 65, 70, 90, 150, 200, 205, 207, 208, 209, 212, 240,
    ]
    .map(|bytes| "a".repeat(bytes))
    .into();
    stems.extend([20, 22, 30, 69, 70, 80].map(|chars| "漢".repeat(chars)));
    stems.extend([15, 50, 52, 60].map(|chars| "😀".repeat(chars)));
    let mut case = 0;
    for folder in ["pages", "journals", "pages/a/b"] {
        for ext in [".md", ".org", ".markdown"] {
            for stem in &stems {
                let name = format!("{stem}{ext}");
                if name.len() > 255 {
                    continue;
                }
                let mut chars = stem.chars();
                chars.next_back();
                let shorter = chars.as_str().to_owned();
                let others = [format!("{shorter}{ext}"), format!("{shorter}b{ext}")];
                for crash in [false, true] {
                    case += 1;
                    let dir = root.join(case.to_string()).join(folder);
                    fs::create_dir_all(&dir).unwrap();
                    let page = dir.join(&name);
                    fs::write(&page, base).unwrap();
                    for other in &others {
                        fs::write(dir.join(other), base).unwrap();
                    }
                    let landed = Arc::new(AtomicBool::new(false));
                    af::on_step(&page, "exchange", {
                        let (page, landed) = (page.clone(), landed.clone());
                        move || {
                            landed.store(true, Ordering::Relaxed);
                            fs::write(&page, EXT)
                        }
                    });
                    if crash {
                        af::on_step(&page, "inspect", || Err(std::io::Error::other("crash")));
                    }
                    let mut prepared = PreparedWrite::prepare(
                        &page,
                        Source::Bytes(MINE),
                        Mode::Default,
                        TempTag::Replace,
                    )
                    .unwrap();
                    let published = prepared.publish_if(Some(base), || Ok(())).unwrap();
                    drop(prepared);
                    let copies = match published {
                        Published::Kept { copy: Some(copy) } => vec![copy],
                        // Launch's rule over the folder's displaced names.
                        Published::Kept { copy: None } => fs::read_dir(&dir)
                            .unwrap()
                            .map(|entry| entry.unwrap().path())
                            .filter(|path| {
                                let name = path.file_name().unwrap().to_str().unwrap();
                                af::interrupted_save(name).is_some_and(|(_, displaced)| displaced)
                            })
                            .collect::<Vec<_>>()
                            .into_iter()
                            .filter_map(|path| {
                                af::keep_displaced(&path, af::EntryKind::File, |_| {
                                    Vec::<&[u8]>::new()
                                })
                            })
                            .collect(),
                        Published::Done => vec![],
                        other => panic!("{name}: {other:?}"),
                    };
                    let landed = landed.load(Ordering::Relaxed);
                    // The swap runs for every name its widest copy name
                    // carries whole (the mark ` (Tine conflicted copy
                    // YYYY-MM-DD HH-MM-SS 9)` is 45 bytes).
                    assert_eq!(landed, name.len() + 45 <= 255, "{name}");
                    assert_eq!(fs::read(&page).unwrap(), MINE, "{folder}/{name}");
                    assert_eq!(copies.len(), usize::from(landed), "{folder}/{name} {crash}");
                    for copy in &copies {
                        let copy_name = copy.file_name().unwrap().to_str().unwrap();
                        assert_eq!(
                            conflicts::sync_copy_winner(&format!("{folder}/{copy_name}")),
                            Some(format!("{folder}/{name}")),
                            "{copy_name} (crash {crash})"
                        );
                        assert_eq!(fs::read(copy).unwrap(), EXT, "{copy_name}");
                    }
                    for other in &others {
                        assert_eq!(fs::read(dir.join(other)).unwrap(), base, "{other}");
                    }
                    assert_eq!(
                        fs::read_dir(&dir).unwrap().count(),
                        3 + copies.len(),
                        "{name}"
                    );
                }
            }
        }
    }
    fs::remove_dir_all(root).unwrap();
}

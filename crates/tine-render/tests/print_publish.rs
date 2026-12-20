use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};
use tine_render::print;
use tine_store::Store;

fn atomic_fixture_write(path: &Path, bytes: impl AsRef<[u8]>) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = path.parent().unwrap().parent().unwrap();
    let temp = root.join(format!(
        ".print-fixture-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&temp, bytes).unwrap();
    fs::rename(temp, path).unwrap();
}

/// A self-deleting scratch directory plus its canonical path. Bind the guard
/// first (`let (_dir, root) = scratch(..)`) so it drops after everything using `root`.
fn scratch(label: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix(&format!("print-publish-{label}-"))
        .tempdir()
        .unwrap();
    let path = fs::canonicalize(dir.path()).unwrap();
    (dir, path)
}

fn copy_fixture(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_fixture(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn site_files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                walk(root, &entry.path(), out);
            } else if entry.file_type().unwrap().is_file() {
                out.insert(
                    entry
                        .path()
                        .strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                    fs::read(entry.path()).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn dump(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let (store, _, _) = Store::open(root, Default::default()).unwrap();
    let (site, _) = crate::published_site(&store).unwrap();
    let mut out = site_files(Path::new(&site))
        .into_iter()
        .map(|(path, bytes)| (format!("site/{path}"), bytes))
        .collect::<BTreeMap<_, _>>();
    let mut pages = [tine_store::Area::Pages, tine_store::Area::Journals]
        .into_iter()
        .flat_map(|area| store.scan_area(area, None).unwrap().files)
        .filter_map(|file| file.page.map(|id| (file.id, id)))
        .collect::<Vec<_>>();
    pages.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    let stride = pages.len().div_ceil(30).max(1);
    for (index, page) in pages.iter().enumerate().step_by(stride) {
        let name = store.page(&page.1).unwrap().doc.name;
        let html = print::page_print_html(&store, &name, print::PrintOpts::default())
            .unwrap()
            .expect("listed page");
        out.insert(format!("print/{index:06}.html"), html.into_bytes());
    }
    out
}

fn differences(a: &BTreeMap<String, Vec<u8>>, b: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    a.keys()
        .chain(b.keys())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .filter(|key| a.get(*key) != b.get(*key))
        .cloned()
        .collect()
}

#[test]
fn fixture_print_and_publish_match_golden() {
    let _integration_guard = crate::integration_lock();
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/publish_print");
    let (_old_dir, old_root) = scratch("fixture-old");
    let (_new_dir, new_root) = scratch("fixture-new");
    copy_fixture(&fixture, &old_root);
    copy_fixture(&fixture, &new_root);
    let first = dump(&old_root);
    let new = dump(&new_root);
    assert!(
        differences(&first, &new).is_empty(),
        "different paths: {:?}",
        differences(&first, &new)
    );
    let manifest = include_str!("fixtures/publish_print.sha256");
    let actual = new
        .iter()
        .map(|(path, bytes)| format!("{:x}  {path}\n", Sha256::digest(bytes)))
        .collect::<String>();
    assert_eq!(actual, manifest);
}

#[test]
fn external_visibility_edit_is_seen_after_corpus_warmup() {
    let _integration_guard = crate::integration_lock();
    let (_dir, root) = scratch("visibility-edit");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(
        root.join("pages/Alpha.md"),
        "public:: true\n- before edit\n",
    )
    .unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    assert_eq!(
        store.whole_graph().unwrap().corpus(None, false).pages.len(),
        1
    );
    atomic_fixture_write(
        &root.join("pages/Alpha.md"),
        "public:: false\n- after edit\n",
    );
    let (site, count) = crate::published_site(&store).unwrap();
    assert_eq!(count, 0);
    assert!(!Path::new(&site).join("alpha.html").exists());
    let html = print::page_print_html(&store, "Alpha", print::PrintOpts::default())
        .unwrap()
        .unwrap();
    assert!(html.contains("after edit"));
}

/// Two files claim one name (a case twin). The live site publishes the file
/// that owns the name and nothing of the other: it renders from the private
/// build graph, which holds only the exported documents (see
/// `legacy_publish::publish_carries_nothing_of_a_private_file_that_shares_a_public_pages_name`).
#[test]
fn a_private_case_twin_of_a_public_page_is_never_published() {
    let _integration_guard = crate::integration_lock();
    let (_dir, root) = scratch("public-twin");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/Twin.md"), "public:: true\n- visible\n").unwrap();
    fs::write(root.join("pages/twin.md"), "- private twin token\n").unwrap();
    if fs::read_dir(root.join("pages")).unwrap().count() < 2 {
        // A case-insensitive filesystem (Windows, default macOS) folds the two
        // names into one file: no case twin can exist there.
        return;
    }
    let store = Store::open(&root, Default::default()).unwrap().0;
    let (site, count) = crate::published_site(&store).unwrap();
    assert_eq!(count, 1);
    let files = site_files(Path::new(&site));
    assert!(String::from_utf8_lossy(&files["twin.html"]).contains("visible"));
    assert!(!files.values().any(|bytes| bytes
        .windows(b"private twin token".len())
        .any(|window| window == b"private twin token")));
}

#[test]
#[ignore = "requires TINE_CORPUS and two cp -a graph copies"]
fn corpus_print_and_publish_match_golden() {
    let _integration_guard = crate::integration_lock();
    let source = PathBuf::from(std::env::var_os("TINE_CORPUS").expect("TINE_CORPUS"));
    let (_base_dir, base) = scratch("corpus");
    let old_root = base.join("old");
    let new_root = base.join("new");
    for target in [&old_root, &new_root] {
        let status = Command::new("cp")
            .arg("-a")
            .arg(&source)
            .arg(target)
            .status()
            .unwrap();
        assert!(status.success(), "cp -a failed");
    }
    let old = dump(&old_root);
    let new = dump(&new_root);
    let oracle = site_files(
        // target-read-only: a pre-built oracle corpus this ignored test only READS, never creates
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/b14a2-golden/old/corpus"),
    );
    assert!(
        differences(&oracle, &old).is_empty(),
        "different paths: {:?}",
        differences(&oracle, &old)
    );
    assert!(
        differences(&oracle, &new).is_empty(),
        "different paths: {:?}",
        differences(&oracle, &new)
    );
}

/// A page rewritten while Tine was closed prints its new text when the print
/// is asked for while the launch checkpoint still serves the old one.
#[test]
fn a_print_during_the_launch_diff_shows_the_text_changed_while_closed() {
    let _integration_guard = crate::integration_lock();
    let (_dir, root) = scratch("print-launch-diff");
    fs::create_dir_all(root.join("pages")).unwrap();
    let checkpoint_dir = tempfile::tempdir().unwrap();
    let checkpoint = checkpoint_dir.path().join("graph.bin");
    let open = || {
        Store::open(
            &root,
            tine_store::OpenOptions {
                watch: tine_store::WatchMode::Poll,
                launch_checkpoint: Some(checkpoint.clone()),
                ..Default::default()
            },
        )
        .unwrap()
        .0
    };
    fs::write(root.join("pages/Alpha.md"), "- stale checkpoint words\n").unwrap();
    let store = open();
    store.view(tine_store::Purpose::Lookup).unwrap();
    assert!(matches!(
        store.write_checkpoint_now(),
        Some(tine_store::CheckpointWrite::Written { .. })
    ));
    store.close();
    fs::write(
        root.join("pages/Alpha.md"),
        "- fresh words written while closed\n",
    )
    .unwrap();
    let pause = root.join(".tine-test-pause-launch-diff");
    fs::write(&pause, b"").unwrap();
    let store = open();
    assert!(
        matches!(store.is_graph_ready(), Ok(false)),
        "the store serves its checkpoint"
    );
    let served = store.whole_graph().unwrap().corpus(Some("alpha"), true);
    assert!(
        format!("{:?}", served.pages[0].document).contains("stale checkpoint words"),
        "the checkpoint holds the old text"
    );
    let resume = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        fs::remove_file(&pause).unwrap();
    });
    let html = print::page_print_html(&store, "Alpha", print::PrintOpts::default())
        .unwrap()
        .unwrap();
    let ready_at_return = store.is_graph_ready();
    resume.join().unwrap();
    assert!(html.contains("fresh words written while closed"), "{html}");
    assert!(!html.contains("stale checkpoint words"), "{html}");
    assert!(
        matches!(ready_at_return, Ok(true)),
        "the print returned after the launch diff"
    );
}

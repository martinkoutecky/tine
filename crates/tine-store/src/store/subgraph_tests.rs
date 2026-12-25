//! A memory graph of every file answers as the store does on disk: built by
//! `WholeGraph::subgraph` from the store's view (the export) or by
//! `WholeGraph::from_files` from the bytes alone (the browser).
use crate::{OpenOptions, Store, WatchMode, WholeGraph};
use std::path::Path;
use std::sync::Arc;
use tine_base::format::Format;
use tine_names::inventory::InventoryScope;
use tine_names::PageKind;
use tine_text::doc::Document;

/// Every file under `root`, graph-relative, with its bytes (hidden and
/// non-page files included: the listing must leave them out itself).
fn files_under(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace(std::path::MAIN_SEPARATOR, "/");
                out.push((rel, std::fs::read(&path).unwrap()));
            }
        }
    }
    out
}

/// Each file parsed as the export hands its documents to `subgraph`.
fn documents(files: Vec<(String, Vec<u8>)>) -> Vec<(String, Arc<Document>)> {
    (files.into_iter())
        .map(|(rel, bytes)| {
            let text = String::from_utf8_lossy(&bytes);
            let document = match Format::from_path(Path::new(&rel)) {
                Format::Org => tine_text::org::parse_org(&text),
                _ => tine_text::doc::parse(&text),
            };
            (rel, Arc::new(document))
        })
        .collect()
}

/// What the two views answer, with each view's root replaced by `<root>`
/// (page times only when the memory graph carries them).
pub(super) fn answers(graph: &WholeGraph, root: &str, times: bool) -> Vec<String> {
    let clean = |text: String| text.replace(root, "<root>");
    let inventory = graph.inventory(InventoryScope::All);
    let mut out = vec![clean(format!("{inventory:?}"))];
    if times {
        let mut modified = graph.page_modified();
        modified.sort();
        out.push(format!("{modified:?}"));
    }
    for active in [true, false] {
        let corpus = graph.corpus(None, active);
        let mut pages: Vec<_> = (corpus.pages.iter())
            .map(|page| format!("{} {} {:?}", page.id.as_str(), page.name, page.kind))
            .collect();
        pages.sort();
        out.push(pages.join("\n"));
    }
    for entry in &inventory.0 {
        out.push(clean(format!(
            "{} -> {:?} / {:?}",
            entry.name,
            graph.resolve(&if entry.is_journal {
                tine_names::persisted(&entry.name, PageKind::Journal)
            } else {
                tine_names::persisted(&entry.name, PageKind::Page)
            }),
            graph.backlinks(&entry.name).map(|groups| groups.len())
        )));
    }
    for text in ["a", "p", "2026", "fold"] {
        let names: Vec<_> = (graph
            .complete_page_names(text, 50, None, false, None)
            .into_iter())
        .map(|(entry, class)| format!("{} {class:?}", entry.name))
        .collect();
        out.push(names.join(", "));
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Build {
    Subgraph,
    Files,
}

fn assert_same_answers(root: &Path, build: Build) -> Vec<String> {
    let (store, _, _) = Store::open(
        root,
        OpenOptions {
            approved_external_assets: None,
            watch: WatchMode::Poll,
            launch_checkpoint: None,
        },
    )
    .unwrap();
    let disk = store.whole_graph().unwrap();
    let disk_root = Store::canonical_root(root).unwrap().display().to_string();
    let (memory, memory_root) = match build {
        Build::Subgraph => {
            let (view, meta, _) = disk.subgraph(documents(files_under(root)), false).unwrap();
            (view, meta.root)
        }
        Build::Files => WholeGraph::from_files(files_under(root), Vec::new(), false).unwrap(),
    };
    assert_eq!(memory_root, crate::model::memory_graph::MEMORY_ROOT);
    let times = build == Build::Subgraph;
    let (disk, memory) = (
        answers(&disk, &disk_root, times),
        answers(&memory, &memory_root, times),
    );
    store.close();
    assert!(disk.len() > 4, "the fixture has pages");
    for (disk, memory) in disk.iter().zip(&memory) {
        assert_eq!(disk, memory);
    }
    assert_eq!(disk.len(), memory.len());
    memory
}

#[test]
fn the_demo_graph_answers_alike() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/demo-graph");
    assert_same_answers(&root, Build::Subgraph);
    assert_same_answers(&root, Build::Files);
}

#[test]
fn naming_edge_cases_answer_alike() {
    let temp = tempfile::tempdir().unwrap();
    naming_fixture(temp.path());
    for build in [Build::Subgraph, Build::Files] {
        check_naming(&assert_same_answers(temp.path(), build));
    }
}

/// The browser's bytes reach the same unreadable-file answers as the disk:
/// a body that is not UTF-8 after a settled title, and an unreadable
/// preferred journal with a same-day claimant.
#[test]
fn unreadable_files_answer_alike_from_files() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    naming_fixture(root);
    let mut broken = b"title:: Broken Title\n\n- fine\n- body \xff\xfe\n".to_vec();
    std::fs::write(root.join("pages/Broken.md"), &broken).unwrap();
    broken = b"#+title: Broken Org\r\n* fine\r\n* body \xff\r\n".to_vec();
    std::fs::write(root.join("pages/BrokenOrg.org"), &broken).unwrap();
    std::fs::write(root.join("journals/2026_11_05.md"), b"- fine\n- day \xff\n").unwrap();
    let answers = assert_same_answers(root, Build::Files);
    check_naming(&answers);
    assert!(answers[0].contains("Broken"), "{}", answers[0]);
}

fn open_disk(root: &Path) -> Result<(Store, crate::ConfigState), crate::OpenError> {
    let options = OpenOptions {
        approved_external_assets: None,
        watch: WatchMode::Poll,
        launch_checkpoint: None,
    };
    Store::open(root, options).map(|(store, _, state)| (store, state))
}

/// `from_files` refuses the configured directories `Store::open` refuses
/// (blocker 2 of the 11/22 review: it took them and listed nothing).
#[test]
fn from_files_refuses_the_layouts_store_open_refuses() {
    for dir in ["../outside", "/abs", "a\\b", "./"] {
        let temp = tempfile::tempdir().unwrap();
        naming_fixture(temp.path());
        let config = format!("{{:pages-directory \"{}\"}}\n", dir.replace('\\', "\\\\"));
        std::fs::write(temp.path().join("logseq/config.edn"), config).unwrap();
        assert!(open_disk(temp.path()).is_err(), "the disk refuses {dir:?}");
        let memory = WholeGraph::from_files(files_under(temp.path()), Vec::new(), false);
        let kind = memory.err().map(|error| error.kind());
        assert_eq!(kind, Some(std::io::ErrorKind::InvalidInput), "{dir:?}");
    }
}

/// A missing, misplaced or not-yet-downloaded config reads as the disk reads
/// it (blocker 3: the memory source probed the host for the iCloud placeholder
/// and called a directory at `config.edn` missing).
#[test]
fn config_problems_answer_alike_from_files() {
    let cases: [(&str, &[(&str, &str)]); 4] = [
        ("absent", &[]),
        ("a directory", &[("logseq/config.edn/inner", "x")]),
        ("under a file", &[("logseq", "x")]),
        ("in iCloud", &[("logseq/.config.edn.icloud", "x")]),
    ];
    let mut wrong = Vec::new();
    for (case, extra) in cases {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(temp.path().join("pages")).unwrap();
        std::fs::write(temp.path().join("pages/a.md"), "- a\n").unwrap();
        for (rel, text) in extra {
            let path = temp.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let (store, state) = open_disk(temp.path()).unwrap();
        let disk = state.problem.as_ref().map(|error| error.kind);
        store.close();
        let (view, _) =
            WholeGraph::from_files(files_under(temp.path()), Vec::new(), false).unwrap();
        let memory = view.config().problem.as_ref().map(|error| error.kind);
        // Windows opens a directory as PermissionDenied: the problem is there,
        // its kind is the platform's.
        if cfg!(unix) && memory != disk {
            wrong.push(format!("{case}: memory {memory:?}, disk {disk:?}"));
        }
        // Windows reports a read under a file as not found, so its disk reads
        // a `logseq` file as no config. Pinned as it ships: how a config read
        // classifies that is the config read's own question, not the layout's.
        if cfg!(windows) && case == "under a file" {
            if disk.is_some() || memory.is_none() {
                wrong.push(format!("{case}: memory {memory:?}, disk {disk:?}"));
            }
            continue;
        }
        if memory.is_some() != disk.is_some() || disk.is_some() != (case != "absent") {
            wrong.push(format!("{case}: memory {memory:?}, disk {disk:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// What a config read serves at open, on disk and from files in memory, for
/// each shape `logseq/config.edn` can take: (the problem's kind, whether a
/// config text is served, whether the settings are the defaults). The path
/// reading under it changed; what a config read produces did not, so the
/// table is the one the code before that change gives too.
#[test]
fn config_reads_serve_what_they_served() {
    type Served = (Option<std::io::ErrorKind>, bool, bool);
    let defaults = format!("{:?}", tine_config::Config::default());
    let served = |state: &crate::ConfigState| -> Served {
        (
            state.problem.as_ref().map(|error| error.kind),
            state.source.is_some(),
            format!("{:?}", state.config) == defaults,
        )
    };
    use std::io::ErrorKind::{InvalidData, IsADirectory, NotADirectory};
    let cases: [(&str, &[(&str, &[u8])], Served); 5] = [
        ("absent", &[], (None, false, true)),
        (
            "a directory",
            &[("logseq/config.edn/inner", b"x")],
            (Some(IsADirectory), false, true),
        ),
        (
            "a logseq file",
            &[("logseq", b"x")],
            (Some(NotADirectory), false, true),
        ),
        (
            "invalid UTF-8",
            &[("logseq/config.edn", b"{:a \xff}")],
            (Some(InvalidData), false, true),
        ),
        (
            "a parse error",
            &[("logseq/config.edn", b"{:hidden [\n")],
            (None, true, false),
        ),
    ];
    let mut wrong = Vec::new();
    for (case, extra, want) in cases {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(temp.path().join("pages")).unwrap();
        std::fs::write(temp.path().join("pages/a.md"), "- a\n").unwrap();
        for (rel, bytes) in extra {
            let path = temp.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        let (store, state) = open_disk(temp.path()).unwrap();
        let disk = served(&state);
        store.close();
        let (view, _) =
            WholeGraph::from_files(files_under(temp.path()), Vec::new(), false).unwrap();
        let memory = served(view.config());
        // Windows reads a directory as PermissionDenied and a path under a
        // file as not found (no config): the disk's kinds are the platform's.
        if cfg!(unix) && disk != want {
            wrong.push(format!("{case}: disk {disk:?}, want {want:?}"));
        }
        if memory != want {
            wrong.push(format!("{case}: memory {memory:?}, want {want:?}"));
        }
    }
    // A dangling link is no config on disk (a memory graph holds no links).
    #[cfg(unix)]
    {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(temp.path().join("pages")).unwrap();
        std::fs::write(temp.path().join("pages/a.md"), "- a\n").unwrap();
        std::fs::create_dir_all(temp.path().join("logseq")).unwrap();
        let target = temp.path().join("elsewhere.edn");
        std::os::unix::fs::symlink(target, temp.path().join("logseq/config.edn")).unwrap();
        let (store, state) = open_disk(temp.path()).unwrap();
        let disk = served(&state);
        store.close();
        if disk != (None, false, true) {
            wrong.push(format!("a dangling link: disk {disk:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Paths no directory can hold are refused, not truncated or merged
/// (blocker 4).
#[test]
fn from_files_refuses_paths_no_directory_holds() {
    let file = |rel: &str| (rel.to_owned(), b"- x\n".to_vec());
    let sets = [
        vec![file("/abs.md")],
        vec![file("pages/../a.md")],
        vec![file("./pages/a.md")],
        vec![file("")],
        vec![file(&format!("pages/{}.md", "a".repeat(253)))],
        vec![file("pages/a.md"), file("pages/a.md/b.md")],
        vec![file("pages/a/b.md"), file("pages/a")],
        vec![file("pages/a\0.md")],
        vec![file("pages/a.md"), file("pages/a.md")],
        vec![file("pages/a.md"), file("pages//a.md")],
        vec![file("pages/a.md"), file("pages/./a.md")],
        vec![file("pages/a.md"), file("pages/a.md/")],
        vec![file("pages/a.md"), file("pages/a.md/.")],
    ];
    for files in sets {
        let kind = WholeGraph::from_files(files.clone(), Vec::new(), false)
            .err()
            .map(|e| e.kind());
        assert_eq!(kind, Some(std::io::ErrorKind::InvalidInput), "{files:?}");
    }
}

fn naming_fixture(root: &Path) {
    let write = |rel: &str, text: &str| {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "logseq/config.edn",
        "{:journal/page-title-format \"yyyy-MM-dd\" :hidden [\"private\"] :file/name-format :triple-lowbar}",
    );
    write(
        "journals/2026_11_02.md",
        "- a day linking [[Alpha]] and #Beta\n",
    );
    write("journals/2026_11_03.md", "- another day [[Gamma]]\n");
    write(
        "pages/Alpha.md",
        "alias:: First, Premier\n\n- alpha links [[Beta]]\n",
    );
    write("pages/beta.md", "- lower-case file, [[alpha]]\n");
    write(
        "pages/Titled.md",
        "title:: Real Name\n\n- [[Premier]] via alias\n",
    );
    write(
        "pages/2026-11-02.md",
        "- a page whose file name is a date\n",
    );
    write(
        "pages/Day.md",
        "title:: 2026-11-04\n\n- a day by its title\n",
    );
    write("pages/ns___child.md", "- a namespace child of [[ns]]\n");
    write(
        "pages/Org page.org",
        "#+title: Org Title\n* org block linking [[Alpha]]\n",
    );
    write("pages/Café.md", "- composed é [[Cafe\u{301}]]\n");
    write(
        "pages/Alpha.sync-conflict-20261101-120000-ABCDEFG.md",
        "- a conflict copy\n",
    );
    write("pages/notes.txt", "not a page\n");
    write("private/Hidden.md", "- hidden by config\n");
    write(".hidden/Dot.md", "- in a dot directory\n");
    write("logseq/bak/pages/Alpha.md", "- a backup\n");
    write("pages/deep/nested/Leaf.md", "- nested [[Alpha]]\n");
    // A same-day claimant beside the preferred journal. (An unreadable file
    // cannot reach `subgraph`, which takes parsed documents.)
    write("journals/2026_11_05.md", "- fine\n- day\n");
    write("pages/2026-11-05.md", "- the same day as a page\n");
}

/// The answers exercised what the fixture is for: titles and org titles name
/// pages, aliases resolve, and the listing leaves out hidden, backup,
/// dot-directory, conflict and non-page files.
fn check_naming(answers: &[String]) {
    let pages = answers.iter().find(|a| a.starts_with("journals/")).unwrap();
    for named in ["Real Name", "Org Title", "Leaf", "2026-11-04"] {
        assert!(pages.contains(named), "{named} missing from\n{pages}");
    }
    for absent in ["Hidden", "Dot", "sync-conflict", "notes", "bak"] {
        assert!(!pages.contains(absent), "{absent} listed in\n{pages}");
    }
    assert!(
        answers[0].contains("Premier"),
        "alias missing: {}",
        answers[0]
    );
}

/// A flat directory of 20k pages lists in time linear in its size (each
/// file joins its directory once; a sibling search took 7 s here).
#[test]
fn a_flat_directory_builds_in_linear_time() {
    let files: Vec<_> = (0..20_000)
        .map(|n| {
            (
                format!("pages/p{n}.md"),
                crate::model::memory_graph::Content::Bytes(Arc::new(b"- x\n".to_vec())),
                None,
            )
        })
        .collect();
    let began = std::time::Instant::now();
    let built = crate::model::memory_graph::Files::new(Path::new("/r"), files);
    let elapsed = began.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(1), "{elapsed:?}");
    drop(built);
}

/// Every layout shape opens or is refused alike (round 2 of the 11/22 review:
/// a directory below a file, NUL in a setting, `assets` a file). The disk
/// column is pinned, so neither side can drift alone.
const LONG_NAME_CONFIG: &str = concat!(
    "{:pages-directory \"",
    "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz",
    "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz",
    "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz",
    "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz",
    "\"}"
);

/// On the reference volume a backslash is an ordinary name character: a
/// graph holding one opens from memory as from the disk (model check #3).
#[cfg(unix)]
#[test]
fn backslash_names_open_alike() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(root.join("pages/a.md"), "- a\n").unwrap();
    std::fs::write(root.join("assets/a\\b.bin"), "x").unwrap();
    open_disk(root).unwrap().0.close();
    WholeGraph::from_files(files_under(root), Vec::new(), false).unwrap();
}

/// A key's directories are made by one walk of its names: a first key
/// 100,000 directories deep builds in linear time (model check #2; the
/// flat map of full prefixes hashed every prefix, quadratic).
#[test]
fn a_deep_first_key_builds_in_linear_time() {
    let deep = format!("assets/{}x.bin", "a/".repeat(100_000));
    let started = std::time::Instant::now();
    let root = Path::new(crate::model::memory_graph::MEMORY_ROOT);
    let content = crate::model::memory_graph::Content::Bytes(Arc::new(b"x".to_vec()));
    crate::model::memory_graph::Files::new(root, [(deep, content, None)]).unwrap();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

/// A parse read of a memory file is a view of the held bytes, not a copy
/// (MEMORY-SOURCE-MODEL Q3; 12607 #3).
#[test]
fn a_memory_parse_read_does_not_copy() {
    use crate::model::memory_graph::{Content, FileSource, Files, MEMORY_ROOT};
    let bytes = Arc::new(b"- a\n".to_vec());
    let root = Path::new(MEMORY_ROOT);
    let files = [(
        "pages/a.md".to_owned(),
        Content::Bytes(Arc::clone(&bytes)),
        None,
    )];
    let source = FileSource::Memory(Arc::new(Files::new(root, files).unwrap()));
    let text = crate::model::read_parse_input_in(&source, &root.join("pages/a.md")).unwrap();
    assert_eq!(text.as_ptr(), bytes.as_ptr());
    assert_eq!(&*text, "- a\n");
}

/// Every source operation reads a file spelled as a directory (`x/`,
/// `x/.`, ...) as Linux does: not a directory (0d6586f8c follow-up 2).
#[test]
fn a_file_spelled_as_a_directory_is_not_one_for_every_operation() {
    use crate::model::memory_graph::{Content, FileSource, Files, MEMORY_ROOT};
    let root = Path::new(MEMORY_ROOT);
    let files = [(
        "x".to_owned(),
        Content::Bytes(Arc::new(b"x".to_vec())),
        None,
    )];
    let source = FileSource::Memory(Arc::new(Files::new(root, files).unwrap()));
    for spelling in ["x/", "x//", "x/.", "x/./", "x//.", "x//./"] {
        let path = root.join(spelling);
        let not_a_dir = |e: std::io::Error| e.kind() == std::io::ErrorKind::NotADirectory;
        assert!(
            source.lstat(&path).err().is_some_and(not_a_dir),
            "lstat {spelling}"
        );
        assert!(
            crate::model::memory_graph::open(&source, &path)
                .err()
                .is_some_and(not_a_dir),
            "open {spelling}"
        );
        assert!(
            crate::model::memory_graph::graph_file(&source, root, &path)
                .err()
                .is_some_and(not_a_dir),
            "graph_file {spelling}"
        );
        assert!(
            source.read_dir(&path).err().is_some_and(not_a_dir),
            "read_dir {spelling}"
        );
    }
    assert!(crate::model::memory_graph::graph_file(&source, root, &root.join("x")).unwrap());
}

#[test]
fn layouts_open_or_refuse_alike() {
    let cases: &[(&str, &str, &[&str], bool)] = &[
        ("pages is a file", "", &["pages"], true),
        ("journals is a file", "", &["journals"], true),
        ("publish is a file", "", &["publish"], true),
        (
            "pages under a file",
            "{:pages-directory \"x/pages\"}",
            &["x"],
            false,
        ),
        (
            "journals under a file",
            "{:journals-directory \"x/j\"}",
            &["x"],
            false,
        ),
        ("assets is a file", "", &["assets"], false),
        (
            "NUL in a setting",
            "{:pages-directory \"pa\\u0000ges\"}",
            &[],
            false,
        ),
        ("trailing slash", "{:pages-directory \"pages/\"}", &[], true),
        ("a file as pages", "{:pages-directory \"x\"}", &["x"], true),
        // Every spelling of the setting is the folder `x`, so each answers as it does.
        (
            "a file spelled x/",
            "{:pages-directory \"x/\"}",
            &["x"],
            true,
        ),
        (
            "a file spelled x/.",
            "{:pages-directory \"x/.\"}",
            &["x"],
            true,
        ),
        (
            "a file spelled x//./",
            "{:pages-directory \"x//./\"}",
            &["x"],
            true,
        ),
        ("a dot name", "{:pages-directory \".private\"}", &[], true),
        ("a 256-byte name", LONG_NAME_CONFIG, &[], false),
        ("double slash", "{:pages-directory \"a//pages\"}", &[], true),
        (
            "dot component",
            "{:pages-directory \"a/./pages\"}",
            &[],
            true,
        ),
    ];
    let mut wrong = Vec::new();
    for (case, config, as_files, opens) in cases {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::create_dir_all(root.join("journals")).unwrap();
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::write(root.join("pages/a.md"), "- a\n").unwrap();
        for rel in *as_files {
            let path = root.join(rel);
            if path.is_dir() {
                std::fs::remove_dir_all(&path).unwrap();
            }
            std::fs::write(path, "x").unwrap();
        }
        if !config.is_empty() {
            std::fs::create_dir_all(root.join("logseq")).unwrap();
            std::fs::write(root.join("logseq/config.edn"), config).unwrap();
        }
        let disk = open_disk(root).map(|(store, _)| store.close()).is_ok();
        let memory = WholeGraph::from_files(files_under(root), Vec::new(), false).is_ok();
        if disk != *opens || memory != disk {
            wrong.push(format!(
                "{case}: expected {opens}, disk {disk}, memory {memory}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A pages directory configured 256 names deep, none, half or all but the
/// last of them present (a partial sync), opens on both sources, as a missing
/// directory does. Run with `--nocapture` for the disk open's time.
#[test]
fn a_deep_missing_pages_directory_opens() {
    let depth = 256;
    let spelling = vec!["n"; depth].join("/");
    let mut wrong = Vec::new();
    for present in [0, depth / 2, depth - 1] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::create_dir_all(root.join("journals")).unwrap();
        std::fs::create_dir_all(root.join("logseq")).unwrap();
        let config = format!("{{:pages-directory \"{spelling}\"}}");
        std::fs::write(root.join("logseq/config.edn"), config).unwrap();
        if present > 0 {
            std::fs::create_dir_all(root.join(vec!["n"; present].join("/"))).unwrap();
        }
        let started = std::time::Instant::now();
        let disk = open_disk(root).map(|(store, _)| store.close());
        let took = started.elapsed();
        let memory = WholeGraph::from_files(files_under(root), Vec::new(), false);
        eprintln!("depth {depth}, {present} present: disk open {took:?}");
        if let Err(error) = &disk {
            wrong.push(format!("{present} present: disk {error:?}"));
        }
        if let Err(error) = &memory {
            wrong.push(format!("{present} present: memory {error:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

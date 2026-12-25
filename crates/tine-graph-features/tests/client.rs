use std::path::PathBuf;
use tine_base::format::Format;

/// Renames are the page host's (STEP3 §7): each runs through a host started
/// for it under its own app data, as the app's graph binding runs one.
fn hosted<T>(
    store: &std::sync::Arc<tine_store::Store>,
    run: impl FnOnce(&tine_pagehost::PageHost) -> T,
) -> T {
    let app_data = tempfile::tempdir().unwrap();
    let host = tine_pagehost::PageHost::start_for_tests(store, app_data.path()).unwrap();
    run(&host)
}

mod fs {
    pub use std::fs::*;
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};

    pub fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = path.as_ref();
        let root = path
            .ancestors()
            .find(|dir| dir.join("pages").is_dir())
            .or_else(|| path.parent())
            .unwrap();
        let temp = root.join(format!(
            ".client-fixture-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&temp, bytes)?;
        std::fs::rename(&temp, path)
    }
}

use tine_engine::Content;
use tine_ops::assets;
use tine_ops::config;
use tine_ops::guide;
use tine_ops::pages;
use tine_ops::pdf::{Highlight, Position, Rect};
use tine_ops::pdf_graph as pdf;
use tine_pagehost::{conflicts, journals};
use tine_store::{Area, FaultPoint, Store};

fn assert_disk_tree(root: &std::path::Path, test: &str, case: &str) {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(test)
        .join(case);
    let actual = disk_tree(root);
    let mut expected: Vec<(String, Vec<u8>)> = disk_tree(&fixture)
        .into_iter()
        .map(|(path, bytes)| {
            if let Some((_, leaf)) = path
                .strip_prefix("logseq/.tine-trash/")
                .and_then(|rest| rest.split_once("__"))
            {
                let mapped = if leaf == "child.md" && case == "namespace" {
                    "pages_a___child.md".to_owned()
                } else {
                    let folder = if test.starts_with("journal_clients_") || leaf == "Loose.md" {
                        "journals"
                    } else {
                        "pages"
                    };
                    format!("{folder}_{leaf}")
                };
                (format!("logseq/.recycle/__{mapped}"), bytes)
            } else {
                (path, bytes)
            }
        })
        .collect();
    expected.sort();
    for (index, (path, bytes)) in expected.iter().enumerate() {
        match actual.get(index) {
            Some((found_path, found)) if found_path == path => {
                assert_eq!(found, bytes, "first differing path: {path}")
            }
            Some((found_path, _)) => panic!("first differing path: {path} (found {found_path})"),
            None => panic!("first differing path: {path} (missing)"),
        }
    }
    if let Some((path, _)) = actual.get(expected.len()) {
        panic!("first differing path: {path} (unexpected)");
    }
}

fn assert_json_value(actual: serde_json::Value, test: &str, case: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(test)
        .join(case)
        .join("expected.json");
    let expected: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(actual, expected, "{test}/{case}");
}

fn assert_fixture_file(root: &std::path::Path, test: &str, case: &str, rel: &str) {
    let expected = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(test)
        .join(case)
        .join(rel);
    assert_eq!(
        fs::read(root.join(rel)).unwrap(),
        fs::read(expected).unwrap(),
        "first differing path: {rel}"
    );
}

fn disk_tree(root: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                walk(root, &path, out);
            } else {
                let mut rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                if rel.contains("/.recycle/") {
                    if let Some((parent, file)) = rel.rsplit_once('/') {
                        if let Some((_, name)) = file.split_once("__") {
                            rel = format!("{parent}/__{name}");
                        }
                    }
                }
                out.push((rel, fs::read(path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

fn fixture(label: &str) -> (PathBuf, std::sync::Arc<Store>) {
    let root = crate::test_support::fresh_dir(&format!("tine-client-{label}-"));
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("assets")).unwrap();
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    (root, store)
}

#[test]
fn source_scan_guard_clients_touch_no_path() {
    let _integration_guard = crate::integration_lock();
    for (name, source) in [
        ("lib", include_str!("../src/lib.rs")),
        ("assets", include_str!("../../tine-ops/src/assets.rs")),
        (
            "conflicts",
            include_str!("../../tine-pagehost/src/conflicts.rs"),
        ),
        (
            "conflicts/queue",
            include_str!("../../tine-pagehost/src/conflicts/queue.rs"),
        ),
        ("config", include_str!("../../tine-ops/src/config.rs")),
        (
            "custom_css",
            include_str!("../../tine-ops/src/custom_css.rs"),
        ),
        (
            "journals",
            include_str!("../../tine-pagehost/src/journals.rs"),
        ),
        (
            "journal_ops",
            include_str!("../../tine-ops/src/journals.rs"),
        ),
        ("pages", include_str!("../../tine-ops/src/pages.rs")),
        (
            "pages/merge_payload",
            include_str!("../../tine-ops/src/pages/merge_payload.rs"),
        ),
        ("pdf", include_str!("../../tine-ops/src/pdf_graph.rs")),
        ("guide", include_str!("../../tine-ops/src/guide.rs")),
        ("print", include_str!("../../tine-render/src/print.rs")),
        ("publish", include_str!("../../tine-render/src/publish.rs")),
        ("render", include_str!("../../tine-render/src/render.rs")),
    ] {
        for forbidden in [
            "std::fs",
            "std::path",
            "File::open",
            "File::create",
            "OpenOptions",
            "read_dir",
            "canonicalize",
            ".join(",
            "tine_store::model",
        ] {
            if matches!(name, "render" | "pages") && forbidden == ".join(" {
                continue; // Rendered text, page error messages and embedded JavaScript join strings.
            }
            if name == "guide" && forbidden == "std::path" {
                continue; // Public API accepts the device parent folder for graph creation.
            }
            if matches!(name, "assets" | "pages" | "custom_css") && forbidden == "std::path" {
                continue; // Existing-file paths are validated OS hand-offs, not graph I/O.
            }
            assert!(
                !source.contains(forbidden),
                "Clients touch no path: {name} contains {forbidden}"
            );
        }
    }
}

/// Canonical bytes of every Guide page, paired with its title, read from the
/// bundled templates. The Guide's text lives in exactly one place (the
/// templates); no test restates it.
fn guide_pages() -> impl Iterator<Item = (&'static str, &'static str)> {
    tine_ops::guide::GUIDE_TEMPLATES
        .iter()
        .map(|template| (template.title, template.markdown))
}

/// Independent oracle for the page file names: the folder's file-name format
/// is spelled out here (`/` -> `___` for the triple-lowbar config the demo
/// ships, `/` -> `%2F` for a graph with no config) instead of calling the
/// encoder under test. Titles outside the plain alphabet below would need real
/// escaping, so the oracle refuses them rather than guessing.
fn guide_file_name(title: &str, separator: &str) -> String {
    assert!(
        title
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " /&,-'".contains(c)),
        "extend the independent file-name oracle for {title:?}"
    );
    format!("{}.md", title.replace('/', separator))
}

/// Every file of a freshly seeded Guide graph, expected from the canonical
/// template bytes only. Its `logseq/tine-graph-id` is random: `assert_new_graph_is` checks it.
fn expected_demo_tree() -> std::collections::BTreeMap<String, Vec<u8>> {
    let mut tree = std::collections::BTreeMap::new();
    tree.insert(
        "logseq/config.edn".to_string(),
        tine_config::NEW_GRAPH_CONFIG_EDN.as_bytes().to_vec(),
    );
    tree.insert(
        "assets/quick-capture.png".to_string(),
        tine_ops::guide::QUICK_CAPTURE_PNG.to_vec(),
    );
    for (title, markdown) in guide_pages() {
        tree.insert(
            format!("pages/{}", guide_file_name(title, "___")),
            markdown.as_bytes().to_vec(),
        );
    }
    tree
}

/// A graph that Tine creates is `expected` and an id of its own, from the start.
fn assert_new_graph_is(
    root: &std::path::Path,
    expected: &std::collections::BTreeMap<String, Vec<u8>>,
) -> String {
    let probe = tine_store::link_identity::LinkProbe::Identity;
    let id = Store::read_link_identity_at(root, probe).identity.unwrap();
    let id = id.expect("a new graph has its id");
    let mut expected = expected.clone();
    let file = "logseq/tine-graph-id".to_string();
    expected.insert(file, format!("{id}\n").into_bytes());
    assert_tree_is(root, &expected);
    id
}

fn assert_tree_is(root: &std::path::Path, expected: &std::collections::BTreeMap<String, Vec<u8>>) {
    let actual: std::collections::BTreeMap<String, Vec<u8>> = disk_tree(root).into_iter().collect();
    for (path, bytes) in expected {
        match actual.get(path) {
            Some(found) => assert!(found == bytes, "first differing path: {path}"),
            None => panic!("first differing path: {path} (missing)"),
        }
    }
    if let Some(path) = actual.keys().find(|path| !expected.contains_key(*path)) {
        panic!("first differing path: {path} (unexpected)");
    }
}

#[test]
fn guide_creation_writes_the_bundled_templates_and_chooses_a_folder() {
    let _integration_guard = crate::integration_lock();
    // Literal spot checks pin the independent file-name oracle itself.
    let tree = expected_demo_tree();
    assert_eq!(
        tree.len(),
        28 + 2,
        "28 Guide pages, config.edn and the screenshot"
    );
    for name in [
        "pages/Welcome to Tine.md",
        "pages/Features___Sheets.md",
        "pages/Feature showcase.md",
        "pages/Reference___Files, external edits, and backups.md",
        "pages/Features___Tips & shortcuts.md",
    ] {
        assert!(tree.contains_key(name), "{name}");
    }
    let (empty, _) = fixture("demo-empty-new");
    fs::remove_dir(empty.join("pages")).unwrap();
    fs::remove_dir(empty.join("assets")).unwrap();
    let empty_root = guide::create_demo_graph(&empty, "notes").unwrap();
    assert_eq!(empty_root, empty.join("notes"));
    assert_new_graph_is(&empty_root, &tree);

    let (parent, _) = fixture("demo-parent");
    fs::write(parent.join("keep"), b"keep").unwrap();
    let first =
        guide::create_demo_graph(&parent, &Store::suggest_graph_name(&parent).unwrap()).unwrap();
    assert_eq!(first, parent.join("notes"));
    let first_id = assert_new_graph_is(&first, &tree);
    let second =
        guide::create_demo_graph(&parent, &Store::suggest_graph_name(&parent).unwrap()).unwrap();
    assert_eq!(second, parent.join("notes-2"));
    assert_ne!(assert_new_graph_is(&second, &tree), first_id);
    assert_eq!(fs::read(parent.join("keep")).unwrap(), b"keep");

    let file = parent.join("file");
    fs::write(&file, b"x").unwrap();
    assert!(matches!(
        Store::create_graph(&file, "notes", &[]),
        Err(tine_store::OpenError::NotAFolder(_))
    ));
    assert!(matches!(
        Store::create_graph(std::path::Path::new(""), "notes", &[]),
        Err(tine_store::OpenError::NotAFolder(_))
    ));

    let (collision, _) = fixture("demo-collision");
    let duplicate = [
        (
            Area::Meta,
            "config.edn".to_string(),
            b"{:custom true}\n".to_vec(),
        ),
        (Area::Assets, "same.bin".to_string(), b"first".to_vec()),
        (Area::Assets, "same.bin".to_string(), b"second".to_vec()),
    ];
    assert!(matches!(
        Store::create_graph(&collision, "notes", &duplicate),
        Err(tine_store::OpenError::CreateFailed { .. })
    ));
    assert_eq!(
        fs::read(collision.join("notes/assets/same.bin")).unwrap(),
        b"first"
    );
    assert_eq!(
        fs::read(collision.join("notes/logseq/config.edn")).unwrap(),
        b"{:custom true}\n"
    );
}

#[test]
fn guide_copy_rewrites_inter_guide_links_and_keeps_existing_files() {
    let _integration_guard = crate::integration_lock();
    // Independent rewrite oracle: a Guide link `[[T]]` to a bundled page T
    // becomes `[[tine-guide/T]]` everywhere except inside fenced code, and a
    // leading `title:: T` line is renamed. Plain string work, no parser.
    fn rewritten(title: &str, markdown: &str, fenced_links: &mut usize) -> String {
        let mut out = String::new();
        let mut in_fence = false;
        for line in markdown.split_inclusive('\n') {
            if line.trim_start().starts_with("```") || line.trim_start().starts_with("- ```") {
                in_fence = !in_fence;
            }
            let mut line = line.to_string();
            for (other, _) in guide_pages() {
                let link = format!("[[{other}]]");
                if in_fence {
                    *fenced_links += line.matches(&link).count();
                } else {
                    line = line.replace(&link, &format!("[[tine-guide/{other}]]"));
                }
            }
            out.push_str(&line);
        }
        match out.strip_prefix(&format!("title:: {title}\n")) {
            Some(rest) => format!("title:: tine-guide/{title}\n{rest}"),
            None => out,
        }
    }
    let mut fenced_links = 0;
    let mut copies = std::collections::BTreeMap::new();
    for (title, markdown) in guide_pages() {
        copies.insert(
            format!(
                "pages/{}",
                guide_file_name(&format!("tine-guide/{title}"), "%2F")
            ),
            rewritten(title, markdown, &mut fenced_links).into_bytes(),
        );
    }
    assert!(
        fenced_links > 0,
        "the oracle's fenced-code branch must be exercised by a real Guide page"
    );
    // Literal anchors, so the oracle cannot drift together with the rewrite.
    let welcome =
        String::from_utf8_lossy(&copies["pages/tine-guide%2FWelcome to Tine.md"]).into_owned();
    assert!(welcome.contains("[[tine-guide/Project/Roadmap]] \u{2014} click it."));
    let showcase =
        String::from_utf8_lossy(&copies["pages/tine-guide%2FFeature showcase.md"]).into_owned();
    assert!(showcase.starts_with("title:: tine-guide/Feature showcase\n"));
    assert!(showcase
        .contains("- Labelled page link: [read the welcome]([[tine-guide/Welcome to Tine]])."));

    let sheets = "pages/tine-guide%2FFeatures%2FSheets.md";
    for (case_idx, case) in ["empty", "page", "asset", "asset_dir"]
        .into_iter()
        .enumerate()
    {
        let (new_root, store) = fixture(&format!("guide-{case}-new"));
        let mut expected = copies.clone();
        expected.insert(
            "assets/quick-capture.png".to_string(),
            tine_ops::guide::QUICK_CAPTURE_PNG.to_vec(),
        );
        if case == "page" {
            let name = tine_ops::guide::guide_copy_page_name("Features/Sheets");
            let file = format!(
                "{}.md",
                tine_names::encode_page_name(
                    &name,
                    tine_config::Config::default().file_name_format
                )
            );
            fs::write(new_root.join("pages").join(&file), b"existing").unwrap();
            expected.insert(sheets.to_string(), b"existing".to_vec());
        }
        if case == "asset" {
            fs::write(new_root.join("assets/quick-capture.png"), b"existing").unwrap();
            expected.insert("assets/quick-capture.png".to_string(), b"existing".to_vec());
        }
        if case == "asset_dir" {
            fs::create_dir(new_root.join("assets/quick-capture.png")).unwrap();
            expected.remove("assets/quick-capture.png");
        }
        store.refresh(tine_store::Depth::Stamps).unwrap();
        let actual = hosted(&store, |host| {
            guide::copy_guide_into_graph(&store, host, "Features/Sheets")
        })
        .unwrap();
        if case == "page" {
            assert!(actual
                .skipped_pages
                .contains(&tine_ops::guide::guide_copy_page_name("Features/Sheets")));
        }
        if case == "asset" || case == "asset_dir" {
            assert!(!actual
                .copied_assets
                .contains(&"quick-capture.png".to_string()));
        }
        assert_json_value(
            serde_json::to_value(actual).unwrap(),
            "guide_copy_matches_legacy_independent_steps",
            match case_idx {
                0 => "copy_value_empty",
                1 => "copy_value_page",
                2 => "copy_value_asset",
                3 => "copy_value_asset_dir",
                _ => unreachable!(),
            },
        );
        assert_tree_is(&new_root, &expected);
    }
    let (_, store) = fixture("guide-unknown");
    assert_eq!(
        hosted(&store, |host| guide::copy_guide_into_graph(
            &store, host, "missing"
        ))
        .unwrap_err()
        .to_string(),
        "unknown bundled guide page"
    );
}

#[test]
fn config_setters_match_legacy_values_and_bytes() {
    let _integration_guard = crate::integration_lock();
    type New = fn(&Store) -> std::io::Result<()>;
    let operations: [(&str, New); 11] = [
        ("favorites", |s| {
            crate::favorites_config::replace_favorites(s, &["A] B".into()], None)
        }),
        ("workflow", |s| config::set_preferred_workflow(s, "todo")),
        ("timetracking", |s| {
            config::set_timetracking_enabled(s, false)
        }),
        ("brackets", |s| config::set_show_brackets(s, false)),
        ("doc_mode", |s| {
            config::set_doc_mode_enter_for_new_block(s, true)
        }),
        ("outdenting", |s| config::set_logical_outdenting(s, true)),
        ("guide", |s| config::set_guide_announced(s, true)),
        ("format", |s| config::set_preferred_format(s, Format::Org)),
        ("journal_title", |s| {
            config::set_journal_page_title_format(s, "yyyy-MM-dd")
        }),
        ("template", |s| {
            config::set_default_journal_template(s, Some("Daily \"A\""))
        }),
        ("week", |s| config::set_start_of_week(s, 6)),
    ];
    let cases = [
        ("typical", Some("{:favorites [\"Old\"] :preferred-workflow :now :feature/enable-timetracking? true :ui/show-brackets? true :shortcut/doc-mode-enter-for-new-block? false :editor/logical-outdenting? false :tine/guide-announced? false :preferred-format \"Markdown\" :journal/page-title-format \"MMM do, yyyy\" :default-templates {:journals \"Old\" :pages \"P\"} :start-of-week 0}\n")),
        ("missing", Some("{:unrelated 42}\n")),
        ("absent", None),
        ("comments", Some("{ ; :favorites [\"comment\"]\n :favorites ; odd spacing\n [\"Old\"]\n :preferred-workflow  ; comment\n :now\n :start-of-week   2\n :default-templates { :pages \"P\" ; keep\n :journals \"Old\"}}\n")),
    ];
    for (op_name, new) in operations {
        for (case_name, input) in cases {
            let (new_root, store) = fixture(&format!("config-{op_name}-{case_name}-new"));
            fs::create_dir_all(new_root.join("logseq")).unwrap();
            if let Some(input) = input {
                fs::write(new_root.join("logseq/config.edn"), input).unwrap();
            }
            store.refresh(tine_store::Depth::Stamps).unwrap();
            let actual = new(&store);
            assert!(actual.is_ok(), "{op_name}/{case_name}: {actual:?}");
            assert_disk_tree(
                &new_root,
                "config_setters_match_legacy_values_and_bytes",
                &format!("{op_name}_{case_name}"),
            );
        }
    }
}

#[test]
fn config_setters_insert_qualified_keys_in_namespaced_roots() {
    let _integration_guard = crate::integration_lock();
    type Setter = fn(&Store) -> std::io::Result<()>;
    type ReadsBack = fn(&tine_config::Config) -> bool;
    let operations: [(Setter, &str, ReadsBack); 8] = [
        (
            |s| config::set_show_brackets(s, false),
            ":ui/show-brackets? false",
            |c| !c.show_brackets,
        ),
        (
            |s| config::set_timetracking_enabled(s, false),
            ":feature/enable-timetracking? false",
            |c| !c.enable_timetracking,
        ),
        (
            |s| config::set_enable_tooltip(s, false),
            ":ui/enable-tooltip? false",
            |c| !c.enable_tooltip,
        ),
        (
            |s| config::set_doc_mode_enter_for_new_block(s, true),
            ":shortcut/doc-mode-enter-for-new-block? true",
            |c| c.doc_mode_enter_for_new_block,
        ),
        (
            |s| config::set_logical_outdenting(s, true),
            ":editor/logical-outdenting? true",
            |c| c.logical_outdenting,
        ),
        (
            |s| config::set_guide_announced(s, true),
            ":tine/guide-announced? true",
            |c| c.guide_announced,
        ),
        (
            |s| config::set_journal_page_title_format(s, "yyyy-MM-dd"),
            r#":journal/page-title-format "yyyy-MM-dd""#,
            |c| c.journal_page_title_format.as_deref() == Some("yyyy-MM-dd"),
        ),
        (
            |s| {
                crate::favorites_config::replace_favorites(
                    s,
                    &["Starred".into()],
                    Some("Favorites"),
                )
            },
            ":_/favorites [\"Starred\"]\n\n :tine/favorites-page \"Favorites\"",
            |c| c.favorites == ["Starred"] && c.favorites_page.as_deref() == Some("Favorites"),
        ),
    ];
    let mut failures = Vec::new();
    for prefix in ["#:ui", "^:meta #:ui", "#^:meta #:ui"] {
        for (setter, entry, reads_back) in operations {
            let (root, store) = fixture("config-namespaced-insert");
            fs::create_dir_all(root.join("logseq")).unwrap();
            let path = root.join("logseq/config.edn");
            let source = format!("{prefix}{{}}\n");
            fs::write(&path, &source).unwrap();
            store.refresh(tine_store::Depth::Stamps).unwrap();
            if let Err(error) = setter(&store) {
                assert_eq!(fs::read_to_string(&path).unwrap(), source);
                failures.push(format!("{prefix} / {entry}: {error}"));
                continue;
            }
            let saved = fs::read_to_string(&path).unwrap();
            assert_eq!(saved, format!("{prefix}{{\n {entry}\n}}\n"));
            assert!(tine_base::edn::parse_strict(&saved).is_some(), "{saved}");
            let settings = store.config();
            assert_eq!(settings.source(), Some(saved.as_str()));
            assert!(reads_back(&settings), "{saved}");
        }
    }
    assert!(
        failures.is_empty(),
        "settings refused:\n{}",
        failures.join("\n")
    );
}

#[test]
fn custom_css_matches_legacy_present_absent_and_unreadable() {
    let _integration_guard = crate::integration_lock();
    for (index, (name, contents)) in [
        ("present", Some(b"body { color: red }".as_slice())),
        ("absent", None),
        ("unreadable", Some(b"\xff".as_slice())),
    ]
    .into_iter()
    .enumerate()
    {
        let (root, store) = fixture(&format!("custom-css-{name}"));
        fs::create_dir_all(root.join("logseq")).unwrap();
        if let Some(contents) = contents {
            fs::write(root.join("logseq/custom.css"), contents).unwrap();
        }
        let css = tine_ops::custom_css::read_graph_stylesheet(&store).map(|(text, _)| text);
        match index {
            0 => assert_eq!(css.unwrap(), "body { color: red }"),
            1 => assert_eq!(css.unwrap(), ""),
            2 => assert_eq!(css.unwrap_err().kind(), std::io::ErrorKind::InvalidData),
            _ => unreachable!(),
        }
    }
}

#[test]
fn config_retry_reapplies_edit_over_external_write() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture("config-retry");
    fs::create_dir_all(root.join("logseq")).unwrap();
    fs::write(root.join("logseq/config.edn"), "{:start-of-week 0}\n").unwrap();
    store.inject_fault(FaultPoint::Stage2ConfigExternal);
    config::set_start_of_week(&store, 6).unwrap();
    let actual = fs::read_to_string(root.join("logseq/config.edn")).unwrap();
    assert!(actual.contains(":external true"), "{actual}");
    assert!(actual.contains(":start-of-week 6"), "{actual}");
}

#[test]
fn config_invalid_utf8_error_keeps_its_cause_in_the_typed_config_family() {
    let _integration_guard = crate::integration_lock();
    let (new_root, store) = fixture("config-invalid-utf8-new");
    fs::create_dir_all(new_root.join("logseq")).unwrap();
    fs::write(new_root.join("logseq/config.edn"), b"\xff").unwrap();
    let error = config::set_start_of_week(&store, 1).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(
        error.to_string(),
        "config-unreadable: the file is not UTF-8 text"
    );
    assert_eq!(
        fs::read(new_root.join("logseq/config.edn")).unwrap(),
        b"\xff"
    );
}

#[test]
fn config_invalid_utf8_seen_at_open_has_the_same_cause_as_one_read_at_save() {
    // The store's own config read (at open, or when the watcher delivers the
    // file) and the settings save's read are two producers of one refusal:
    // the text must not depend on which saw the file first.
    let _integration_guard = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-client-config-invalid-utf8-open-");
    fs::create_dir_all(root.join("logseq")).unwrap();
    fs::write(root.join("logseq/config.edn"), b"\xff").unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    let error = config::set_start_of_week(&store, 1).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(
        error.to_string(),
        "config-unreadable: the file is not UTF-8 text"
    );
    assert_eq!(fs::read(root.join("logseq/config.edn")).unwrap(), b"\xff");
}

#[test]
fn conflict_clients_match_legacy_values_and_disk_bytes() {
    let _integration_guard = crate::integration_lock();
    let (new_root, store) = fixture("conflict-matrix-new");
    let host = crate::test_host(&store);
    let conflict_name = "Foo.sync-conflict-20260705-120000-ABCDEFG.md";
    fs::create_dir_all(new_root.join("journals")).unwrap();
    fs::write(new_root.join("pages/Foo.md"), "- mine\n").unwrap();
    fs::write(new_root.join("pages").join(conflict_name), "- theirs\n").unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert_json_value(
        serde_json::to_value(conflicts::list_sync_conflicts(&store).unwrap()).unwrap(),
        "conflict_clients_match_legacy_values_and_disk_bytes",
        "sync_conflicts",
    );
    let conflict = format!("pages/{conflict_name}");
    let new_diff = conflicts::sync_conflict_diff(&store, "pages/Foo.md", &conflict, &[])
        .unwrap()
        .unwrap();
    assert_json_value(
        serde_json::to_value(&new_diff).unwrap(),
        "conflict_clients_match_legacy_values_and_disk_bytes",
        "sync_conflict_diff",
    );
    conflicts::resolve_sync_conflict(
        &store,
        &host,
        "pages/Foo.md",
        &conflict,
        &new_diff
            .rows
            .iter()
            .map(|row| (row.id.clone(), "mine".into()))
            .collect(),
        &new_diff.base_rev,
        &new_diff.conflict_rev,
        None,
        &[],
        "union",
    )
    .unwrap();
    assert_disk_tree(
        &new_root,
        "conflict_clients_match_legacy_values_and_disk_bytes",
        "resolved_conflict",
    );

    // The separate discard operation preserves the same bytes too.
    fs::write(new_root.join("pages").join(conflict_name), "- next\n").unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    conflicts::trash_sync_conflict(&store, None, &conflict).unwrap();
    assert_disk_tree(
        &new_root,
        "conflict_clients_match_legacy_values_and_disk_bytes",
        "discarded_conflict",
    );
}

#[test]
fn journal_clients_match_legacy_feed_conflicts_read_trash_and_migration() {
    let _integration_guard = crate::integration_lock();
    let (new_root, store) = fixture("journal-matrix-new");
    let host = crate::test_host(&store);
    fs::create_dir_all(new_root.join("journals")).unwrap();
    for (name, body) in [
        ("2026_06_18.md", "- canonical\n"),
        ("Jun 18th, 2026.org", "- duplicate\n"),
        ("Jun 19th, 2026.md", "- migrate\n"),
        ("Jun 20th, 2026.md", "- occupied\n"),
        ("2026_06_20.md", "- keeper\n"),
    ] {
        fs::write(new_root.join("journals").join(name), body).unwrap();
    }
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let new_feed = tine_interface::journals::feed_journals_desc_through(
        &store,
        tine_names::Day::from_ordinal(20260620).unwrap(),
    )
    .unwrap();
    assert_eq!(
        new_feed
            .iter()
            .map(|(day, _)| day.ordinal())
            .collect::<Vec<_>>(),
        &[20260620, 20260619, 20260618]
    );
    assert_json_value(
        serde_json::to_value(journals::journal_conflicts(&store).unwrap()).unwrap(),
        "journal_clients_match_legacy_feed_conflicts_read_trash_and_migration",
        "journal_conflicts",
    );
    assert_eq!(
        tine_ops::journals::read_journal_file(&store, "Jun 18th, 2026.org").unwrap(),
        "- duplicate\n"
    );
    // One deliberate difference: v0.6.5 renamed `Jun 18th, 2026.org` beside
    // `2026_06_18.md` (an md/org twin). It is not proposed (stale confirmations
    // are refused: tests/journal_migrations.rs), so it stays, listed by
    // `journal_conflicts`. Every other file matches.
    let listed = tine_ops::journals::journal_filename_migrations(&store).unwrap();
    assert_eq!(
        format!("{listed:?}"),
        r#"[JournalFilenameMigration { from: "Jun 19th, 2026.md", to: "2026_06_19.md" }]"#
    );
    let migration = tine_ops::journals::migrate_journal_filenames(&store, &host, &listed).unwrap();
    assert_eq!((migration.migrated, migration.skipped.len()), (1, 0));
    assert!(new_root.join("journals/Jun 20th, 2026.md").exists());
    assert!(new_root.join("journals/Jun 18th, 2026.org").exists());
    assert!(!new_root.join("journals/2026_06_18.org").exists());
    assert_disk_tree(
        &new_root,
        "journal_clients_match_legacy_feed_conflicts_read_trash_and_migration",
        "after_migration",
    );
    tine_ops::journals::trash_journal_file(&store, &host, "Jun 20th, 2026.md").unwrap();
    assert_disk_tree(
        &new_root,
        "journal_clients_match_legacy_feed_conflicts_read_trash_and_migration",
        "after_trash",
    );
}

/// An external write lands on the sync copy at the second guard of its
/// trash (the fold's post step, host-only-writer DESIGN §3.4): the copy
/// keeps the external bytes and the error says the merge was saved. With
/// no decisions the fold keeps both sides (L9-03).
#[test]
fn external_write_during_resolve_keeps_external_copy() {
    let _integration_guard = crate::integration_lock();
    use std::collections::HashMap;
    let (root, store) = fixture("resolve-external");
    let host = crate::test_host(&store);
    fs::write(root.join("pages/Foo.md"), "- mine\n").unwrap();
    let conflict = "pages/Foo.sync-conflict-20260705-120000-ABCDEFG.md";
    fs::write(root.join(conflict), "- theirs\n").unwrap();
    let diff = conflicts::sync_conflict_diff(&store, "pages/Foo.md", conflict, &[])
        .unwrap()
        .unwrap();
    store.inject_fault(FaultPoint::Stage2MismatchAt(0));
    let error = conflicts::resolve_sync_conflict(
        &store,
        &host,
        "pages/Foo.md",
        conflict,
        &HashMap::new(),
        &diff.base_rev,
        &diff.conflict_rev,
        None,
        &[],
        "union",
    )
    .unwrap_err();
    assert_eq!(
        error.to_string(),
        "The merge was saved, but the conflict copy changed on disk and was kept"
    );
    assert_eq!(
        fs::read(root.join("pages/Foo.md")).unwrap(),
        b"- mine\n- theirs\n"
    );
    assert_eq!(fs::read(root.join(conflict)).unwrap(), b"external stage-2");
}

#[test]
fn resolve_preblock_keep_choices_match_legacy_bytes() {
    let _integration_guard = crate::integration_lock();
    use std::collections::HashMap;
    for (index, choice) in ["mine", "theirs"].into_iter().enumerate() {
        let (new_root, store) = fixture(&format!("choice-{choice}-new"));
        let host = crate::test_host(&store);
        let conflict = "pages/Foo.sync-conflict-20260705-120000-ABCDEFG.md";
        fs::write(new_root.join("pages/Foo.md"), "alias:: mine\n- shared\n").unwrap();
        fs::write(new_root.join(conflict), "alias:: theirs\n- shared\n").unwrap();
        store.refresh(tine_store::Depth::Stamps).unwrap();
        let diff = conflicts::sync_conflict_diff(&store, "pages/Foo.md", conflict, &[])
            .unwrap()
            .unwrap();
        conflicts::resolve_sync_conflict(
            &store,
            &host,
            "pages/Foo.md",
            conflict,
            &HashMap::new(),
            &diff.base_rev,
            &diff.conflict_rev,
            None,
            &[],
            choice,
        )
        .unwrap();
        assert_disk_tree(
            &new_root,
            "resolve_preblock_keep_choices_match_legacy_bytes",
            match index {
                0 => "keep_mine",
                1 => "keep_theirs",
                _ => unreachable!(),
            },
        );
    }
}

/// A disk error writing the canonical file (the host's page write, as the
/// store's first step was before host-only-writer S1) skips the repair: the
/// legacy file keeps its name and bytes and no canonical file appears.
#[test]
fn failed_journal_repair_keeps_legacy_filename() {
    let _integration_guard = crate::integration_lock();
    use tine_pagehost::host_faults::{fail, Phase};
    let (root, store) = fixture("journal-repair-rollback");
    fail(Phase::PageTemp, std::io::ErrorKind::Other, 10_000);
    let host = crate::test_host(&store);
    fs::create_dir_all(root.join("journals")).unwrap();
    fs::write(root.join("journals/Jun 18th, 2026.md"), "- preserve\n").unwrap();
    let listed = tine_ops::journals::journal_filename_migrations(&store).unwrap();
    let migration = tine_ops::journals::migrate_journal_filenames(&store, &host, &listed).unwrap();
    assert_eq!(migration.migrated, 0);
    assert_eq!(migration.skipped.len(), 1, "{migration:?}");
    assert_eq!(
        fs::read(root.join("journals/Jun 18th, 2026.md")).unwrap(),
        b"- preserve\n"
    );
    assert!(!root.join("journals/2026_06_18.md").exists());
}

#[test]
fn save_and_stream_import_match_legacy_collision_names_and_bytes() {
    let _integration_guard = crate::integration_lock();
    let (a, store) = fixture("asset-new");
    assert_eq!(assets::save_asset(&store, "X", b"one").unwrap(), "X");
    assert_eq!(assets::save_asset(&store, "X", b"two").unwrap(), "X_1");
    assert_eq!(fs::read(a.join("assets/X_1")).unwrap(), b"two");
    let source = a.join("source.drawio.svg");
    fs::write(&source, b"diagram").unwrap();
    assert_eq!(
        assets::import_asset(
            &store,
            "source.drawio.svg",
            Content::Stream {
                source: fs::File::open(&source).unwrap(),
                max_bytes: u64::MAX
            }
        )
        .unwrap(),
        "source.drawio.svg"
    );
    assert_eq!(
        assets::import_asset(
            &store,
            "source.drawio.svg",
            Content::Stream {
                source: fs::File::open(&source).unwrap(),
                max_bytes: u64::MAX
            }
        )
        .unwrap(),
        "source_1.drawio.svg"
    );
    assert_eq!(
        fs::read(a.join("assets/source_1.drawio.svg")).unwrap(),
        b"diagram"
    );
}

#[test]
fn asset_collisions_put_the_counter_before_a_whole_compound_extension() {
    let _integration_guard = crate::integration_lock();
    // GH #38: the counter goes BEFORE `.drawio.svg` / `.excalidraw.png` so the
    // collided name still matches the editor affordance; a naive last-dot split
    // would give `flow.drawio_1.svg`. Matching is case-insensitive and keeps the
    // authored case. An ordinary double-dotted name splits on its last dot, and an
    // extensionless one just gets `_N`. Every name lands as a distinct file.
    let (root, store) = fixture("asset-compound-names");
    let mut landed = Vec::new();
    for (asked, expected) in [
        ("paper.pdf", "paper.pdf"),
        ("paper.pdf", "paper_1.pdf"),
        ("paper.pdf", "paper_2.pdf"),
        ("NOTES", "NOTES"),
        ("NOTES", "NOTES_1"),
        ("flow.drawio.svg", "flow.drawio.svg"),
        ("flow.drawio.svg", "flow_1.drawio.svg"),
        ("flow.drawio.svg", "flow_2.drawio.svg"),
        ("S.DRAWIO.SVG", "S.DRAWIO.SVG"),
        ("S.DRAWIO.SVG", "S_1.DRAWIO.SVG"),
        ("art.excalidraw.png", "art.excalidraw.png"),
        ("art.excalidraw.png", "art_1.excalidraw.png"),
        ("my.file.txt", "my.file.txt"),
        ("my.file.txt", "my.file_1.txt"),
    ] {
        assert_eq!(
            assets::save_asset(&store, asked, asked.as_bytes()).unwrap(),
            expected
        );
        landed.push(expected);
    }
    for name in landed {
        assert!(root.join("assets").join(name).is_file(), "{name} exists");
    }
    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_asset_name_that_leaves_assets_is_refused_by_every_import_door() {
    let _integration_guard = crate::integration_lock();
    // F5: a frontend-supplied name with a separator or a `.`/`..` component must
    // not reach outside `assets/`; a plain top-level name still works.
    let (root, store) = fixture("asset-traversal");
    for bad in ["../evil.md", "..", ".", "a/b.png", "a\\b.png", ""] {
        assert!(
            assets::save_asset(&store, bad, b"x").is_err(),
            "save must reject {bad:?}"
        );
        assert!(
            assets::choose_import_name(None, Some(bad)).is_err(),
            "import name must reject {bad:?}"
        );
    }
    assert!(!root.join("evil.md").exists());
    assert_eq!(
        assets::save_asset(&store, "ok.png", b"x").unwrap(),
        "ok.png"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn stream_cap_and_missing_trash_leave_no_asset() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture("cap");
    let source = root.join("oversize");
    fs::write(&source, b"123456").unwrap();
    assert!(assets::import_asset_file(
        &store,
        "capture",
        Content::Stream {
            source: fs::File::open(&source).unwrap(),
            max_bytes: 4
        }
    )
    .is_err());
    assert!(!root.join("assets/capture").exists());
    assert_eq!(
        assets::trash_asset(&store, "missing")
            .unwrap_err()
            .to_string(),
        "no such asset"
    );
}

#[test]
fn asset_import_creates_missing_assets_directory() {
    let _integration_guard = crate::integration_lock();
    let root = crate::test_support::fresh_dir("tine-missing-assets-");
    fs::create_dir_all(root.join("pages")).unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    assert_eq!(
        assets::save_asset(&store, "new.png", b"new").unwrap(),
        "new.png"
    );
    assert_eq!(fs::read(root.join("assets/new.png")).unwrap(), b"new");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn pdf_area_image_create_then_replace() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture("pdf");
    let name = pdf::write_pdf_area_image(&store, "paper.pdf", 2, "id", 42, b"first").unwrap();
    assert_eq!(name, "paper/2_id_42.png");
    pdf::write_pdf_area_image(&store, "paper.pdf", 2, "id", 42, b"second").unwrap();
    assert_eq!(
        fs::read(root.join("assets").join(&name)).unwrap(),
        b"second"
    );
}

fn highlight(id: &str) -> Highlight {
    Highlight {
        id: id.into(),
        page: 1,
        position: Position {
            page: 1,
            bounding: Rect {
                top: 0.0,
                left: 0.0,
                width: 1.0,
                height: 1.0,
                source_width: None,
                source_height: None,
            },
            rects: vec![],
        },
        color: "yellow".into(),
        text: Some(id.into()),
        image: None,
    }
}

#[test]
fn pdf_open_is_read_only_until_first_annotation() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture("pdf-read-only");
    let host = crate::test_host(&store);
    let before = disk_tree(&root);
    for _ in 0..2 {
        let state = pdf::open_pdf(&store, "paper.pdf", "Paper").unwrap();
        assert!(state.highlights.is_empty());
        assert_eq!(state.page, None);
        assert_eq!(
            disk_tree(&root),
            before,
            "I-2: reading a PDF must write nothing"
        );
    }
    let item = highlight("first");
    pdf::write_highlights(&store, &host, "paper.pdf", "Paper", &[item.clone()], &[]).unwrap();
    let annotated = disk_tree(&root);
    assert!(root.join("assets/paper.edn").exists());
    assert!(root.join("pages/hls__paper.md").exists());
    assert_eq!(
        pdf::open_pdf(&store, "paper.pdf", "Paper")
            .unwrap()
            .highlights,
        vec![item]
    );
    assert_eq!(disk_tree(&root), annotated);
}

#[test]
fn pdf_open_preserves_sidecars_and_never_repairs_missing_notes() {
    let _integration_guard = crate::integration_lock();
    for pdf_name in ["paper.pdf", "My Paper.pdf"] {
        for key in [
            tine_ops::pdf::asset_key(pdf_name),
            tine_ops::pdf::legacy_asset_key(pdf_name),
        ] {
            let (root, store) = fixture("pdf-existing-read-only");
            let item = highlight("existing");
            // An OG-written sidecar carrying view state (`:extra`).
            let raw = tine_ops::pdf::write_highlights(
                &[item.clone()],
                "{:highlights [] :extra {:page 2 :scale 1.5}}",
            );
            fs::write(root.join("assets").join(format!("{key}.edn")), raw).unwrap();
            for notes in [
                None,
                Some(("md", 1)),
                Some(("md", 60)),
                Some(("org", 1)),
                Some(("org", 60)),
            ] {
                if let Some((ext, blocks)) = notes {
                    fs::write(
                        root.join("pages").join(format!("hls__{key}.{ext}")),
                        format!("{} user notes\r\n", if ext == "org" { "*" } else { "-" })
                            .repeat(blocks),
                    )
                    .unwrap();
                }
                let before = disk_tree(&root);
                let mtimes: Vec<_> = before
                    .iter()
                    .map(|(rel, _)| fs::metadata(root.join(rel)).unwrap().modified().unwrap())
                    .collect();
                let state = pdf::open_pdf(&store, pdf_name, "Changed label").unwrap();
                assert_eq!(state.highlights, vec![item.clone()]);
                assert_eq!(state.page, Some(2));
                assert_eq!(state.scale, Some(1.5));
                assert_eq!(disk_tree(&root), before);
                for ((rel, _), modified) in before.iter().zip(mtimes) {
                    assert_eq!(
                        fs::metadata(root.join(rel)).unwrap().modified().unwrap(),
                        modified
                    );
                }
                if let Some((ext, _)) = notes {
                    fs::remove_file(root.join("pages").join(format!("hls__{key}.{ext}"))).unwrap();
                }
            }
        }
    }
}

#[test]
fn highlights_first_write_and_update_persist_both_artifacts() {
    let _integration_guard = crate::integration_lock();
    let (a, store) = fixture("hl-new");
    let host = crate::test_host(&store);
    for (items, base) in [
        (vec![highlight("a")], vec![]),
        (vec![highlight("a"), highlight("b")], vec![highlight("a")]),
    ] {
        pdf::write_highlights(&store, &host, "paper.pdf", "Paper", &items, &base).unwrap();
        for rel in ["assets/paper.edn", "pages/hls__paper.md"] {
            assert!(!fs::read(a.join(rel)).unwrap().is_empty(), "{rel}");
        }
    }
    assert_eq!(pdf::read_highlights(&store, "paper.pdf").len(), 2);
}

#[test]
fn highlight_save_preserves_external_recolour_when_local_value_is_unchanged() {
    let _integration_guard = crate::integration_lock();
    let (_root, store) = fixture("hl-external-recolour");
    let host = crate::test_host(&store);
    let loaded = highlight("a");
    pdf::write_highlights(&store, &host, "paper.pdf", "Paper", &[loaded.clone()], &[]).unwrap();
    let mut external = loaded.clone();
    external.color = "green".into();
    pdf::write_highlights(
        &store,
        &host,
        "paper.pdf",
        "Paper",
        &[external],
        &[loaded.clone()],
    )
    .unwrap();

    let mut added = highlight("b");
    added.color = "blue".into();
    pdf::write_highlights(
        &store,
        &host,
        "paper.pdf",
        "Paper",
        &[loaded.clone(), added],
        &[loaded.clone()],
    )
    .unwrap();
    let saved = pdf::read_highlights(&store, "paper.pdf");
    assert_eq!(
        saved[0].color, "green",
        "C1 #13: unchanged local highlights must retain external edits"
    );
}

#[test]
fn highlight_save_merges_disjoint_local_and_external_fields() {
    let _integration_guard = crate::integration_lock();
    let (_root, store) = fixture("hl-disjoint-fields");
    let host = crate::test_host(&store);
    let loaded = highlight("a");
    pdf::write_highlights(&store, &host, "paper.pdf", "Paper", &[loaded.clone()], &[]).unwrap();
    let mut external = loaded.clone();
    external.text = Some("external text".into());
    pdf::write_highlights(
        &store,
        &host,
        "paper.pdf",
        "Paper",
        &[external],
        &[loaded.clone()],
    )
    .unwrap();
    let mut local = loaded.clone();
    local.color = "blue".into();
    pdf::write_highlights(&store, &host, "paper.pdf", "Paper", &[local], &[loaded]).unwrap();
    let saved = pdf::read_highlights(&store, "paper.pdf");
    assert_eq!(saved[0].color, "blue");
    assert_eq!(
        saved[0].text.as_deref(),
        Some("external text"),
        "C1 #13: disjoint edits of one highlight must merge"
    );
}

#[test]
fn highlight_save_keeps_external_deletion_when_local_value_is_unchanged() {
    let _integration_guard = crate::integration_lock();
    let (_root, store) = fixture("hl-external-deletion");
    let host = crate::test_host(&store);
    let loaded = highlight("a");
    pdf::write_highlights(&store, &host, "paper.pdf", "Paper", &[loaded.clone()], &[]).unwrap();
    pdf::write_highlights(&store, &host, "paper.pdf", "Paper", &[], &[loaded.clone()]).unwrap();
    let committed = pdf::write_highlights(
        &store,
        &host,
        "paper.pdf",
        "Paper",
        &[loaded.clone()],
        &[loaded],
    )
    .unwrap();
    assert!(
        committed.is_empty(),
        "C1 #13: an unchanged local copy must not resurrect an externally deleted highlight"
    );
    assert!(pdf::read_highlights(&store, "paper.pdf").is_empty());
}

#[test]
fn highlight_save_conflicts_when_local_edit_meets_external_deletion() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture("hl-edit-after-delete");
    let host = crate::test_host(&store);
    let loaded = highlight("a");
    pdf::write_highlights(&store, &host, "paper.pdf", "Paper", &[loaded.clone()], &[]).unwrap();
    pdf::write_highlights(&store, &host, "paper.pdf", "Paper", &[], &[loaded.clone()]).unwrap();
    let before: Vec<_> = ["assets/paper.edn", "pages/hls__paper.md"]
        .iter()
        .map(|rel| fs::read(root.join(rel)).unwrap())
        .collect();
    let mut local = loaded.clone();
    local.color = "red".into();
    let error = pdf::write_highlights(&store, &host, "paper.pdf", "Paper", &[local], &[loaded])
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock);
    for (rel, expected) in ["assets/paper.edn", "pages/hls__paper.md"]
        .iter()
        .zip(before)
    {
        assert_eq!(fs::read(root.join(rel)).unwrap(), expected, "{rel}");
    }
    assert!(pdf::read_highlights(&store, "paper.pdf").is_empty());
}

#[test]
fn highlight_save_conflicts_when_local_deletion_meets_external_edit() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture("hl-delete-after-edit");
    let host = crate::test_host(&store);
    let loaded = highlight("a");
    pdf::write_highlights(&store, &host, "paper.pdf", "Paper", &[loaded.clone()], &[]).unwrap();
    let mut external = loaded.clone();
    external.color = "green".into();
    pdf::write_highlights(
        &store,
        &host,
        "paper.pdf",
        "Paper",
        &[external],
        &[loaded.clone()],
    )
    .unwrap();
    let before: Vec<_> = ["assets/paper.edn", "pages/hls__paper.md"]
        .iter()
        .map(|rel| fs::read(root.join(rel)).unwrap())
        .collect();
    let error =
        pdf::write_highlights(&store, &host, "paper.pdf", "Paper", &[], &[loaded]).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock);
    for (rel, expected) in ["assets/paper.edn", "pages/hls__paper.md"]
        .iter()
        .zip(before)
    {
        assert_eq!(fs::read(root.join(rel)).unwrap(), expected, "{rel}");
    }
    assert_eq!(pdf::read_highlights(&store, "paper.pdf")[0].color, "green");
}

#[test]
fn old_vs_new_matrix_on_identical_fixtures() {
    let _integration_guard = crate::integration_lock();
    let (a, store) = fixture("matrix-new");
    let host = crate::test_host(&store);
    fs::write(a.join("pages/Refs.md"), "- ![](../assets/referenced.png)\n").unwrap();
    fs::write(a.join("assets/referenced.png"), b"kept").unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let mut same_index = 0;
    let mut same = |rel: &str| {
        let cases = [
            "saved_photo",
            "second_photo",
            "first_stream",
            "second_stream",
            "captured_stream",
            "first_area_image",
            "replaced_area_image",
            "first_highlight",
            "first_highlight_notes",
            "second_highlight",
            "second_highlight_notes",
        ];
        let expected = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/old_vs_new_matrix_on_identical_fixtures")
            .join(cases[same_index])
            .join(rel);
        assert_eq!(
            fs::read(a.join(rel)).unwrap(),
            fs::read(expected).unwrap(),
            "first differing path: {rel}"
        );
        same_index += 1;
    };
    for (index, bytes) in [b"one".as_slice(), b"two".as_slice()]
        .into_iter()
        .enumerate()
    {
        assert_eq!(
            format!(
                "{:?}",
                assets::save_asset(&store, "photo.png", bytes).unwrap()
            ),
            match index {
                0 => "\"photo.png\"",
                1 => "\"photo_1.png\"",
                _ => unreachable!(),
            }
        );
    }
    same("assets/photo.png");
    same("assets/photo_1.png");
    let source = a.join("X");
    fs::write(&source, b"stream").unwrap();
    for (index, expected) in ["X", "X_1"].into_iter().enumerate() {
        let actual = assets::import_asset(
            &store,
            "X",
            Content::Stream {
                source: fs::File::open(&source).unwrap(),
                max_bytes: u64::MAX,
            },
        )
        .unwrap();
        assert_eq!(actual, expected);
        assert_eq!(
            format!("{:?}", actual),
            match index {
                0 => "\"X\"",
                1 => "\"X_1\"",
                _ => unreachable!(),
            }
        );
        same(&format!("assets/{expected}"));
    }
    assert_eq!(
        format!(
            "{:?}",
            assets::import_asset_file(
                &store,
                "capture",
                Content::Stream {
                    source: fs::File::open(&source).unwrap(),
                    max_bytes: 100,
                },
            )
            .unwrap()
        ),
        "\"capture\""
    );
    same("assets/capture");
    let same_time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    for name in ["photo.png", "photo_1.png", "X", "X_1", "capture"] {
        // Setting times needs write access on Windows (FILE_WRITE_ATTRIBUTES).
        fs::File::options()
            .write(true)
            .open(a.join("assets").join(name))
            .unwrap()
            .set_modified(same_time)
            .unwrap();
    }
    let new_orphans = assets::orphan_assets(&store)
        .unwrap()
        .into_iter()
        .map(|a| (a.name, a.size, a.modified))
        .collect::<Vec<_>>();
    assert!(!new_orphans
        .iter()
        .any(|(name, _, _)| name == "referenced.png"));
    assert_eq!(format!("{:?}", new_orphans), "[(\"X\", 6, Some(1700000000)), (\"X_1\", 6, Some(1700000000)), (\"capture\", 6, Some(1700000000)), (\"photo.png\", 3, Some(1700000000)), (\"photo_1.png\", 3, Some(1700000000))]");
    assert_eq!(
        format!(
            "{:?}",
            assets::trash_asset(&store, "missing")
                .unwrap_err()
                .to_string()
        ),
        "\"no such asset\""
    );
    assets::trash_asset(&store, "photo.png").unwrap();
    assert!(!a.join("assets/photo.png").exists());
    let trash_payloads = |root: &PathBuf| {
        let mut files = fs::read_dir(root.join("logseq/.recycle"))
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let name = entry.file_name().to_string_lossy().into_owned();
                (
                    name.split_once("__").unwrap().1.to_owned(),
                    fs::read(entry.path()).unwrap(),
                )
            })
            .collect::<Vec<_>>();
        files.sort();
        files
    };
    assert_eq!(
        format!("{:?}", trash_payloads(&a)),
        "[(\"assets_photo.png\", [111, 110, 101])]"
    );

    for (index, bytes) in [b"first".as_slice(), b"second".as_slice()]
        .into_iter()
        .enumerate()
    {
        assert_eq!(
            format!(
                "{:?}",
                pdf::write_pdf_area_image(&store, "paper.pdf", 2, "area", 42, bytes).unwrap()
            ),
            match index {
                0 => "\"paper/2_area_42.png\"",
                1 => "\"paper/2_area_42.png\"",
                _ => unreachable!(),
            }
        );
        same("assets/paper/2_area_42.png");
    }
    assert_eq!(
        format!(
            "{:?}",
            pdf::write_pdf_area_image(&store, "paper.pdf", 2, "../escape", 42, b"x")
                .unwrap_err()
                .to_string()
        ),
        "\"bad asset name\""
    );
    assert_eq!(
        format!("{:?}", pdf::open_pdf(&store, "paper.pdf", "Paper").unwrap()),
        "PdfState { highlights: [], page: None, scale: None }"
    );
    // Martin 2026-10-04: opening intentionally differs from eager legacy writes.
    assert!(!a.join("assets/paper.edn").exists());
    assert!(!a.join("pages/hls__paper.md").exists());
    // A pre-existing OG sidecar that carries view state; Tine only reads it.
    fs::write(
        a.join("assets/paper.edn"),
        "{:highlights [] :extra {:page 3 :scale 1.5}}\n",
    )
    .unwrap();
    for (items, base) in [
        (vec![highlight("a")], vec![]),
        (vec![highlight("a"), highlight("b")], vec![highlight("a")]),
    ] {
        pdf::write_highlights(&store, &host, "paper.pdf", "Paper", &items, &base).unwrap();
        same("assets/paper.edn");
        same("pages/hls__paper.md");
    }
    assert_eq!(format!("{:?}", pdf::read_highlights(&store, "paper.pdf")), "[Highlight { id: \"a\", page: 1, position: Position { page: 1, bounding: Rect { top: 0.0, left: 0.0, width: 1.0, height: 1.0, source_width: None, source_height: None }, rects: [] }, color: \"yellow\", text: Some(\"a\"), image: None }, Highlight { id: \"b\", page: 1, position: Position { page: 1, bounding: Rect { top: 0.0, left: 0.0, width: 1.0, height: 1.0, source_width: None, source_height: None }, rects: [] }, color: \"yellow\", text: Some(\"b\"), image: None }]");
}

#[test]
fn trash_retries_external_write_without_losing_its_bytes() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture("retry-trash");
    fs::write(root.join("assets/throwaway"), b"old").unwrap();
    store.inject_fault(FaultPoint::Stage2Mismatch);
    assets::trash_asset(&store, "throwaway").unwrap();
    assert!(!root.join("assets/throwaway").exists());
    let trash = root.join("logseq/.recycle");
    assert!(fs::read_dir(trash)
        .unwrap()
        .flatten()
        .any(|entry| fs::read(entry.path()).unwrap() == b"external stage-2"));
}

#[test]
fn area_image_retries_external_write_in_place() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture("retry-image");
    pdf::write_pdf_area_image(&store, "paper.pdf", 2, "crop", 12, b"old").unwrap();
    store.inject_fault(FaultPoint::Stage2Mismatch);
    pdf::write_pdf_area_image(&store, "paper.pdf", 2, "crop", 12, b"new").unwrap();
    assert_eq!(
        fs::read(root.join("assets/paper/2_crop_12.png")).unwrap(),
        b"new"
    );
}

#[test]
fn highlights_retry_external_sidecar_write_and_preserve_foreign_data() {
    let _integration_guard = crate::integration_lock();
    let (root, store) = fixture("retry-highlights");
    let host = crate::test_host(&store);
    fs::write(
        root.join("assets/other.edn"),
        "{:highlights [] :extra {:page 1 :scale 1.0}}\n",
    )
    .unwrap();
    store.inject_fault(FaultPoint::Stage2ValidSidecar);
    pdf::write_highlights(&store, &host, "other.pdf", "Other", &[highlight("h")], &[]).unwrap();
    let edn = fs::read_to_string(root.join("assets/other.edn")).unwrap();
    assert!(edn.contains("external") && edn.contains("h"));
    assert!(
        edn.contains(":page 1"),
        "the existing view state survives the retry: {edn}"
    );
    assert!(root.join("pages/hls__other.md").exists());
}

#[test]
fn legacy_pdf_artifacts_stay_on_open_and_match_after_write_migration() {
    let _integration_guard = crate::integration_lock();
    let (a, store) = fixture("migration-new");
    let host = crate::test_host(&store);
    let pdf_name = "My Paper.pdf";
    let key = tine_ops::pdf::asset_key(pdf_name);
    let legacy = tine_ops::pdf::legacy_asset_key(pdf_name);
    let h = highlight("one");
    fs::write(
        a.join("assets").join(format!("{legacy}.edn")),
        include_bytes!("fixtures/legacy_pdf_artifacts_stay_on_open_and_match_after_write_migration/after_migration/assets/My Paper.edn"),
    )
    .unwrap();
    let page =
        tine_ops::pdf::hls_page_document_for_format(pdf_name, "My Paper", &[h.clone()], Format::Md);
    fs::write(
        a.join("pages").join(format!("hls__{legacy}.md")),
        tine_text::doc::serialize(&page),
    )
    .unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    pdf::open_pdf(&store, pdf_name, "My Paper").unwrap();
    assert!(!a.join("assets").join(format!("{key}.edn")).exists());
    assert_eq!(fs::read(a.join("assets").join(format!("{legacy}.edn"))).unwrap(), include_bytes!("fixtures/legacy_pdf_artifacts_stay_on_open_and_match_after_write_migration/after_migration/assets/My Paper.edn").as_slice());
    pdf::write_highlights(
        &store,
        &host,
        pdf_name,
        "My Paper",
        &[h.clone()],
        &[h.clone()],
    )
    .unwrap();
    for rel in [format!("assets/{key}.edn"), format!("pages/hls__{key}.md")] {
        assert_fixture_file(
            &a,
            "legacy_pdf_artifacts_stay_on_open_and_match_after_write_migration",
            "after_migration",
            &rel,
        );
    }
    assert!(!a.join("assets").join(format!("{legacy}.edn")).exists());
    assert!(!a.join("pages").join(format!("hls__{legacy}.md")).exists());
}

/// og-surface: the trash location shown in asset errors is the absolute
/// asset trash directory of the open graph (moved from a Store method into the
/// store's config/layout answer without changing the text).
#[test]
fn asset_error_names_the_absolute_trash_location() {
    let _integration_guard = crate::integration_lock();
    let (a, store) = fixture("trash-display");
    let shown = assets::error_for_user(
        &store,
        std::io::Error::other("could not create trash directory logseq/.recycle: x"),
    );
    let trash = fs::canonicalize(&a).unwrap().join("logseq/.recycle");
    assert_eq!(
        shown,
        format!("could not create trash directory {}: x", trash.display())
    );
}

#[test]
fn blocked_trash_keeps_asset_and_legacy_error_text() {
    let _integration_guard = crate::integration_lock();
    let (a, store) = fixture("blocked-new");
    fs::create_dir_all(a.join("logseq")).unwrap();
    fs::write(a.join("logseq/.recycle"), b"blocked").unwrap();
    fs::write(a.join("assets/photo.png"), b"safe").unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let new_error = assets::trash_asset(&store, "photo.png")
        .unwrap_err()
        .to_string();
    assert_eq!(fs::read(a.join("assets/photo.png")).unwrap(), b"safe");
    // The OS names this failure differently: Unix reports ENOTDIR while
    // resolving the target, Windows reports ERROR_ALREADY_EXISTS (183) when
    // creating the directory over the blocking file. The legacy text is the
    // Unix one; elsewhere the refusal must still name the trash directory.
    #[cfg(unix)]
    assert_eq!(
        new_error,
        "could not create trash directory logseq/.recycle: Not a directory (os error 20)"
    );
    #[cfg(not(unix))]
    assert!(
        new_error.starts_with("could not create trash directory ")
            && new_error.replace('\\', "/").contains("logseq/.recycle"),
        "{new_error}"
    );
}

#[test]
fn malformed_sidecar_refusal_matches_legacy_text_and_keeps_bytes() {
    let _integration_guard = crate::integration_lock();
    let (a, store) = fixture("malformed-new");
    let host = crate::test_host(&store);
    let malformed = b"{:highlights []} trailing";
    fs::write(a.join("assets/paper.edn"), malformed).unwrap();
    store.refresh(tine_store::Depth::Stamps).unwrap();
    assert_eq!(
        format!(
            "{:?}",
            pdf::open_pdf(&store, "paper.pdf", "Paper")
                .unwrap_err()
                .to_string()
        ),
        "\"highlight sidecar is malformed; refusing to replace it\""
    );
    assert_eq!(
        format!(
            "{:?}",
            pdf::write_highlights(&store, &host, "paper.pdf", "Paper", &[highlight("h")], &[])
                .unwrap_err()
                .to_string()
        ),
        "\"highlight sidecar is malformed; refusing to replace it\""
    );
    assert_eq!(fs::read(a.join("assets/paper.edn")).unwrap(), malformed);
}

#[test]
fn annotation_notes_survive_update_with_legacy_bytes() {
    let _integration_guard = crate::integration_lock();
    let h = highlight("one");
    let mut doc =
        tine_ops::pdf::hls_page_document_for_format("paper.pdf", "Paper", &[h.clone()], Format::Md);
    doc.roots[0]
        .children
        .push(tine_text::doc::DocBlock::new("private note"));
    let page = tine_text::doc::serialize(&doc);
    let (a, _) = fixture("notes-new");
    fs::write(
        a.join("assets/paper.edn"),
        tine_ops::pdf::write_highlights(&[h.clone()], ""),
    )
    .unwrap();
    fs::write(a.join("pages/hls__paper.md"), &page).unwrap();
    let store = std::sync::Arc::new(Store::open(&a, Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    pdf::write_highlights(
        &store,
        &host,
        "paper.pdf",
        "Paper",
        &[h.clone()],
        &[h.clone()],
    )
    .unwrap();
    let new_page = fs::read(a.join("pages/hls__paper.md")).unwrap();
    assert!(String::from_utf8_lossy(&new_page).contains("private note"));
    assert_eq!(new_page, b"file:: [Paper](../assets/paper.pdf)\nfile-path:: ../assets/paper.pdf\n\n- one\n  hl-page:: 1\n  hl-color:: yellow\n  ls-type:: annotation\n  id:: one\n\t- private note\n");
}

#[test]
fn empty_sanitized_pdf_key_keeps_legacy_crop_location() {
    let _integration_guard = crate::integration_lock();
    let (a, store) = fixture("empty-key-new");
    let pdf_name = "??.pdf";
    assert_eq!(tine_ops::pdf::asset_key(pdf_name), "");
    assert_eq!(
        pdf::write_pdf_area_image(&store, pdf_name, 1, "crop", 5, b"png").unwrap(),
        "/1_crop_5.png"
    );
    assert_eq!(fs::read(a.join("assets/1_crop_5.png")).unwrap(), b"png");
}

fn put(root: &std::path::Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn operation_result(result: &std::io::Result<()>, root: &std::path::Path) -> String {
    match result {
        Ok(()) => "ok".to_owned(),
        Err(error) => {
            // The store reports paths under its canonical root (on Windows a
            // `\\?\` long-name path with `\` separators); name the root and
            // the separators portably.
            let mut text = format!("{:?}: {}", error.kind(), error);
            if let Ok(canonical) = fs::canonicalize(root) {
                let canonical = canonical.to_string_lossy().to_string();
                text = text.replace(&canonical, "<root>");
                // A message that names a file for the user drops the `\\?\`
                // prefix (graph_paths::normalize_graph_path); name that root too.
                text = text.replace(
                    &tine_base::graph_paths::normalize_graph_path(&canonical),
                    "<root>",
                );
            }
            let text = text.replace(&root.to_string_lossy().to_string(), "<root>");
            if cfg!(windows) {
                text.replace('\\', "/")
            } else {
                text
            }
        }
    }
}

#[test]
fn page_rename_matches_legacy_for_refs_namespace_case_and_tags() {
    let _integration_guard = crate::integration_lock();
    for (index, (label, old_name, new_name, files, config)) in [
        (
            "plain",
            "x",
            "Next Name",
            vec![
                ("pages/x.md", "- own [[x]]\n"),
                ("pages/one.md", "- [[x]] #x #[[x]]\n"),
                ("pages/two.md", "tags:: x, [[x]], #x\n- [[x]]\n"),
                ("pages/three.org", "* [[x]] #x #[[x]]\n"),
                ("journals/2026_06_18.md", "- [[x]]\n"),
            ],
            None,
        ),
        (
            "namespace",
            "a",
            "b",
            vec![
                ("pages/a.md", "- [[a/child]]\n"),
                ("pages/a___child.md", "- [[a]]\n"),
                ("pages/ref.md", "- [[a/child]] [[a]]\n"),
            ],
            Some("{:file/name-format :triple-lowbar}"),
        ),
        (
            "case-only",
            "target",
            "TARGET",
            vec![("pages/target.md", "- [[target]]\n")],
            None,
        ),
        (
            "reference-only",
            "Missing",
            "Found",
            vec![("pages/ref.md", "- [[Missing]] #Missing\n")],
            None,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let (a, _) = fixture(&format!("rename-{label}-new"));
        for (rel, body) in &files {
            put(&a, rel, body);
        }
        if let Some(edn) = config {
            put(&a, "logseq/config.edn", edn);
        }
        let store = std::sync::Arc::new(Store::open(&a, Default::default()).unwrap().0);
        let client = hosted(&store, |host| {
            pages::rename_page_expected(&store, host, old_name, new_name, None)
        });
        assert_eq!(
            format!("{:?}", operation_result(&client, &a)),
            match index {
                0 => "\"ok\"",
                1 => "\"ok\"",
                2 => "\"ok\"",
                3 => "\"ok\"",
                _ => unreachable!(),
            }
        );
        assert_disk_tree(
            &a,
            "page_rename_matches_legacy_for_refs_namespace_alias_and_title",
            match index {
                0 => "simple",
                1 => "namespace",
                2 => "case_change",
                3 => "tags",
                _ => unreachable!(),
            },
        );
        if label == "plain" {
            let moved = store.file_id(Area::Pages, "Next Name.md").unwrap();
            let disk_rev = store.read(&moved, None).unwrap().1;
            assert_eq!(
                store.page(&store.as_page(&moved).unwrap()).unwrap().rev,
                disk_rev
            );
        }
        if label == "case-only" {
            // Compare the names the directory lists, not `exists()`: on a
            // case-insensitive filesystem (Windows, default macOS)
            // `pages/TARGET.md` "exists" because `pages/target.md` does.
            let mut names = fs::read_dir(a.join("pages"))
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            names.sort();
            assert_eq!(names, ["TARGET.md"]);
        }
    }
}

#[test]
fn page_rename_refusals_match_legacy_and_keep_disk() {
    let _integration_guard = crate::integration_lock();
    for (index, (label, files)) in [
        (
            "target-exists",
            vec![("pages/x.md", "- x\n"), ("pages/y.md", "- y\n")],
        ),
        (
            "org-h1",
            vec![
                ("pages/x.md", "- x\n"),
                ("pages/ref.org", "* Parent\n*** [[x]]\n"),
            ],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let (a, _) = fixture(&format!("rename-refusal-{label}-new"));
        for (rel, body) in &files {
            put(&a, rel, body);
        }
        let store = std::sync::Arc::new(Store::open(&a, Default::default()).unwrap().0);
        let before = disk_tree(&a);
        let to = if label == "target-exists" { "y" } else { "z" };
        let client = hosted(&store, |host| {
            pages::rename_page_expected(&store, host, "x", to, None)
        });
        assert_eq!(format!("{:?}", operation_result(&client, &a)), match index { 0 => "\"AlreadyExists: cannot rename: pages/y.md now owns that name; start the rename again to review the merge choice\"", 1 => "\"PermissionDenied: cannot rename or merge: Tine cannot save pages/ref.org without changing its content; edit it in another Org editor or move the notes into a new page, then try again\"", _ => unreachable!() });
        assert_eq!(disk_tree(&a), before, "{label} client changed disk");
        assert_disk_tree(
            &a,
            "page_rename_refusals_match_legacy_and_keep_disk",
            match index {
                0 => "existing_target",
                1 => "invalid_target",
                _ => unreachable!(),
            },
        );
    }
}

#[test]
fn page_merge_delete_and_rescue_match_legacy_bytes() {
    let _integration_guard = crate::integration_lock();
    let (a, _) = fixture("page-operations-new");
    put(
        &a,
        "pages/src.md",
        "alias:: Alias\ntags:: shared\n- moved\n",
    );
    put(&a, "pages/dst.md", "tags:: keep\n- kept\n");
    put(&a, "journals/Loose.md", "- rescued\n");
    put(&a, "pages/delete.md", "- gone\n");
    put(&a, "pages/ref.md", "- [[src]] and [[dst]]\n");
    let store = std::sync::Arc::new(Store::open(&a, Default::default()).unwrap().0);
    hosted(&store, |host| {
        pages::merge_pages(&store, host, "pages/src.md", "pages/dst.md")
    })
    .unwrap();
    assert_disk_tree(
        &a,
        "page_merge_delete_and_rescue_match_legacy_bytes",
        "merge",
    );
    hosted(&store, |host| {
        pages::rename_file_to_page(&store, host, "journals/Loose.md", "Rescued")
    })
    .unwrap();
    assert_disk_tree(
        &a,
        "page_merge_delete_and_rescue_match_legacy_bytes",
        "rescue",
    );
    // A page's deletion is the page host's (STEP3 §7): the identity checks
    // read the file and bind the host's deletion to those bytes, then
    // page_owed and page_wait until it is published (Q-P2b-5).
    let stale = fs::read(a.join("pages/delete.md")).unwrap();
    put(&a, "pages/delete.md", "- later\n");
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let before_delete = disk_tree(&a);
    hosted(&store, |host| {
        let session = serde_json::to_value(host.window_reloaded()).unwrap()["session"]
            .as_u64()
            .unwrap();
        let page = tine_names::PageId::from("pages/delete.md");
        assert_eq!(
            host.delete(session, &page, Some(&stale[..])),
            tine_pagehost::PageOperation::Stale
        );
        assert_eq!(disk_tree(&a), before_delete, "stale delete changed disk");
        assert_eq!(
            pages::delete_page_expected(
                &store,
                host,
                session,
                "delete",
                tine_names::PageKind::Page,
                Some(page.as_str()),
            )
            .unwrap(),
            tine_pagehost::PageOperation::Applied
        );
        let needs: Vec<_> = host
            .owed(session, Some(std::slice::from_ref(&page)))
            .unwrap()
            .into_iter()
            .map(|(key, version)| (key, version, None))
            .collect();
        let bound = std::time::Duration::from_secs(20);
        assert_eq!(
            host.wait_published(session, &needs, bound).0,
            tine_pagehost::PageOperation::Applied
        );
    });
    assert_disk_tree(
        &a,
        "page_merge_delete_and_rescue_match_legacy_bytes",
        "delete_again",
    );
}

#[test]
fn merge_keeps_source_preamble_text_and_conflicting_properties() {
    let _integration_guard = crate::integration_lock();
    let (root, _) = fixture("merge-source-preamble");
    put(
        &root,
        "pages/src.md",
        "alias:: Source alias\nnote:: only source\nfree text before bullets\n- moved\n",
    );
    put(&root, "pages/dst.md", "alias:: Destination alias\n- kept\n");
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host = crate::test_host(&store);

    pages::merge_pages(&store, &host, "pages/src.md", "pages/dst.md").unwrap();
    let merged = std::fs::read_to_string(root.join("pages/dst.md")).unwrap();
    let parsed = tine_text::doc::parse(&merged);
    assert!(merged.contains("alias:: Destination alias, Source alias"));
    assert!(merged.contains("note:: only source"));
    assert!(!merged.contains("Source page preamble"));
    assert!(
        parsed.roots.iter().any(|block| block.raw() == "free text before bullets"),
        "I-4: merge must keep leftover source preamble lines verbatim in one block; exemplar pages::merge_pages"
    );
}

#[test]
fn org_merge_and_binary_rescue_match_legacy() {
    let _integration_guard = crate::integration_lock();
    let (a, _) = fixture("org-merge-new");
    put(&a, "pages/src.org", "* moved\n");
    put(&a, "pages/dst.org", "* kept\n");
    put(&a, "pages/ref.md", "- [[src]] [[dst]]\n");
    fs::create_dir_all(a.join("journals")).unwrap();
    fs::write(a.join("journals/Loose.md"), [0xff, 0xfe, 0x00]).unwrap();
    let store = std::sync::Arc::new(Store::open(&a, Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    let client = pages::merge_pages(&store, &host, "pages/src.org", "pages/dst.org");
    assert_eq!(operation_result(&client, &a), "ok");
    assert_disk_tree(&a, "org_merge_and_binary_rescue_match_legacy", "org_merge");
    pages::rename_file_to_page(&store, &host, "journals/Loose.md", "Rescued").unwrap();
    assert_disk_tree(
        &a,
        "org_merge_and_binary_rescue_match_legacy",
        "binary_rescue",
    );
}

/// A host rename is custody plus forward completion (STEP3-DESIGN, the
/// restated rollback tests; SPEC-s3 s3.2). A failure before application is
/// a refusal with the disk unchanged. After application, a referrer an
/// external editor changes meanwhile keeps that change (it conflicts, it is
/// never overwritten), and while it is unresolved the source is never
/// trashed, so `[[x]]` keeps resolving; the other pages complete forward.
#[test]
fn page_rename_keeps_an_external_referrer_change_and_a_failed_draft_changes_nothing() {
    let _integration_guard = crate::integration_lock();
    use tine_pagehost::host_faults::{fail, Phase};
    let (a, _) = fixture("rename-fault-external");
    put(&a, "pages/x.md", "- [[x]]\n");
    put(&a, "pages/one.md", "- [[x]]\n");
    put(&a, "pages/two.md", "- [[x]]\n");
    let store = std::sync::Arc::new(Store::open(&a, Default::default()).unwrap().0);
    // A disk error fails the destination's first five writes; their backoff
    // (0.1 + 0.3 + 1 + 3 s, then 10 s) outlasts the caller's 10 s wait.
    fail(Phase::PageTemp, std::io::ErrorKind::Other, 5);
    let app_data = tempfile::tempdir().unwrap();
    let host = tine_pagehost::PageHost::start_for_tests(&store, app_data.path()).unwrap();
    let renamed = pages::rename_page_expected(&store, &host, "x", "y", None);
    assert!(
        renamed.is_err(),
        "an unwritten destination is never success"
    );
    assert!(!a.join("pages/y.md").exists());
    for page in ["x", "one", "two"] {
        let path = a.join(format!("pages/{page}.md"));
        assert_eq!(
            fs::read(path).unwrap(),
            b"- [[x]]\n",
            "s3.2: nothing before dst"
        );
    }
    put(&a, "pages/two.md", "external stage-2");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !(a.join("pages/y.md").exists()
        && fs::read(a.join("pages/one.md")).unwrap() == b"- [[y]]\n")
    {
        assert!(
            std::time::Instant::now() < deadline,
            "the rename never completed forward"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // Give a host that ignored the conflict or the order every chance to
    // overwrite the referrer or trash the source.
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(
        fs::read(a.join("pages/two.md")).unwrap(),
        b"external stage-2"
    );
    assert_eq!(fs::read(a.join("pages/x.md")).unwrap(), b"- [[x]]\n");
    drop(host);

    let (b, _) = fixture("rename-fault-draft");
    put(&b, "pages/x.md", "- [[x]]\n");
    put(&b, "pages/one.md", "- [[x]]\n");
    put(&b, "pages/two.md", "- [[x]]\n");
    let store = std::sync::Arc::new(Store::open(&b, Default::default()).unwrap().0);
    let before = disk_tree(&b);
    // A full disk or an app-data disk error: the operation's draft fails.
    fail(Phase::DraftTemp, std::io::ErrorKind::Other, 10_000);
    let error = hosted(&store, |host| {
        pages::rename_page_expected(&store, host, "x", "y", None)
    })
    .unwrap_err();
    assert!(error.to_string().contains("nothing changed"), "{error}");
    assert_eq!(disk_tree(&b), before, "a refused rename changed disk");
}

/// A query's page-name arguments follow a rename like links (D-20261031-CMQ,
/// superseding the M2(4) exception this test pinned until batch 6): a page that
/// mentions the renamed page only inside a query is rewritten too, although OG
/// `:block/refs` excludes `{{query}}` arguments and so leaves it stale.
#[test]
fn page_rename_rewrites_query_only_mentions() {
    let _integration_guard = crate::integration_lock();
    let (a, _) = fixture("rename-query-only");
    put(&a, "pages/x.md", "- body\n");
    put(
        &a,
        "pages/query.md",
        "- {{query (and (task TODO) [[x]])}}\n",
    );
    put(&a, "pages/ref.md", "- [[x]] and #x\n");
    let store = std::sync::Arc::new(Store::open(&a, Default::default()).unwrap().0);
    hosted(&store, |host| {
        pages::rename_page_expected(&store, host, "x", "y", None)
    })
    .unwrap();
    assert_eq!(
        fs::read(a.join("pages/query.md")).unwrap(),
        b"- {{query (and (task TODO) [[y]])}}\n"
    );
    assert_eq!(
        fs::read(a.join("pages/ref.md")).unwrap(),
        b"- [[y]] and #y\n"
    );
    assert!(a.join("pages/y.md").exists() && !a.join("pages/x.md").exists());
}

// `corpus_renames_match_legacy` retired after parity passed at 9c3d7c376.
// Receipt: private campaign evidence, og/b15a/corpus-parity-receipt.txt

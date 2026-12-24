//! The reads that decide a later write in the same call (the stuck-page
//! probe, the rename offer, the identity follow after a title change, the
//! duplicate-journal fold and merge) see a file another program saved a moment
//! before, published or not: each takes `Store::plan_view` at its start.
//! Every case stops the store's watcher once the graph is loaded and changes
//! the disk right before the call, so nothing has published the change.
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tine_names::PageKind;

use tine_ops::pages;
use tine_pagehost::{conflicts, journals};
use tine_store::{Store, WatchMode};

struct Graph {
    _temp: tempfile::TempDir,
    root: PathBuf,
    store: Arc<Store>,
}

fn open(config: &str, files: &[(&str, &str)]) -> Graph {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("graph");
    for dir in ["pages", "journals", "assets", "logseq"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    fs::write(root.join("logseq/config.edn"), config).unwrap();
    for (rel, text) in files {
        fs::write(root.join(rel), text).unwrap();
    }
    let options = tine_store::OpenOptions {
        watch: WatchMode::Poll,
        ..Default::default()
    };
    let store = Arc::new(Store::open(&root, options).unwrap().0);
    store.view(tine_store::Purpose::Lookup).unwrap();
    store.stop_watcher_for_tests();
    Graph {
        _temp: temp,
        root,
        store,
    }
}

impl Graph {
    fn write(&self, rel: &str, text: &str) {
        fs::write(self.root.join(rel), text).unwrap();
    }
    /// Write and publish (the walk publishes what moved).
    fn publish(&self, rel: &str, text: &str) {
        self.write(rel, text);
        self.store.plan_view().unwrap();
    }
    fn published(&self, name: &str) -> Vec<String> {
        let view = self.store.whole_graph().unwrap();
        let target = view.resolve(&tine_names::persisted(name, PageKind::Page));
        if target.is_existing() {
            target
                .all_claimants()
                .into_iter()
                .map(|id| id.as_str().to_owned())
                .collect()
        } else {
            Vec::new()
        }
    }
    fn config(&self) -> String {
        fs::read_to_string(self.root.join("logseq/config.edn")).unwrap()
    }
}

#[test]
fn the_stuck_page_probe_answers_for_a_sub_page_without_its_file() {
    let _integration_guard = crate::integration_lock();
    let graph = open("{}\n", &[("pages/foo.md", "title:: Foo\n- parent\n")]);
    graph.write("pages/foo kid.md", "title:: Foo/Kid\n- child\n");
    assert!(
        graph.published("Foo/Kid").is_empty(),
        "the child is not published yet"
    );
    let text = |raw: &str| pages::RenameProbeText {
        raw: raw.to_owned(),
        org: false,
        pre_block: false,
    };
    // The case-only rename turns `[[Foo/Kid]]` into `[[foo/Kid]]`: the window
    // refuses at once. `[[foo/kid]]` already has the new spelling and stays.
    let texts = [text("- see [[Foo/Kid]]"), text("- see [[foo/kid]]")];
    assert_eq!(
        pages::rename_affects_texts(&graph.store, "Foo", "foo", &texts).unwrap(),
        vec![true, false]
    );
}

#[test]
fn the_rename_offer_asks_to_merge_into_a_page_saved_a_moment_before() {
    let _integration_guard = crate::integration_lock();
    let graph = open("{}\n", &[("pages/a.md", "title:: A\n- a\n")]);
    graph.write("pages/b.md", "title:: B\n- b\n");
    assert!(
        graph.published("B").is_empty(),
        "the destination is not published yet"
    );
    assert_eq!(
        pages::rename_offer(&graph.store, "A", "B", None).unwrap(),
        pages::RenameOffer::Merge {
            into: "pages/b.md".to_owned(),
            name: "B".to_owned(),
            journal: false,
            tags: None,
        }
    );
}

/// Home is `Old`; the file titled `Old` was retitled `New` and that is
/// published; then another file titled `Old` appears on disk, or the only
/// other one is deleted, right before the follow.
fn retitled(twin_on_disk: bool) -> Graph {
    let mut files = vec![("pages/one.md", "title:: Old\n- one\n")];
    if !twin_on_disk {
        files.push(("pages/two.md", "title:: Old\n- two\n"));
    }
    let graph = open("{:default-home {:page \"Old\"}}\n", &files);
    graph.publish("pages/one.md", "title:: New\n- one\n");
    if twin_on_disk {
        graph.write("pages/two.md", "title:: Old\n- two\n");
        assert!(
            graph.published("Old").is_empty(),
            "the twin is not published yet"
        );
    } else {
        fs::remove_file(graph.root.join("pages/two.md")).unwrap();
        assert_eq!(
            graph.published("Old"),
            ["pages/two.md"],
            "the deletion is not published yet"
        );
    }
    graph
}

#[test]
fn home_stays_on_a_title_another_file_on_disk_still_has() {
    let _integration_guard = crate::integration_lock();
    let graph = retitled(true);
    let follow = pages::follow_page_identity(&graph.store, "pages/one.md", "Old").unwrap();
    assert_eq!(follow.name, None);
    assert!(
        graph.config().contains(":default-home {:page \"Old\"}"),
        "{}",
        graph.config()
    );
}

#[test]
fn home_follows_a_title_whose_other_file_was_deleted_on_disk() {
    let _integration_guard = crate::integration_lock();
    let graph = retitled(false);
    let follow = pages::follow_page_identity(&graph.store, "pages/one.md", "Old").unwrap();
    assert_eq!(follow.home_page.as_deref(), Some("New"));
    assert!(
        graph.config().contains(":default-home {:page \"New\"}"),
        "{}",
        graph.config()
    );
}

fn keep_both(rows: &[tine_pagehost::sync_diff::DiffRow], out: &mut HashMap<String, String>) {
    for row in rows {
        if row.kind != tine_pagehost::sync_diff::RowKind::Unchanged {
            out.insert(row.id.clone(), "both".to_owned());
        }
        keep_both(&row.children, out);
    }
}

#[test]
fn a_fold_whose_day_has_a_new_keeper_on_disk_refuses_and_writes_nothing() {
    let _integration_guard = crate::integration_lock();
    let (keeper, stray, third) = (
        "journals/2026_06_26.md",
        "journals/Friday, 26-06-2026.md",
        "journals/2026-06-26.md",
    );
    let graph = open(
        "{:journal/page-title-format \"EEEE, dd-MM-yyyy\"}\n",
        &[
            (keeper, "- shared\n- only keeper\n"),
            (stray, "- shared\n- only stray\n"),
        ],
    );
    let host = crate::test_host(&graph.store);
    let reviewed = journals::journal_conflicts(&graph.store).unwrap();
    assert_eq!(reviewed.len(), 1);
    assert_eq!(
        reviewed[0].files[0].path, keeper,
        "the review shows the keeper"
    );
    let diff = conflicts::duplicate_journal_diff(&graph.store, keeper, stray)
        .unwrap()
        .unwrap();
    let mut decisions = HashMap::new();
    keep_both(&diff.rows, &mut decisions);
    // A third file of the day, which opens the day once published.
    graph.write(third, "- only third\n");
    let folded = conflicts::resolve_duplicate_journal_day(
        &graph.store,
        &host,
        keeper,
        stray,
        &decisions,
        &diff.base_rev,
        &diff.conflict_rev,
        "union",
    );
    assert_eq!(
        folded.unwrap_err().to_string(),
        "that file is not the day's canonical file"
    );
    assert_eq!(
        fs::read_to_string(graph.root.join(keeper)).unwrap(),
        "- shared\n- only keeper\n"
    );
    assert_eq!(
        fs::read_to_string(graph.root.join(stray)).unwrap(),
        "- shared\n- only stray\n"
    );
}

/// The Settings list's Merge of a duplicate day's stray into the keeper it
/// listed: the verb that button calls.
fn settings_merge(graph: &Graph, keeper: &str, stray: &str) -> std::io::Result<()> {
    let host = crate::test_host(&graph.store);
    tine_ops::pages::merge_duplicate_journal_day(&graph.store, &host, keeper, stray)
}

const DAY: (&str, &str, &str) = (
    "journals/2026_06_26.md",
    "journals/Friday, 26-06-2026.md",
    "journals/2026-06-26.md",
);

fn duplicate_day() -> Graph {
    let (keeper, stray, _) = DAY;
    let graph = open(
        "{:journal/page-title-format \"EEEE, dd-MM-yyyy\"}\n",
        &[(keeper, "- only keeper\n"), (stray, "- only stray\n")],
    );
    let listed = journals::journal_conflicts(&graph.store).unwrap();
    assert_eq!(listed[0].files[0].path, keeper, "Settings lists the keeper");
    graph
}

#[test]
fn a_settings_merge_whose_day_has_a_new_keeper_on_disk_refuses_and_writes_nothing() {
    let _integration_guard = crate::integration_lock();
    let (keeper, stray, third) = DAY;
    let graph = duplicate_day();
    // A third file of the day, which opens the day once published.
    graph.write(third, "- only third\n");
    let merged = settings_merge(&graph, keeper, stray);
    assert_eq!(
        merged.map_err(|error| error.to_string()),
        Err("that file is not the day's canonical file".to_owned()),
        "the refusal Apply gives"
    );
    assert_eq!(
        fs::read_to_string(graph.root.join(keeper)).unwrap(),
        "- only keeper\n"
    );
    assert_eq!(
        fs::read_to_string(graph.root.join(stray)).unwrap(),
        "- only stray\n",
        "the stray stays in place"
    );
}

#[test]
fn a_settings_merge_into_the_current_keeper_folds_the_stray_and_trashes_it() {
    let _integration_guard = crate::integration_lock();
    let (keeper, stray, _) = DAY;
    let graph = duplicate_day();
    settings_merge(&graph, keeper, stray).unwrap();
    let text = fs::read_to_string(graph.root.join(keeper)).unwrap();
    assert!(
        text.contains("only keeper") && text.contains("only stray"),
        "{text}"
    );
    assert!(!graph.root.join(stray).exists());
}

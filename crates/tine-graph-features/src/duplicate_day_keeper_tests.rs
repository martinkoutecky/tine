//! A duplicate journal day's keeper is decided inside the merge's plan: a
//! keeper file another program delivers after the page host's flush, and the
//! watcher publishes before the plan, refuses the Settings Merge and the
//! review's Apply alike, writing nothing.
use std::collections::HashMap;
use std::sync::Arc;
use std::{fs, path::Path};
use tine_names::PageId;
use tine_pagehost::host_write::AFTER_FLUSH;
use tine_pagehost::PageHost;
use tine_pagehost::{conflicts, journals};
use tine_store::{EditKind, Store, WatchMode};

const CONFIG: &str = "{:journal/page-title-format \"EEEE, dd-MM-yyyy\"}\n";
const KEEPER: &str = "journals/2026_06_26.md";
const STRAY: &str = "journals/Friday, 26-06-2026.md";
const REFUSAL: &str = "that file is not the day's canonical file";

/// How the new keeper reaches the graph.
#[derive(Clone, Copy, Debug)]
enum Arrival {
    Written(&'static str),
    Renamed(&'static str),
}

const ARRIVALS: [Arrival; 3] = [
    Arrival::Written("journals/2026-06-26.md"),
    Arrival::Renamed("journals/2026-06-26.md"),
    Arrival::Written("journals/2026-06-26.org"),
];

impl Arrival {
    fn path(self) -> &'static str {
        match self {
            Arrival::Written(path) | Arrival::Renamed(path) => path,
        }
    }
    fn text(self) -> &'static str {
        if self.path().ends_with(".org") {
            "* only new\n"
        } else {
            "- only new\n"
        }
    }
    /// Deliver the file, then publish it as the watcher does.
    fn deliver(self, store: &Store, root: &Path, outside: &Path) {
        match self {
            Arrival::Written(path) => fs::write(root.join(path), self.text()).unwrap(),
            Arrival::Renamed(path) => {
                let incoming = outside.join("incoming.md");
                fs::write(&incoming, self.text()).unwrap();
                fs::rename(&incoming, root.join(path)).unwrap();
            }
        }
        store.plan_view().unwrap();
    }
}

// Fields drop in order: the host before the graph it writes.
struct Day {
    host: PageHost,
    store: Arc<Store>,
    root: std::path::PathBuf,
    temp: tempfile::TempDir,
}

fn day() -> Day {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("graph");
    for dir in ["pages", "journals", "logseq"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    fs::write(root.join("logseq/config.edn"), CONFIG).unwrap();
    fs::write(root.join(KEEPER), "- only keeper\n").unwrap();
    fs::write(root.join(STRAY), "- only stray\n").unwrap();
    let options = tine_store::OpenOptions {
        watch: WatchMode::Poll,
        ..Default::default()
    };
    let store = Arc::new(Store::open(&root, options).unwrap().0);
    store.view(tine_store::Purpose::Lookup).unwrap();
    store.stop_watcher_for_tests();
    let app_data = temp.path().join("app");
    fs::create_dir_all(&app_data).unwrap();
    let host = PageHost::start_for_tests(&store, &app_data).unwrap();
    let listed = journals::journal_conflicts(&store).unwrap();
    assert_eq!(listed[0].files[0].path, KEEPER, "the list shows the keeper");
    Day {
        host,
        store,
        root,
        temp,
    }
}

impl Day {
    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.root.join(rel)).unwrap()
    }
    /// Deliver `arrival` between the host's flush and the merge's plan.
    fn deliver_after_flush(&self, arrival: Arrival) {
        let (store, root) = (self.store.clone(), self.root.clone());
        let outside = self.temp.path().to_owned();
        AFTER_FLUSH.with(|hook| {
            *hook.borrow_mut() = Some(Box::new(move || {
                arrival.deliver(&store, &root, &outside);
                let listed = journals::journal_conflicts(&store).unwrap();
                assert_eq!(
                    listed[0].files[0].path,
                    arrival.path(),
                    "the delivered file keeps the day"
                );
            }));
        });
    }
    /// Typed, unsaved input on the stray, for the merge to flush first.
    fn type_into_stray(&self, raw: &str) {
        let host = &self.host;
        let id = PageId::from(STRAY);
        let reloaded = serde_json::to_value(host.window_reloaded()).unwrap();
        let session = reloaded["session"].as_u64().unwrap();
        let next = reloaded["nextId"].as_u64().unwrap();
        let opened = serde_json::to_value(host.open(session, next, &id, "r").unwrap()).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let version = loop {
            if let Some((_, version)) = host.read(&id).unwrap().revision {
                break version;
            }
            assert!(std::time::Instant::now() < deadline, "open completes");
            std::thread::yield_now();
        };
        let mut doc = self.store.page(&id).unwrap().doc;
        doc.blocks[0].raw = raw.into();
        let key = opened["key"].as_str().unwrap();
        host.submit(
            session,
            next + 1,
            key,
            &doc,
            version,
            None,
            &[EditKind::SaveBlock],
        )
        .unwrap();
        let expected = format!("- {raw}\n");
        while host.read(&id).unwrap().bytes.as_deref() != Some(expected.as_bytes()) {
            assert!(
                std::time::Instant::now() < deadline,
                "input reaches the host"
            );
            std::thread::yield_now();
        }
    }
    /// Nothing appended to the former keeper or the new one; the stray stays.
    fn unchanged(&self, arrival: Arrival, stray: &str) {
        assert_eq!(self.read(KEEPER), "- only keeper\n", "{arrival:?}");
        assert_eq!(self.read(arrival.path()), arrival.text(), "{arrival:?}");
        assert_eq!(self.read(STRAY), stray, "{arrival:?}: the stray stays");
    }
}

#[test]
fn a_settings_merge_refuses_a_keeper_published_after_its_flush() {
    for arrival in ARRIVALS {
        let day = day();
        day.type_into_stray("only stray, typed");
        day.deliver_after_flush(arrival);
        let merged =
            tine_ops::pages::merge_duplicate_journal_day(&day.store, &day.host, KEEPER, STRAY);
        assert_eq!(
            merged.map_err(|error| error.to_string()),
            Err(REFUSAL.to_owned()),
            "{arrival:?}: the refusal Apply gives"
        );
        // The flush saved the typed input, the user's own save.
        day.unchanged(arrival, "- only stray, typed\n");
    }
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
fn an_apply_refuses_a_keeper_published_before_its_plan() {
    for arrival in ARRIVALS {
        let day = day();
        let diff = conflicts::duplicate_journal_diff(&day.store, KEEPER, STRAY)
            .unwrap()
            .unwrap();
        let mut decisions = HashMap::new();
        keep_both(&diff.rows, &mut decisions);
        day.deliver_after_flush(arrival);
        let folded = conflicts::resolve_duplicate_journal_day(
            &day.store,
            &day.host,
            KEEPER,
            STRAY,
            &decisions,
            &diff.base_rev,
            &diff.conflict_rev,
            "union",
        );
        assert_eq!(
            folded.map_err(|error| error.to_string()),
            Err(REFUSAL.to_owned()),
            "{arrival:?}"
        );
        day.unchanged(arrival, "- only stray\n");
    }
}

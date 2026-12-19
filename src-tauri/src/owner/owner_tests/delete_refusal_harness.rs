//! Phase 0 differential comparison harness for delete-refusal protection
//! (desktop + CLI doors + 11 real graph corpora + worg read-only scan).
//! Drives only the product's own entry points and emits deterministic JSON
//! when `DELETE_REFUSAL_OUT` is set (or between markers on stdout).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};
use tine_names::{PageId, PageKind};
use tine_pagehost::{DraftOwnership, PageHost, PageOperation};
use tine_store::{FileRev, Store};

use super::{verb, GraphSlot, PageHostSlot};

fn corpora_root() -> PathBuf {
    if let Ok(dir) = std::env::var("TINE_CORPORA_ROOT") {
        return PathBuf::from(dir);
    }
    let mut cur = Path::new(env!("CARGO_MANIFEST_DIR"));
    while let Some(parent) = cur.parent() {
        if parent.join("lsdoc/bench/corpus/logseq-docs").is_dir() {
            return parent.to_path_buf();
        }
        cur = parent;
    }
    panic!("set TINE_CORPORA_ROOT to the directory holding lsdoc/ and tine-probe-graphs-owner3b/");
}

fn op_str(op: PageOperation) -> String {
    serde_json::to_value(op)
        .expect("PageOperation serializes")
        .as_str()
        .expect("PageOperation serializes as string")
        .to_owned()
}

fn cli_str(res: Result<Value, tine_owner::wire::ErrorBody>) -> String {
    match res {
        Ok(_) => "ok".to_owned(),
        Err(err) => {
            if err.code == "refused" {
                let reason = err
                    .detail
                    .as_ref()
                    .and_then(|d| d.get("reason"))
                    .and_then(|r| r.as_str())
                    .unwrap_or("unknown");
                format!("refused:{reason}")
            } else {
                err.code
            }
        }
    }
}

fn count_files_under(dir: &Path) -> u64 {
    if !dir.exists() {
        return 0;
    }
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                total += 1;
            }
        }
    }
    total
}

struct HarnessEnv {
    _dir: tempfile::TempDir,
    root: PathBuf,
    store: Arc<Store>,
    slot: GraphSlot,
    session: u64,
}

impl HarnessEnv {
    fn new(
        files: &[(&str, &[u8])],
        config: Option<&[u8]>,
        icloud_placeholder: bool,
        ownership: DraftOwnership,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("graph");
        for sub in ["pages", "journals", "logseq"] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
        }
        if let Some(cfg) = config {
            std::fs::write(root.join("logseq/config.edn"), cfg).unwrap();
        }
        if icloud_placeholder {
            std::fs::write(root.join("logseq/.config.edn.icloud"), b"").unwrap();
        }
        for (rel, bytes) in files {
            let full = root.join(rel);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(full, bytes).unwrap();
        }
        let (store, _, _) = Store::open(&root, Default::default()).unwrap();
        store.stop_watcher_for_tests();
        let _ = store.whole_graph();
        let store = Arc::new(store);
        let mut slot = GraphSlot::new(Arc::clone(&store), root.clone());
        let app_dir = dir.path().join("app");
        std::fs::create_dir_all(&app_dir).unwrap();
        let host = PageHost::start(
            &store,
            &app_dir,
            "delete-refusal-harness",
            ownership,
            |_, _| {},
            |_| {},
        )
        .unwrap();
        let session = serde_json::to_value(host.window_reloaded()).unwrap()["session"]
            .as_u64()
            .unwrap();
        *slot.host.get_mut().unwrap() = PageHostSlot::Running(host);
        Self {
            _dir: dir,
            root,
            store,
            slot,
            session,
        }
    }

    fn with_host<T>(&self, f: impl FnOnce(&PageHost) -> T) -> T {
        match &*self.slot.host.read().unwrap() {
            PageHostSlot::Running(h) => f(h),
            _ => panic!("no running host"),
        }
    }

    fn file_kept(&self, rel: &str, expected: &[u8]) -> bool {
        match std::fs::read(self.root.join(rel)) {
            Ok(actual) => actual == expected,
            Err(_) => false,
        }
    }
}

impl Drop for HarnessEnv {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.slot.host.write() {
            let _ = std::mem::replace(&mut *guard, PageHostSlot::Off);
        }
        self.store.close();
    }
}

fn measure<T>(root: &Path, f: impl FnOnce() -> T) -> (T, u64, u64, u64) {
    let trash_before = count_files_under(&root.join("logseq/.recycle"));
    tine_base::cost_counters::reset();
    let out = f();
    let snap = tine_base::cost_counters::snapshot();
    let trash_after = count_files_under(&root.join("logseq/.recycle"));
    let plan_walks = if snap.readdir > 0 || snap.listing_stamps > 0 {
        1
    } else {
        0
    };
    (
        out,
        snap.parses,
        plan_walks,
        trash_after.saturating_sub(trash_before),
    )
}

fn record_entry(
    outcome: String,
    kept: bool,
    parses: u64,
    plan_walks: u64,
    trash_added: u64,
) -> Value {
    json!({
        "outcome": outcome,
        "kept": kept,
        "counters": {
            "org_editable_parses": parses,
            "plan_view_walks": plan_walks,
            "trash_files_added": trash_added,
        }
    })
}

fn run_all_4_desktop_doors(
    cases: &mut BTreeMap<String, Value>,
    prefix: &str,
    rel: &str,
    name: &str,
    kind: PageKind,
    bytes: &[u8],
    config: Option<&[u8]>,
    icloud: bool,
    ownership: DraftOwnership,
) {
    let id = PageId::from(rel);
    let rev: String = FileRev::from_bytes(bytes).into();

    // 1. PageHost::delete
    {
        let env = HarnessEnv::new(&[(rel, bytes)], config, icloud, ownership);
        let (op, parses, walks, trash) = measure(&env.root, || {
            env.with_host(|h| h.delete(env.session, &id, Some(bytes)))
        });
        cases.insert(
            format!("{prefix}::host"),
            record_entry(op_str(op), env.file_kept(rel, bytes), parses, walks, trash),
        );
    }

    // 2. tine_ops::pages::delete_page_expected
    {
        let env = HarnessEnv::new(&[(rel, bytes)], config, icloud, ownership);
        let (res, parses, walks, trash) = measure(&env.root, || {
            env.with_host(|h| {
                tine_ops::pages::delete_page_expected(
                    &env.store,
                    h,
                    env.session,
                    name,
                    kind,
                    Some(rel),
                )
            })
        });
        let outcome = match res {
            Ok(op) => op_str(op),
            Err(e) => format!("err:{:?}", e.kind()),
        };
        cases.insert(
            format!("{prefix}::ops_expected"),
            record_entry(outcome, env.file_kept(rel, bytes), parses, walks, trash),
        );
    }

    // 3. tine_ops::pages::delete_page_file
    {
        let env = HarnessEnv::new(&[(rel, bytes)], config, icloud, ownership);
        let (res, parses, walks, trash) = measure(&env.root, || {
            env.with_host(|h| {
                tine_ops::pages::delete_page_file(&env.store, h, env.session, rel, &rev)
            })
        });
        let outcome = match res {
            Ok(op) => op_str(op),
            Err(e) => format!("err:{:?}", e.kind()),
        };
        cases.insert(
            format!("{prefix}::ops_file"),
            record_entry(outcome, env.file_kept(rel, bytes), parses, walks, trash),
        );
    }

    // 4. CLI answer_owner_verb("page.delete")
    {
        let env = HarnessEnv::new(&[(rel, bytes)], config, icloud, ownership);
        let (res, parses, walks, trash) = measure(&env.root, || {
            verb(
                &env.slot,
                "page.delete",
                json!({ "name": name, "yes": true }),
            )
        });
        cases.insert(
            format!("{prefix}::cli"),
            record_entry(
                cli_str(res),
                env.file_kept(rel, bytes),
                parses,
                walks,
                trash,
            ),
        );
    }
}

fn scan_corpus_dir(root: &Path, include_root_md: bool) -> (u64, u64, u64, Vec<String>) {
    let mut md = 0u64;
    let mut org = 0u64;
    let mut ed_org = 0u64;
    let mut ro_files = Vec::new();
    let mut visit = |base: &Path, recursive: bool| {
        if !base.is_dir() {
            return;
        }
        let mut stack = vec![base.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
            entries.sort();
            for p in entries {
                let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if fname.starts_with('.') {
                    continue;
                }
                if p.is_dir() {
                    if recursive {
                        stack.push(p);
                    }
                } else if fname.ends_with(".md") {
                    md += 1;
                    if let Ok(bytes) = std::fs::read(&p) {
                        if std::str::from_utf8(&bytes).is_err() {
                            let rel = p.strip_prefix(root).unwrap().to_string_lossy().into_owned();
                            ro_files.push(rel);
                        }
                    }
                } else if fname.ends_with(".org") {
                    org += 1;
                    if let Ok(bytes) = std::fs::read(&p) {
                        let editable = std::str::from_utf8(&bytes)
                            .map(|t| tine_text::org::org_editable(t))
                            .unwrap_or(false);
                        if editable {
                            ed_org += 1;
                        } else {
                            let rel = p.strip_prefix(root).unwrap().to_string_lossy().into_owned();
                            ro_files.push(rel);
                        }
                    }
                }
            }
        }
    };
    visit(&root.join("pages"), true);
    visit(&root.join("journals"), true);
    if include_root_md {
        visit(root, false);
    }
    ro_files.sort();
    (md, org, ed_org, ro_files)
}

fn scan_worg_dir(root: &Path) -> (u64, u64, Vec<String>) {
    let mut org = 0u64;
    let mut ed_org = 0u64;
    let mut ro_files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if fname.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else if fname.ends_with(".org") {
                org += 1;
                if let Ok(bytes) = std::fs::read(&p) {
                    let editable = std::str::from_utf8(&bytes)
                        .map(|t| tine_text::org::org_editable(t))
                        .unwrap_or(false);
                    if editable {
                        ed_org += 1;
                    } else {
                        let rel = p.strip_prefix(root).unwrap().to_string_lossy().into_owned();
                        ro_files.push(rel);
                    }
                }
            }
        }
    }
    ro_files.sort();
    (org, ed_org, ro_files)
}

fn run_once() -> Value {
    let mut cases: BTreeMap<String, Value> = BTreeMap::new();
    let ok_cfg: Option<&[u8]> = Some(b"{}\n");

    // A1: Editable .md
    run_all_4_desktop_doors(
        &mut cases,
        "A1_editable_md",
        "pages/note.md",
        "note",
        PageKind::Page,
        b"- note\n",
        ok_cfg,
        false,
        DraftOwnership::Owned,
    );

    let corpora_dir = corpora_root();
    // A2: Editable round-tripping .org (real kitchen-sink/pages/org-sink.org)
    let org_sink = std::fs::read(
        corpora_dir.join("tine-probe-graphs-owner3b/kitchen-sink/pages/org-sink.org"),
    )
    .expect("kitchen-sink org-sink.org");
    run_all_4_desktop_doors(
        &mut cases,
        "A2_editable_org",
        "pages/org-sink.org",
        "org-sink",
        PageKind::Page,
        &org_sink,
        ok_cfg,
        false,
        DraftOwnership::Owned,
    );

    // A3a-d: All 4 real logseq-docs read-only .org files
    let logseq_docs = corpora_dir.join("lsdoc/bench/corpus/logseq-docs");
    for (id, rel, name, kind) in [
        (
            "A3a_logseq_docs_about_org",
            "pages/about.org",
            "about",
            PageKind::Page,
        ),
        (
            "A3b_logseq_docs_changelog_org",
            "pages/Changelog_2020.org",
            "Changelog 2020",
            PageKind::Page,
        ),
        (
            "A3c_logseq_docs_2020_10_08_org",
            "journals/2020_10_08.org",
            "Oct 8th, 2020",
            PageKind::Journal,
        ),
        (
            "A3d_logseq_docs_2020_10_27_org",
            "journals/2020_10_27.org",
            "Oct 27th, 2020",
            PageKind::Journal,
        ),
    ] {
        let bytes = std::fs::read(logseq_docs.join(rel)).expect(rel);
        run_all_4_desktop_doors(
            &mut cases,
            id,
            rel,
            name,
            kind,
            &bytes,
            ok_cfg,
            false,
            DraftOwnership::Owned,
        );
    }

    // A3e: Real worg/archive/fireforg.org
    let fireforg = std::fs::read(corpora_dir.join("lsdoc/bench/corpus/worg/archive/fireforg.org"))
        .expect("worg fireforg.org");
    run_all_4_desktop_doors(
        &mut cases,
        "A3e_worg_fireforg_org",
        "pages/fireforg.org",
        "Fireforg, a Firefox extension for org interaction (EXPERIMENTAL)",
        PageKind::Page,
        &fireforg,
        ok_cfg,
        false,
        DraftOwnership::Owned,
    );

    // A4: Unreadable config.edn (non-UTF-8 and .config.edn.icloud placeholder)
    run_all_4_desktop_doors(
        &mut cases,
        "A4_bad_config_non_utf8",
        "pages/keep.md",
        "keep",
        PageKind::Page,
        b"- keep\n",
        Some(b"\xff\xfe"),
        false,
        DraftOwnership::Owned,
    );
    run_all_4_desktop_doors(
        &mut cases,
        "A4_bad_config_icloud",
        "pages/keep.md",
        "keep",
        PageKind::Page,
        b"- keep\n",
        None,
        true,
        DraftOwnership::Owned,
    );

    // A5: Bundled Guide with NO user copy
    for (tag, guide_name) in [
        ("A5_guide_no_copy_display", "Tine-guide/Tine Guide"),
        ("A5_guide_no_copy_upper", "TINE-GUIDE/Tine Guide"),
    ] {
        {
            let env = HarnessEnv::new(&[], ok_cfg, false, DraftOwnership::Owned);
            let (res, parses, walks, trash) = measure(&env.root, || {
                env.with_host(|h| {
                    tine_ops::pages::delete_page_expected(
                        &env.store,
                        h,
                        env.session,
                        guide_name,
                        PageKind::Page,
                        None,
                    )
                })
            });
            let outcome = match res {
                Ok(op) => op_str(op),
                Err(e) => format!("err:{:?}", e.kind()),
            };
            cases.insert(
                format!("{tag}::ops_expected_none"),
                record_entry(outcome, true, parses, walks, trash),
            );
        }
        {
            let env = HarnessEnv::new(&[], ok_cfg, false, DraftOwnership::Owned);
            let (res, parses, walks, trash) = measure(&env.root, || {
                verb(
                    &env.slot,
                    "page.delete",
                    json!({ "name": guide_name, "yes": true }),
                )
            });
            cases.insert(
                format!("{tag}::cli"),
                record_entry(cli_str(res), true, parses, walks, trash),
            );
        }
    }

    // A6a & A6c: Bundled Guide spellings WITH copied pages/tine-guide%2FTine Guide.md
    let copy_rel = "pages/tine-guide%2FTine Guide.md";
    let copy_bytes = b"title:: tine-guide/Tine Guide\n- user copy\n";
    for (tag, guide_name) in [
        ("A6a_guide_over_copy", "Tine-guide/Tine Guide"),
        ("A6c_guide_upper_over_copy", "TINE-GUIDE/Tine Guide"),
        ("A6c_guide_mixed_over_copy", "Tine-Guide/Tine Guide"),
    ] {
        for (exp_tag, exp) in [("none", None), ("some", Some(copy_rel))] {
            let env = HarnessEnv::new(
                &[(copy_rel, copy_bytes)],
                ok_cfg,
                false,
                DraftOwnership::Owned,
            );
            let (res, parses, walks, trash) = measure(&env.root, || {
                env.with_host(|h| {
                    tine_ops::pages::delete_page_expected(
                        &env.store,
                        h,
                        env.session,
                        guide_name,
                        PageKind::Page,
                        exp,
                    )
                })
            });
            let outcome = match res {
                Ok(op) => op_str(op),
                Err(e) => format!("err:{:?}", e.kind()),
            };
            cases.insert(
                format!("{tag}::ops_expected_{exp_tag}"),
                record_entry(
                    outcome,
                    env.file_kept(copy_rel, copy_bytes),
                    parses,
                    walks,
                    trash,
                ),
            );
        }
        {
            let env = HarnessEnv::new(
                &[(copy_rel, copy_bytes)],
                ok_cfg,
                false,
                DraftOwnership::Owned,
            );
            let (res, parses, walks, trash) = measure(&env.root, || {
                verb(
                    &env.slot,
                    "page.delete",
                    json!({ "name": guide_name, "yes": true }),
                )
            });
            cases.insert(
                format!("{tag}::cli"),
                record_entry(
                    cli_str(res),
                    env.file_kept(copy_rel, copy_bytes),
                    parses,
                    walks,
                    trash,
                ),
            );
        }
    }

    // A6d (N1): User's own page spelled Tine-Guide/notes (refused by name, deletable by exact file)
    let n1_rel = "pages/Tine-Guide%2Fnotes.md";
    let n1_bytes = b"- user notes\n";
    run_all_4_desktop_doors(
        &mut cases,
        "A6d_user_guide_prefix_page",
        n1_rel,
        "Tine-Guide/notes",
        PageKind::Page,
        n1_bytes,
        ok_cfg,
        false,
        DraftOwnership::Owned,
    );

    // A6b: User's own copy deleted as `tine-guide/Tine Guide` and by exact file
    run_all_4_desktop_doors(
        &mut cases,
        "A6b_user_copy_own_name",
        copy_rel,
        "tine-guide/Tine Guide",
        PageKind::Page,
        copy_bytes,
        ok_cfg,
        false,
        DraftOwnership::Owned,
    );

    // A7: External Org edit race
    let race_initial = b"#+TITLE: Race\n* ok\n";
    let race_ro = b"#+TITLE: Race\n* a\n*** skipped\n";
    let race_init_rev: String = FileRev::from_bytes(race_initial).into();
    {
        let env = HarnessEnv::new(
            &[("pages/race.org", race_initial)],
            ok_cfg,
            false,
            DraftOwnership::Owned,
        );
        std::fs::write(env.root.join("pages/race.org"), race_ro).unwrap();
        let (res, parses, walks, trash) = measure(&env.root, || {
            env.with_host(|h| {
                tine_ops::pages::delete_page_expected(
                    &env.store,
                    h,
                    env.session,
                    "Race",
                    PageKind::Page,
                    Some("pages/race.org"),
                )
            })
        });
        let outcome = match res {
            Ok(op) => op_str(op),
            Err(e) => format!("err:{:?}", e.kind()),
        };
        cases.insert(
            "A7_external_org_race::ops_expected".to_owned(),
            record_entry(
                outcome,
                env.file_kept("pages/race.org", race_ro),
                parses,
                walks,
                trash,
            ),
        );
    }
    {
        let env = HarnessEnv::new(
            &[("pages/race.org", race_initial)],
            ok_cfg,
            false,
            DraftOwnership::Owned,
        );
        std::fs::write(env.root.join("pages/race.org"), race_ro).unwrap();
        let (res, parses, walks, trash) = measure(&env.root, || {
            env.with_host(|h| {
                tine_ops::pages::delete_page_file(
                    &env.store,
                    h,
                    env.session,
                    "pages/race.org",
                    &race_init_rev,
                )
            })
        });
        let outcome = match res {
            Ok(op) => op_str(op),
            Err(e) => format!("err:{:?}", e.kind()),
        };
        cases.insert(
            "A7_external_org_race::ops_file".to_owned(),
            record_entry(
                outcome,
                env.file_kept("pages/race.org", race_ro),
                parses,
                walks,
                trash,
            ),
        );
    }
    {
        let env = HarnessEnv::new(
            &[("pages/race.org", race_initial)],
            ok_cfg,
            false,
            DraftOwnership::Owned,
        );
        std::fs::write(env.root.join("pages/race.org"), race_ro).unwrap();
        let (op, parses, walks, trash) = measure(&env.root, || {
            env.with_host(|h| h.delete(env.session, &PageId::from("pages/race.org"), Some(race_ro)))
        });
        cases.insert(
            "A7_external_org_race::host".to_owned(),
            record_entry(
                op_str(op),
                env.file_kept("pages/race.org", race_ro),
                parses,
                walks,
                trash,
            ),
        );
    }

    // A8: Unowned host (plain and conflicted)
    run_all_4_desktop_doors(
        &mut cases,
        "A8_unowned_plain",
        "pages/a.md",
        "a",
        PageKind::Page,
        b"- base\n",
        ok_cfg,
        false,
        DraftOwnership::Unowned,
    );
    {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("graph");
        for sub in ["pages", "journals", "logseq"] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
        }
        std::fs::write(root.join("logseq/config.edn"), b"{}\n").unwrap();
        std::fs::write(root.join("pages/a.md"), b"- base\n").unwrap();
        let (store, _, _) = Store::open(&root, Default::default()).unwrap();
        store.stop_watcher_for_tests();
        let _ = store.whole_graph();
        let store = Arc::new(store);
        let app_dir = dir.path().join("app");
        std::fs::create_dir_all(&app_dir).unwrap();
        let (mail_tx, mail_rx) = std::sync::mpsc::channel();
        let host = PageHost::start(
            &store,
            &app_dir,
            "unowned-conflict",
            DraftOwnership::Unowned,
            |_, _| {},
            move |mail| {
                let _ = mail_tx.send(mail);
            },
        )
        .unwrap();
        let session = serde_json::to_value(host.window_reloaded()).unwrap()["session"]
            .as_u64()
            .unwrap();
        let id = PageId::from("pages/a.md");
        let _opened = host.open(session, 1, &id, "a").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut version = None;
        while std::time::Instant::now() < deadline {
            if let Ok(mail) = mail_rx.recv_timeout(std::time::Duration::from_millis(50)) {
                let v = serde_json::to_value(&mail).unwrap();
                if let Some(ver) = v
                    .get("page")
                    .and_then(|p| p.get("version"))
                    .and_then(|n| n.as_u64())
                {
                    version = Some(ver);
                    break;
                }
            }
        }
        let version = version.expect("initial open mail with page version");
        std::fs::write(root.join("pages/a.md"), b"- external\n").unwrap();
        let edited = store.page_of(&id, b"- draft\n").unwrap().doc;
        let _ = host.submit(session, 2, "pages/a.md", &edited, version, None, &[]);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut saw_answer = false;
        let mut saw_conflict = false;
        while std::time::Instant::now() < deadline && !(saw_answer && saw_conflict) {
            if let Ok(mail) = mail_rx.recv_timeout(std::time::Duration::from_millis(50)) {
                let v = serde_json::to_value(&mail).unwrap();
                if v.get("answer")
                    .and_then(|a| a.get("id"))
                    .and_then(|i| i.as_u64())
                    == Some(2)
                {
                    saw_answer = true;
                }
                if v.get("page")
                    .and_then(|p| p.get("conflict"))
                    .and_then(|c| c.as_bool())
                    == Some(true)
                {
                    saw_conflict = true;
                }
            }
        }
        assert!(
            saw_answer && saw_conflict,
            "conflict did not settle: answer={saw_answer} conflict={saw_conflict}"
        );
        let (op, parses, walks, trash_added) =
            measure(&root, || host.delete(session, &id, Some(b"- external\n")));
        let kept = std::fs::read(root.join("pages/a.md")).ok().as_deref() == Some(b"- external\n");
        let total_trash = count_files_under(&root.join("logseq/.recycle"));
        cases.insert(
            "A8_unowned_conflicted::host".to_owned(),
            json!({
                "outcome": op_str(op),
                "kept": kept,
                "counters": {
                    "org_editable_parses": parses,
                    "plan_view_walks": walks,
                    "trash_files_added": trash_added,
                    "stage_marker_copy": total_trash,
                }
            }),
        );
        drop(host);
        store.close();
    }

    // A9: CLI stale --rev on read-only .org
    {
        let ro_org = b"* a\n*** skipped-level\n";
        let env = HarnessEnv::new(
            &[("pages/ro.org", ro_org)],
            ok_cfg,
            false,
            DraftOwnership::Owned,
        );
        let (res, parses, walks, trash) = measure(&env.root, || {
            verb(
                &env.slot,
                "page.delete",
                json!({ "name": "ro", "yes": true, "rev": "wrong" }),
            )
        });
        cases.insert(
            "A9_cli_stale_rev_ro_org::cli".to_owned(),
            record_entry(
                cli_str(res),
                env.file_kept("pages/ro.org", ro_org),
                parses,
                walks,
                trash,
            ),
        );
    }

    // A11: Non-UTF-8 .org and .md
    for (tag, rel, name, bytes) in [
        (
            "A11_non_utf8_org",
            "pages/bad.org",
            "bad",
            b"* \xff\xfe\n".as_slice(),
        ),
        (
            "A11_non_utf8_md",
            "pages/bad.md",
            "bad",
            b"- \xff\xfe\n".as_slice(),
        ),
    ] {
        let id = PageId::from(rel);
        let rev: String = FileRev::from_bytes(bytes).into();
        {
            let env = HarnessEnv::new(&[(rel, bytes)], ok_cfg, false, DraftOwnership::Owned);
            let (op, parses, walks, trash) = measure(&env.root, || {
                env.with_host(|h| h.delete(env.session, &id, Some(bytes)))
            });
            cases.insert(
                format!("{tag}::host"),
                record_entry(op_str(op), env.file_kept(rel, bytes), parses, walks, trash),
            );
        }
        {
            let env = HarnessEnv::new(&[(rel, bytes)], ok_cfg, false, DraftOwnership::Owned);
            let (res, parses, walks, trash) = measure(&env.root, || {
                env.with_host(|h| {
                    tine_ops::pages::delete_page_file(&env.store, h, env.session, rel, &rev)
                })
            });
            let outcome = match res {
                Ok(op) => op_str(op),
                Err(e) => format!("err:{:?}", e.kind()),
            };
            cases.insert(
                format!("{tag}::ops_file"),
                record_entry(outcome, env.file_kept(rel, bytes), parses, walks, trash),
            );
        }
        {
            let env = HarnessEnv::new(&[(rel, bytes)], ok_cfg, false, DraftOwnership::Owned);
            let (res, parses, walks, trash) = measure(&env.root, || {
                verb(
                    &env.slot,
                    "page.delete",
                    json!({ "name": name, "yes": true }),
                )
            });
            cases.insert(
                format!("{tag}::cli"),
                record_entry(
                    cli_str(res),
                    env.file_kept(rel, bytes),
                    parses,
                    walks,
                    trash,
                ),
            );
        }
    }

    // A11 corpus scan: 11 real graph corpora (16,913 files) + worg (293 files)
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let corpora: [(&str, PathBuf, bool); 11] = [
        (
            "samples/demo-graph",
            repo_root.join("samples/demo-graph"),
            false,
        ),
        ("src/mock/graph", repo_root.join("src/mock/graph"), false),
        (
            "tine-probe-graphs-owner3b/kitchen-sink",
            corpora_dir.join("tine-probe-graphs-owner3b/kitchen-sink"),
            false,
        ),
        (
            "tine-probe-graphs-owner3b/edge",
            corpora_dir.join("tine-probe-graphs-owner3b/edge"),
            false,
        ),
        (
            "tine-test-corpora/gh-1001/extracted",
            corpora_dir.join("tine-test-corpora/gh-1001/extracted"),
            false,
        ),
        (
            "tine-test-corpora/gh-911/graph",
            corpora_dir.join("tine-test-corpora/gh-911/graph"),
            false,
        ),
        (
            "tine-test-corpora/gh-868/extracted/tine-868-graph",
            corpora_dir.join("tine-test-corpora/gh-868/extracted/tine-868-graph"),
            false,
        ),
        (
            "tine-test-corpora/gh-868/extracted-2",
            corpora_dir.join("tine-test-corpora/gh-868/extracted-2"),
            false,
        ),
        (
            "tine-test-corpora/gh-295/extracted/anon-test",
            corpora_dir.join("tine-test-corpora/gh-295/extracted/anon-test"),
            false,
        ),
        (
            "lsdoc/bench/corpus/logseq-docs",
            corpora_dir.join("lsdoc/bench/corpus/logseq-docs"),
            true,
        ),
        (
            "probe-graphs/realistic10k",
            corpora_dir.join("probe-graphs/realistic10k"),
            false,
        ),
    ];

    let mut total_md = 0u64;
    let mut total_org = 0u64;
    let mut total_ed_org = 0u64;
    let mut corpus_ro_files: Vec<String> = Vec::new();
    for (label, path, include_root_md) in &corpora {
        let (md, org, ed_org, ro) = scan_corpus_dir(path, *include_root_md);
        total_md += md;
        total_org += org;
        total_ed_org += ed_org;
        for f in ro {
            corpus_ro_files.push(format!("{label}:{f}"));
        }
    }
    let (worg_org, worg_ed_org, worg_ro) =
        scan_worg_dir(&corpora_dir.join("lsdoc/bench/corpus/worg"));

    json!({
        "cases": cases,
        "corpus": {
            "graphs": 11,
            "md": total_md,
            "org": total_org,
            "editable_org": total_ed_org,
            "total_files": total_md + total_org,
            "read_only_files": corpus_ro_files,
            "worg_org": worg_org,
            "worg_editable_org": worg_ed_org,
            "worg_read_only_count": worg_ro.len(),
        }
    })
}

#[test]
#[ignore]
fn run_delete_refusal_harness() {
    let w0 = run_once();
    let w1 = run_once();
    assert_eq!(
        w0, w1,
        "worker 0 and worker 1 outcomes/counters must match identically"
    );
    let text = serde_json::to_string_pretty(&w0).unwrap();
    if let Ok(out_path) = std::env::var("DELETE_REFUSAL_OUT") {
        std::fs::write(&out_path, &text).unwrap();
    } else {
        println!("HARNESS_DESKTOP_JSON_START\n{text}\nHARNESS_DESKTOP_JSON_END");
    }
}

//! Owner-interface tests generated from the `block.edit` id-row model table
//! (`owner-home-id-model.md`): all 6 old-block shapes x all 6 sent-text columns
//! (including sub-shapes) across Markdown and Org.

use crate::verbs::{answer_owner_verb, Binding, Log};
use crate::wire::{ErrorBody, Request};
use crate::write::{Flushed, TURN_WAIT};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tine_graph_features::search::SearchLanes;
use tine_names::{PageId, PageKind};
use tine_store::{Cancel, DraftOwnership, LoadError, PageHost, Store, WholeGraph};
use tine_text::authored::AuthoredId;
use tine_text::block_regions::{self, block_ids};

const U: &str = "6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f";
const U_UP: &str = "6512BD43-D9CA-4E3B-9F7A-1A2B3C4D5E6F";
const V: &str = "750e8400-e29b-41d4-a716-446655440000";
const W: &str = "650e8400-e29b-41d4-a716-446655440000";
const W_UP: &str = "650E8400-E29B-41D4-A716-446655440000";

struct TestOwner {
    host: PageHost,
    store: Arc<Store>,
    root: PathBuf,
    _dir: tempfile::TempDir,
}

impl TestOwner {
    fn seeded(pages: &[(String, String)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("graph");
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::create_dir_all(root.join("journals")).unwrap();
        std::fs::create_dir_all(root.join("logseq")).unwrap();
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        for (rel, body) in pages {
            std::fs::write(root.join(rel), body).unwrap();
        }
        let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
        store.whole_graph().unwrap();
        let host = PageHost::start(
            &store,
            &dir.path().join("app"),
            "test-graph",
            DraftOwnership::Owned,
            |_, _| {},
            |_| {},
        )
        .unwrap();
        Self {
            host,
            store,
            root,
            _dir: dir,
        }
    }

    fn call(&self, verb: &str, args: Value) -> Result<Value, ErrorBody> {
        answer_owner_verb(
            self,
            &Request {
                id: 1,
                verb: verb.into(),
                args,
            },
        )
    }
}

impl Binding for TestOwner {
    fn store(&self) -> &Arc<Store> {
        &self.store
    }
    fn git_environment(&self) -> &'static crate::git_autocommit::GitEnvironment {
        unreachable!()
    }
    fn view(&self) -> Result<WholeGraph, LoadError> {
        self.store.whole_graph_reconciled()
    }
    fn root_key(&self) -> &Path {
        &self.root
    }
    fn turn_wait(&self) -> Duration {
        TURN_WAIT
    }
    fn with_host<T>(&self, work: impl FnOnce(&PageHost) -> T) -> Result<T, ErrorBody> {
        Ok(work(&self.host))
    }
    fn flush_window(&self, _: Option<&str>) -> Option<Flushed> {
        None
    }
    fn shell_text(&self, _: &'static str) -> &'static str {
        ""
    }
    fn search_lanes(&self) -> &SearchLanes {
        unreachable!()
    }
    fn query_run<T>(&self, _: impl FnOnce(&Cancel) -> T) -> T {
        unreachable!()
    }
    fn current_page(&self) -> Result<Value, ErrorBody> {
        unreachable!()
    }
    fn log(&self) -> Log {
        |_, _| {}
    }
    fn renamed(
        &self,
        _: &str,
        _: &str,
        _: Option<&str>,
        _: PageKind,
        _: &tine_ops::pages::RenameReport,
    ) {
        unreachable!()
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn export_bundle(&self) -> Vec<(String, Vec<u8>)> {
        unreachable!()
    }
}

fn make_block(org: bool, ids: &[&str]) -> String {
    if org {
        if ids.is_empty() {
            "* one\n".into()
        } else {
            let mut s = "* one\n:PROPERTIES:\n".to_string();
            for v in ids {
                if v.is_empty() {
                    s.push_str(":id:\n");
                } else {
                    s.push_str(&format!(":id: {v}\n"));
                }
            }
            s.push_str(":END:\n");
            s
        }
    } else if ids.is_empty() {
        "- one\n".into()
    } else {
        let mut s = "- one\n".to_string();
        for v in ids {
            if v.is_empty() {
                s.push_str("  id:: \n");
            } else {
                s.push_str(&format!("  id:: {v}\n"));
            }
        }
        s
    }
}

fn make_edit(org: bool, ids: &[&str]) -> String {
    if org {
        if ids.is_empty() {
            "edited".into()
        } else {
            let mut s = "edited\n:PROPERTIES:\n".to_string();
            for v in ids {
                if v.is_empty() {
                    s.push_str(":id:\n");
                } else {
                    s.push_str(&format!(":id: {v}\n"));
                }
            }
            s.push_str(":END:");
            s
        }
    } else if ids.is_empty() {
        "edited".into()
    } else {
        let mut s = "edited".to_string();
        for v in ids {
            s.push_str(&format!("\nid:: {v}"));
        }
        s
    }
}

/// Oracle for the two-rule `block.edit` id-row model:
/// returns `Ok(expected_rows_after)` on accept, or `Err((existing_id, supplied_id))` on refuse.
fn model_expect(
    old: &[&'static str],
    sent: &[&'static str],
) -> Result<Vec<&'static str>, (&'static str, &'static str)> {
    let joined: Vec<&'static str> = if sent.is_empty() {
        old.to_vec()
    } else {
        sent.to_vec()
    };
    let Some(&existing) = old.iter().find(|v| !v.is_empty()) else {
        return Ok(joined);
    };
    let unchanged = joined.len() == old.len()
        && old
            .iter()
            .zip(&joined)
            .all(|(a, b)| a.eq_ignore_ascii_case(b));
    let canonical = !joined.is_empty() && joined.iter().all(|v| v.eq_ignore_ascii_case(existing));
    if unchanged || canonical {
        Ok(joined)
    } else {
        let supplied = joined
            .iter()
            .copied()
            .find(|v| !v.eq_ignore_ascii_case(existing))
            .unwrap_or("");
        Err((existing, supplied))
    }
}

#[test]
fn block_edit_matches_id_row_model_table_every_cell() {
    let old_rows: &[(&str, &[&str])] = &[
        ("none", &[]),
        ("one_id", &[U]),
        ("blank_only", &[""]),
        ("blank_before_id", &["", U]),
        ("blank_after_id", &[U, ""]),
        ("two_ids", &[U, V]),
    ];

    let sent_cols: &[(&str, &[&str])] = &[
        ("none_sent", &[]),
        ("same_id", &[U]),
        ("same_id_upper", &[U_UP]),
        ("blank_only_sent", &[""]),
        ("same_plus_blank", &[U, ""]),
        ("blank_plus_same", &["", U]),
        ("same_plus_2blanks", &[U, "", ""]),
        ("2blanks_plus_same", &["", "", U]),
        ("2blanks_only", &["", ""]),
        ("both_plus_blank", &[U, V, ""]),
        ("other_id", &[W]),
        ("other_id_upper", &[W_UP]),
        ("same_plus_other", &[U, W]),
        ("both_ids", &[U, V]),
        ("both_ids_swapped", &[V, U]),
        ("second_id_only", &[V]),
        ("both_ids_plus_dup_second", &[U, V, V]),
    ];

    struct Case {
        org: bool,
        page_name: String,
        rel: String,
        old_name: &'static str,
        old_ids: &'static [&'static str],
        sent_name: &'static str,
        sent_ids: &'static [&'static str],
        initial: String,
    }

    let mut cases = Vec::new();
    let mut pages = Vec::new();
    let mut idx = 0usize;
    for org in [false, true] {
        let ext = if org { "org" } else { "md" };
        for &(old_name, old_ids) in old_rows {
            let initial = make_block(org, old_ids);
            for &(sent_name, sent_ids) in sent_cols {
                let page_name = format!("c{idx}");
                let rel = format!("pages/{page_name}.{ext}");
                pages.push((rel.clone(), initial.clone()));
                cases.push(Case {
                    org,
                    page_name,
                    rel,
                    old_name,
                    old_ids,
                    sent_name,
                    sent_ids,
                    initial: initial.clone(),
                });
                idx += 1;
            }
        }
    }

    let owner = TestOwner::seeded(&pages);
    for c in &cases {
        let fmt = if c.org { "org" } else { "md" };
        let label = format!("{fmt}:{}:{}", c.old_name, c.sent_name);
        let show = owner
            .call("page.show", json!({"name": c.page_name}))
            .unwrap();
        let handle = format!(
            "{}/{}",
            c.page_name,
            show["page"]["blocks"][0]["handle"].as_str().unwrap()
        );
        let edit_text = make_edit(c.org, c.sent_ids);
        let res = owner.call("block.edit", json!({"handle": handle, "text": edit_text}));
        let on_disk = std::fs::read_to_string(owner.root.join(&c.rel)).unwrap();
        let doc = owner.store.page(&PageId::from(c.rel.as_str())).unwrap().doc;
        let raw = &doc.blocks[0].raw;
        let reg = block_regions::parse(raw, c.org);
        let actual_rows: Vec<&str> = reg.primary_id_rows().collect();
        let actual_ids = block_ids(raw, c.org);

        match model_expect(c.old_ids, c.sent_ids) {
            Ok(expect_rows) => {
                assert!(res.is_ok(), "{label}: expected ACCEPT, got {res:?}");
                assert_eq!(actual_rows, expect_rows, "{label}: primary_id_rows");
                let mut expect_ids: Vec<String> = Vec::new();
                for v in &expect_rows {
                    let low = v.to_ascii_lowercase();
                    if !low.is_empty() && !expect_ids.contains(&low) {
                        expect_ids.push(low);
                    }
                }
                assert_eq!(actual_ids, expect_ids, "{label}: block_ids");
            }
            Err((existing, supplied)) => {
                let err = res.expect_err(&format!("{label}: expected REFUSE"));
                assert_eq!(err.code, "refused", "{label}");
                assert_eq!(
                    err.detail.as_ref().and_then(|d| d.get("reason")),
                    Some(&json!("identity-change")),
                    "{label}"
                );
                assert_eq!(
                    err.message,
                    format!(
                        "block.edit refuses to replace existing id {existing} with supplied id {supplied}"
                    ),
                    "{label}"
                );
                assert_eq!(
                    on_disk, c.initial,
                    "{label}: refused edit must not alter file"
                );
                assert_eq!(actual_rows, c.old_ids, "{label}: primary_id_rows preserved");
            }
        }
    }
}

/// Regression proof for every cell that changed vs `e1b33416b`:
/// fails on `e1b33416b` and passes after the model-based `bad_edit_id`.
#[test]
fn block_edit_changed_cells_since_e1b33416b() {
    let changed: &[(&str, &[&str], &[&str], &str)] = &[
        // e1b33416b accepted moving blank before U (reordering the primary id rows).
        ("blank_after_id_reordered_before", &[U, ""], &["", U], ""),
        // e1b33416b accepted reordering blank after U.
        ("blank_before_id_reordered_after", &["", U], &[U, ""], ""),
        // e1b33416b accepted adding a duplicate second id V.
        ("two_ids_extra_dup_second", &[U, V], &[U, V, V], V),
        // e1b33416b refused swapped/second-only with empty supplied id instead of V.
        ("two_ids_swapped", &[U, V], &[V, U], V),
        ("two_ids_second_only", &[U, V], &[V], V),
    ];

    let mut pages = Vec::new();
    for org in [false, true] {
        let ext = if org { "org" } else { "md" };
        for (i, &(_, old_ids, _, _)) in changed.iter().enumerate() {
            let name = format!("r{}_{i}", if org { "o" } else { "m" });
            pages.push((format!("pages/{name}.{ext}"), make_block(org, old_ids)));
        }
    }
    let owner = TestOwner::seeded(&pages);

    for org in [false, true] {
        let ext = if org { "org" } else { "md" };
        for (i, &(label, old_ids, sent_ids, expect_supplied)) in changed.iter().enumerate() {
            let name = format!("r{}_{i}", if org { "o" } else { "m" });
            let rel = format!("pages/{name}.{ext}");
            let show = owner.call("page.show", json!({"name": name})).unwrap();
            let handle = format!(
                "{name}/{}",
                show["page"]["blocks"][0]["handle"].as_str().unwrap()
            );
            let err = owner
                .call(
                    "block.edit",
                    json!({"handle": handle, "text": make_edit(org, sent_ids)}),
                )
                .expect_err(&format!("{ext}:{label}: must refuse"));
            assert_eq!(
                err.detail.as_ref().and_then(|d| d.get("reason")),
                Some(&json!("identity-change")),
                "{ext}:{label}"
            );
            assert_eq!(
                err.message,
                format!(
                    "block.edit refuses to replace existing id {U} with supplied id {expect_supplied}"
                ),
                "{ext}:{label}"
            );
            let doc = owner.store.page(&PageId::from(rel.as_str())).unwrap().doc;
            let reg = block_regions::parse(&doc.blocks[0].raw, org);
            assert_eq!(
                reg.primary_id_rows().collect::<Vec<_>>(),
                old_ids,
                "{ext}:{label}"
            );
            assert_eq!(
                AuthoredId::of_regions(&reg).map(|a| a.as_str()),
                Some(U),
                "{ext}:{label}: AuthoredId::of_regions stays intact"
            );
        }
    }
}

/// Regression proof (REG-CLI-EDIT-BLANK-ID-LOSS): on develop, sending a blank
/// `id:: ` (or `:id:`) row against a block that already has a blank row before
/// `id:: U` matched `current.id == ""`, was accepted, and deleted `id:: U`.
#[test]
fn block_edit_refuses_blank_row_that_would_delete_existing_id() {
    for org in [false, true] {
        let ext = if org { "org" } else { "md" };
        let initial = make_block(org, &["", U]);
        let rel = format!("pages/blank_before.{ext}");
        let owner = TestOwner::seeded(&[(rel.clone(), initial.clone())]);
        let show = owner
            .call("page.show", json!({"name": "blank_before"}))
            .unwrap();
        let handle = format!(
            "blank_before/{}",
            show["page"]["blocks"][0]["handle"].as_str().unwrap()
        );
        for (label, sent) in [("one_blank", &[""][..]), ("two_blanks", &["", ""][..])] {
            let err = owner
                .call(
                    "block.edit",
                    json!({"handle": handle, "text": make_edit(org, sent)}),
                )
                .expect_err(&format!("{ext}:{label}: must refuse instead of deleting U"));
            assert_eq!(err.code, "refused", "{ext}:{label}");
            assert_eq!(
                err.detail.as_ref().and_then(|d| d.get("reason")),
                Some(&json!("identity-change")),
                "{ext}:{label}"
            );
            assert_eq!(
                err.message,
                format!("block.edit refuses to replace existing id {U} with supplied id "),
                "{ext}:{label}"
            );
            assert_eq!(
                std::fs::read_to_string(owner.root.join(&rel)).unwrap(),
                initial,
                "{ext}:{label}: file must stay untouched"
            );
            let doc = owner.store.page(&PageId::from(rel.as_str())).unwrap().doc;
            let reg = block_regions::parse(&doc.blocks[0].raw, org);
            assert_eq!(AuthoredId::of_regions(&reg).map(|a| a.as_str()), Some(U));
        }
    }
}

/// `block.show`, `block.edit` (UUID and positional handles), `block.delete`
/// (broken-ref confirmation via `removal_refs`), and graph block-ref lookup all
/// share `AuthoredId::of_regions` on a block with a blank row before `id:: U`.
#[test]
fn block_show_edit_delete_and_refs_agree_on_blank_before_id() {
    for org in [false, true] {
        let ext = if org { "org" } else { "md" };
        let target_rel = format!("pages/target.{ext}");
        let ref_rel = format!("pages/referrer.{ext}");
        let ref_body = if org {
            format!("* sees (({U}))\n")
        } else {
            format!("- sees (({U}))\n")
        };
        let owner = TestOwner::seeded(&[
            (target_rel.clone(), make_block(org, &["", U])),
            (ref_rel, ref_body),
        ]);

        // 1. block.show U succeeds (index + matches_doc_block + resolve_on agree).
        let shown = owner
            .call("block.show", json!({"uuid": U}))
            .expect(&format!("{ext}: block.show must find U after blank row"));
        assert_eq!(shown["block"]["group"]["page"], "target", "{ext}");
        assert!(
            shown["block"]["group"]["blocks"][0]["handle"]
                .as_str()
                .is_some(),
            "{ext}: host_preview must resolve via AuthoredId::of_regions"
        );

        // 2. Graph block-ref lookup resolves ((U)) to target.
        let graph = owner.store.whole_graph_reconciled().unwrap();
        let resolved = graph.blocks(&[U.to_string()], true).unwrap();
        assert_eq!(
            resolved[0].as_ref().map(|g| g.page.as_str()),
            Some("target"),
            "{ext}: resolve_blocks must find U"
        );

        // 3. block.edit addressed by U refuses replacing U with W naming U.
        let err = owner
            .call(
                "block.edit",
                json!({"handle": U, "text": make_edit(org, &[W])}),
            )
            .expect_err(&format!("{ext}: block.edit U -> W must refuse"));
        assert_eq!(
            err.message,
            format!("block.edit refuses to replace existing id {U} with supplied id {W}"),
            "{ext}"
        );

        // 4. block.edit addressed by U accepts plain edit and preserves ["", U].
        owner
            .call("block.edit", json!({"handle": U, "text": "edited"}))
            .expect(&format!("{ext}: block.edit U plain text must succeed"));
        let doc = owner
            .store
            .page(&PageId::from(target_rel.as_str()))
            .unwrap()
            .doc;
        let reg = block_regions::parse(&doc.blocks[0].raw, org);
        assert_eq!(
            reg.primary_id_rows().collect::<Vec<_>>(),
            vec!["", U],
            "{ext}"
        );
        assert_eq!(AuthoredId::of_regions(&reg).map(|a| a.as_str()), Some(U));

        // 5. block.delete U sees incoming ((U)) reference via removal_refs and asks confirmation.
        let del_err = owner
            .call("block.delete", json!({"handle": U}))
            .expect_err(&format!("{ext}: block.delete U must ask confirmation"));
        assert_eq!(del_err.code, "refused", "{ext}");
        assert_eq!(
            del_err.detail.as_ref().and_then(|d| d.get("reason")),
            Some(&json!("confirmation")),
            "{ext}"
        );
        assert_eq!(
            del_err.detail.as_ref().and_then(|d| d.get("broken_refs")),
            Some(&json!(1)),
            "{ext}"
        );
    }
}

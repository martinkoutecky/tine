use super::super::{apply_refused, page_turn, write_page_in_turn, Flushed, TURN_WAIT};
use crate::pages::{host_deleted, remove_named_page, rename_named_page};
use crate::verbs::{Binding, Log};
use crate::wire::ErrorBody;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tine_names::{PageId, PageKind};
use tine_pagehost::{ApplyRefusal, DraftOwnership, PageHost, PageOperation};
use tine_store::search::SearchLanes;
use tine_store::{Cancel, EditKind, LoadError, Store, WholeGraph};

const BUSY: &str = "Tine is still finishing another change to these pages. Try again in a moment.";
const UNSAVED: &str = "Save or discard them in the app, then try again.";
const BODY: &str = "- one\n";

fn assert_refusal(error: ErrorBody, reason: &str, page: Option<&str>, words: &str) {
    assert_eq!(error.code, "refused");
    assert_eq!(
        error.detail,
        Some(json!({"admitted": false, "reason": reason, "page": page}))
    );
    assert_eq!(error.message, words);
}

#[test]
fn host_write_busy_uses_the_planning_notice() {
    let page = PageId::from("pages/a.md");
    assert_refusal(
        apply_refused(ApplyRefusal::Busy, &page),
        "page-busy",
        Some(page.as_str()),
        BUSY,
    );
}

#[test]
fn host_delete_waiting_uses_the_write_notice() {
    let page = PageId::from("pages/a.md");
    assert_refusal(
        host_deleted(PageOperation::Waiting, &page).unwrap_err(),
        "page-busy",
        Some(page.as_str()),
        BUSY,
    );
}

#[test]
fn host_write_unsaved_names_its_blocking_page() {
    let page = PageId::from("pages/a.md");
    assert_refusal(
        apply_refused(
            ApplyRefusal::Unsaved {
                participant: page.clone(),
                spelling: page.clone(),
            },
            &page,
        ),
        "unsaved",
        Some(page.as_str()),
        &format!("“pages/a.md” has changes Tine could not save. {UNSAVED}"),
    );
}

#[test]
fn window_unsaved_refuses_a_block_write_before_planning() {
    let slot = UnsavedWindow::new();
    let page = PageId::from("pages/a.md");
    let turn = page_turn(&slot, &page).unwrap();
    let error = write_page_in_turn(
        &slot,
        turn,
        &page,
        EditKind::SaveBlock,
        None,
        false,
        |_, _, _, _| panic!("the window refused to flush"),
    )
    .unwrap_err();
    slot.assert_page_kept();
    assert_refusal(
        error,
        "unsaved",
        Some(page.as_str()),
        &format!("“a” has changes Tine could not save. {UNSAVED}"),
    );
}

#[test]
fn window_unsaved_refuses_a_page_delete() {
    let slot = UnsavedWindow::new();
    let error = remove_named_page(&slot, &json!({"name":"a","yes":true})).unwrap_err();
    slot.assert_page_kept();
    assert_refusal(
        error,
        "unsaved",
        None,
        &format!("“a” has changes Tine could not save. {UNSAVED}"),
    );
}

#[test]
fn window_unsaved_refuses_a_graph_wide_rename() {
    let slot = UnsavedWindow::new();
    let error = rename_named_page(&slot, &json!({"old":"a","new":"b"})).unwrap_err();
    slot.assert_page_kept();
    assert_refusal(
        error,
        "unsaved",
        None,
        &format!("The window has changes Tine could not save. {UNSAVED}"),
    );
}

struct UnsavedWindow {
    unsaved: bool,
    host: PageHost,
    store: Arc<Store>,
    root: PathBuf,
    _dir: tempfile::TempDir,
}

impl UnsavedWindow {
    fn new() -> Self {
        Self::seed("pages/a.md", BODY, true)
    }

    fn seed(file: &str, body: &str, unsaved: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("graph");
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::create_dir_all(root.join("journals")).unwrap();
        std::fs::create_dir_all(root.join("logseq")).unwrap();
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        std::fs::write(root.join(file), body).unwrap();
        let store = Arc::new(
            Store::open(
                &root,
                tine_store::OpenOptions {
                    launch_checkpoint: Some(root.join("launch.bin")),
                    ..Default::default()
                },
            )
            .unwrap()
            .0,
        );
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
            unsaved,
            host,
            store,
            root,
            _dir: dir,
        }
    }

    fn assert_page_kept(&self) {
        assert_eq!(
            std::fs::read_to_string(self.root_key().join("pages/a.md")).unwrap(),
            BODY
        );
        assert!(!self.root_key().join("pages/b.md").exists());
    }
}

impl Binding for UnsavedWindow {
    fn store(&self) -> &Arc<Store> {
        &self.store
    }
    fn git_environment(&self) -> &'static crate::git_autocommit::GitEnvironment {
        unreachable!()
    }
    fn view(&self) -> Result<WholeGraph, LoadError> {
        self.store.view(tine_store::Purpose::Lookup)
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
        self.unsaved.then_some(Flushed::Unsaved)
    }
    fn shell_text(&self, _: &'static str) -> &'static str {
        unreachable!()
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

#[test]
fn id_rows_survive_edit_and_reopen() {
    let u = "6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f";
    for (file, before, wiped) in [
        (
            "pages/a.md",
            format!("- one\n  id:: \n  id:: {u}\n"),
            "edited\nid:: ",
        ),
        (
            "pages/a.org",
            format!("* one\n:PROPERTIES:\n:id:\n:id: {u}\n:END:\n"),
            "edited\n:PROPERTIES:\n:id:\n:END:",
        ),
        (
            "pages/a.md",
            format!("- one\n  :PROPERTIES:\n  :id: {u}\n  :END:\n"),
            "edited",
        ),
    ] {
        let slot = UnsavedWindow::seed(file, &before, false);
        let verb = |name: &str, args| {
            crate::verbs::answer_owner_verb(
                &slot,
                &crate::wire::Request {
                    id: 1,
                    verb: name.into(),
                    args,
                },
            )
        };
        let page = verb("page.show", json!({"name":"a"})).unwrap();
        let handle = format!(
            "a/{}",
            page["page"]["blocks"][0]["handle"].as_str().unwrap()
        );
        let path = slot.root.join(file);
        let result = verb("block.edit", json!({"handle":handle,"text":wiped}));
        assert_eq!(std::fs::read(&path).unwrap(), before.as_bytes());
        assert_eq!(
            result.unwrap_err().detail.unwrap()["reason"],
            "identity-change"
        );
        verb("block.show", json!({"uuid":u})).unwrap();
        let text = if wiped == "edited" {
            format!("edited\n:PROPERTIES:\n:id: {u}\n:END:")
        } else {
            "edited".to_owned()
        };
        verb("block.edit", json!({"handle":u,"text":text})).unwrap();
        let saved = before.replace("one", "edited");
        assert_eq!(std::fs::read(&path).unwrap(), saved.as_bytes());
        slot.store.write_checkpoint_now();
        slot.store.close();
        let warm = Store::open(
            &slot.root,
            tine_store::OpenOptions {
                launch_checkpoint: Some(slot.root.join("launch.bin")),
                ..Default::default()
            },
        )
        .unwrap()
        .0;
        let view = warm.whole_graph().unwrap();
        assert_eq!(
            warm.diagnostics()["checkpoint"]["load"]["outcome"],
            "loaded"
        );
        assert_eq!(view.block_file(u).unwrap().as_str(), file);
        assert!(view.blocks(&[u.into()], true).unwrap()[0].is_some());
        assert_eq!(std::fs::read(&path).unwrap(), saved.as_bytes());
        warm.close();
    }
}

#[test]
fn block_add_anchor_stamping_preserves_blank_id_rows_and_folded_directives() {
    for (file, anchor_before, place_key) in [
        ("pages/a.md", "- one\n  id:: \n  #+id: keep\n", "under"),
        (
            "pages/a.md",
            "- one\n  k:: v\n  #+id: keep\n  id:: \n",
            "after",
        ),
        ("pages/a.md", "- one\n  id:: \n  id:: \n", "before"),
        ("pages/a.md", "- one\n  k:: v\n  #+id: keep\n", "under"),
        (
            "pages/a.md",
            "- one\n  :PROPERTIES:\n  :id:\n  :END:\n",
            "after",
        ),
        (
            "pages/a.org",
            "* one\n:PROPERTIES:\n:id:\n:END:\n#+id: keep\n",
            "under",
        ),
        (
            "pages/a.org",
            "* one\n:PROPERTIES:\n:k: v\n:END:\n#+id: keep\n",
            "after",
        ),
    ] {
        let slot = UnsavedWindow::seed(file, anchor_before, false);
        let verb = |name: &str, args| {
            crate::verbs::answer_owner_verb(
                &slot,
                &crate::wire::Request {
                    id: 1,
                    verb: name.into(),
                    args,
                },
            )
        };
        let page = verb("page.show", json!({"name": "a"})).unwrap();
        let handle = format!(
            "a/{}",
            page["page"]["blocks"][0]["handle"].as_str().unwrap()
        );
        verb(
            "block.add",
            json!({ place_key: handle, "content": "added" }),
        )
        .unwrap();
        let saved = std::fs::read_to_string(slot.root.join(file)).unwrap();
        assert!(
            saved.contains(anchor_before.trim_end()),
            "anchor altered for {file} ({place_key}):\n{saved}"
        );
        assert!(saved.contains("added"), "{saved}");
        slot.store.close();
    }

    // Ordinary ID-less anchor still receives a stamped UUID.
    let slot = UnsavedWindow::seed("pages/a.md", "- one\n", false);
    let verb = |name: &str, args| {
        crate::verbs::answer_owner_verb(
            &slot,
            &crate::wire::Request {
                id: 1,
                verb: name.into(),
                args,
            },
        )
    };
    let page = verb("page.show", json!({"name": "a"})).unwrap();
    let handle = format!(
        "a/{}",
        page["page"]["blocks"][0]["handle"].as_str().unwrap()
    );
    verb("block.add", json!({ "under": handle, "content": "child" })).unwrap();
    let saved = std::fs::read_to_string(slot.root.join("pages/a.md")).unwrap();
    assert!(saved.contains("id:: "), "{saved}");
    assert!(saved.contains("child"), "{saved}");
    slot.store.close();
}

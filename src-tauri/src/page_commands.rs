//! The page host's commands and its mail bridge (STEP3 §3, plan v3 P1). A
//! window issues them through `src/document/host/protocol.ts` `HostPort`;
//! mutating commands carry the window's session (R8, S2), so a command from
//! an earlier window or owner binding is not admitted. Every graph-window
//! binding runs a host (`graph.rs` `load_graph_for_label`, step 3b P2b); a
//! binding mid-restore or revoked answers with the stale-binding error.

use crate::state::{off_ui, slot_for_context, GraphContext, GraphSlot, PageHostSlot};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tine_index::model::PageDto;
use tine_names::PageId;
use tine_pagehost::{
    DiskToken, DraftStatus, Opened, PageHost, PageMail, PageOperation, PublishedRevision, Reloaded,
    UnsavedPage,
};
use tine_store::{EditKind, PageRefusal};

/// A window page input. The editable DTO may omit fields that the native
/// response always serializes, including its default format and flags.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(type = "import(\"../types\").PageDto"))]
pub(crate) struct PageInput(pub(crate) PageDto);

/// Run `work` on the binding's running host, under the slot's host read
/// lock: a restore (S8) or a retirement waits for it, and it for them.
pub(crate) fn with_host<T>(
    slot: &GraphSlot,
    work: impl FnOnce(&PageHost) -> T,
) -> Result<T, String> {
    match &*slot.host.read().unwrap_or_else(|e| e.into_inner()) {
        PageHostSlot::Running(host) => Ok(work(host)),
        PageHostSlot::Off => Err(crate::state::NO_PAGE_HOST.into()),
        PageHostSlot::Revoked => Err(crate::state::STALE_BINDING.into()),
    }
}

async fn hosted<T: Send + 'static>(
    ctx: GraphContext<'_>,
    work: impl FnOnce(&PageHost) -> T + Send + 'static,
) -> Result<T, String> {
    let slot = slot_for_context(&ctx)?;
    off_ui(move || with_host(&slot, work)).await
}

/// A published page's edit kinds (OG-RULES Rule 8, STEP3 §3.2), in the
/// opt-in debug log: the host's kinds sink.
pub(crate) fn log_edit_kinds(page: &str, kinds: &[EditKind]) {
    if crate::debug::debug_enabled() {
        crate::debug::diag_private("edit-kinds", format!("{page}: {kinds:?}"));
    }
}

const PAGE_MAIL: &str = "page-mail";

#[cfg(test)]
pub(crate) fn page_mail_event_signature() -> tine_interface::EventSig {
    tine_interface::EventSig::new::<PageMail>(PAGE_MAIL, Some("onPageMail"))
}

/// Where page mail goes: the window that owns the binding (`label`). An
/// adopting window retargets it (`PageHost::retarget`, S2).
pub(crate) fn page_mail_sink(
    app: tauri::AppHandle,
    label: String,
) -> impl FnMut(PageMail) + Send + 'static {
    use tauri::Emitter;
    move |mail| {
        let _ = app.emit_to(label.as_str(), PAGE_MAIL, mail);
    }
}

/// Crash-recovery availability for the `load_graph` reply (§4, B-Q1);
/// None with no host.
pub(crate) fn draft_status(slot: &GraphSlot) -> Option<DraftStatus> {
    with_host(slot, PageHost::draft_status).ok()
}

#[tine_interface::command]
pub(crate) async fn page_window_reloaded(ctx: GraphContext<'_>) -> Result<Reloaded, String> {
    hosted(ctx, PageHost::window_reloaded).await
}

/// `page_open`'s reply: the host's key, or why it was not admitted.
#[derive(serde::Serialize)]
#[serde(untagged)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) enum OpenReply {
    Opened(Opened),
    Refused(PageRefusal),
}

/// One page of a `page_open` call.
#[derive(serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields = nullable))]
pub(crate) struct OpenPage {
    id: u64,
    path: String,
    proposal_day: Option<i64>,
}

/// PERF-FIXES D3: the window's back-to-back opens (a carry-over's sources)
/// arrive as one call, in id order, and are admitted one by one as before;
/// one round trip and one blocking-pool hop instead of one per page.
#[tine_interface::command]
pub(crate) async fn page_open(
    session: u64,
    pages: Vec<OpenPage>,
    ctx: GraphContext<'_>,
) -> Result<Vec<OpenReply>, String> {
    hosted(ctx, move |host| {
        pages
            .iter()
            .map(|page| {
                let path = PageId::from(page.path.as_str());
                match page.proposal_day {
                    Some(day) => match tine_names::Day::from_ordinal(day) {
                        Ok(day) => host.open_journal_proposal(session, page.id, &path, day),
                        Err(error) => Err(PageRefusal::InvalidTarget {
                            message: error.to_string(),
                        }),
                    },
                    None => host.open(session, page.id, &path),
                }
                .map_or_else(OpenReply::Refused, OpenReply::Opened)
            })
            .collect()
    })
    .await
}

/// A request whose text was typed on none the host has: no version of a page (they start at 1).
const NO_VERSION: u64 = 0;

#[allow(clippy::too_many_arguments)]
#[tine_interface::command]
pub(crate) async fn page_submit(
    session: u64,
    id: u64,
    key: String,
    dto: PageInput,
    version: Option<u64>,
    resolve: Option<DiskToken>,
    kinds: Vec<EditKind>,
    ctx: GraphContext<'_>,
) -> Result<Option<PageRefusal>, String> {
    hosted(ctx, move |host| {
        host.admitted(session, &key)
            .and_then(|admission| {
                let version = version.unwrap_or(NO_VERSION);
                host.submit_admitted(&admission, id, &dto.0, version, resolve.as_ref(), &kinds)
            })
            .err()
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn page_move(
    session: u64,
    id: u64,
    source: (String, PageInput, Option<u64>),
    receiver: (String, PageInput, Option<u64>),
    kinds: Vec<EditKind>,
    ctx: GraphContext<'_>,
) -> Result<Option<PageRefusal>, String> {
    hosted(ctx, move |host| {
        host.move_blocks(
            session,
            id,
            (&source.0, &source.1 .0, source.2.unwrap_or(NO_VERSION)),
            (
                &receiver.0,
                &receiver.1 .0,
                receiver.2.unwrap_or(NO_VERSION),
            ),
            &kinds,
        )
        .err()
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn page_discard(
    session: u64,
    id: u64,
    key: String,
    version: Option<u64>,
    keep: Option<bool>,
    ctx: GraphContext<'_>,
) -> Result<Option<PageRefusal>, String> {
    hosted(ctx, move |host| {
        host.discard(session, id, &key, version.unwrap_or(NO_VERSION), keep)
            .err()
    })
    .await
}

/// The window shows `version` of the page and types on that text from now on, or (`shown` false) cannot show it.
/// Either way it can be sent the next.
#[tine_interface::command]
pub(crate) async fn page_shown(
    session: u64,
    key: String,
    version: u64,
    shown: bool,
    ctx: GraphContext<'_>,
) -> Result<(), String> {
    hosted(ctx, move |host| host.shown(session, &key, version, shown)).await
}

#[tine_interface::command]
pub(crate) async fn page_close(
    session: u64,
    id: u64,
    key: String,
    ctx: GraphContext<'_>,
) -> Result<Option<PageRefusal>, String> {
    hosted(ctx, move |host| host.close(session, id, &key).err()).await
}

/// A page deletion inside autocommit's two commits (`git_settings::around`),
/// then `gone` once it may have deleted. A refused, stale or waiting one
/// changed nothing; a stale, read-only or owner-lock-refused one, like a failed
/// one, leaves only the first commit.
pub(crate) fn around_delete(
    root: &std::path::Path,
    verb: impl FnOnce() -> String,
    op: impl FnOnce() -> Result<PageOperation, String>,
    gone: impl FnOnce(),
) -> Result<PageOperation, String> {
    use PageOperation::{Applied, NoOwnerLock, Pending, ReadOnly, Stale, Superseded, Uncertain};
    let deleted = crate::git_settings::around(root, verb, || match op() {
        Ok(unchanged @ (Stale | ReadOnly | NoOwnerLock)) => Err(Ok(unchanged)),
        done => done.map_err(Err),
    })
    .or_else(|failed| failed);
    if matches!(deleted, Ok(Applied | Pending | Superseded | Uncertain)) {
        gone();
    }
    deleted
}

#[tine_interface::command]
pub(crate) async fn page_delete(
    session: u64,
    name: String,
    kind: tine_names::PageKind,
    expected_path: Option<String>,
    app: tauri::AppHandle,
    ctx: GraphContext<'_>,
) -> Result<PageOperation, String> {
    let slot = slot_for_context(&ctx)?;
    off_ui(move || {
        around_delete(
            &slot.root_key,
            || format!("Delete page \"{name}\""),
            || {
                with_host(&slot, |host| {
                    tine_ops::pages::delete_page_expected(
                        &slot.store,
                        host,
                        session,
                        &name,
                        kind,
                        expected_path.as_deref(),
                    )
                    .map_err(|error| error.to_string())
                })?
            },
            || {
                let path: Vec<&str> = expected_path.as_deref().into_iter().collect();
                crate::seen::page_gone(&app, &slot, Some(&name), &path);
            },
        )
    })
    .await
}

/// Delete exactly the page file `path`, loaded at `base_rev` (GH #978,
/// `pages::delete_page_file`): one of several files claiming one name. The
/// name survives in the other files, so only this path's seen record goes.
#[tine_interface::command]
pub(crate) async fn page_delete_file(
    session: u64,
    path: String,
    base_rev: String,
    app: tauri::AppHandle,
    ctx: GraphContext<'_>,
) -> Result<PageOperation, String> {
    let slot = slot_for_context(&ctx)?;
    off_ui(move || {
        around_delete(
            &slot.root_key,
            || format!("Delete file \"{path}\""),
            || {
                with_host(&slot, |host| {
                    tine_ops::pages::delete_page_file(&slot.store, host, session, &path, &base_rev)
                        .map_err(|error| error.to_string())
                })?
            },
            || crate::seen::page_gone(&app, &slot, None, &[path.as_str()]),
        )
    })
    .await
}

/// One `page_wait` entry (`protocol.ts` `PublishedNeed`).
#[derive(serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields = nullable))]
pub(crate) struct PublishedNeed {
    key: String,
    version: u64,
    witness: Option<String>,
}

#[cfg_attr(test, derive(ts_rs::TS), ts(untagged))]
pub(crate) enum PublishedWait {
    Published(Vec<PublishedRevision>),
    Refused {
        refused: Vec<String>,
    },
    #[cfg_attr(test, ts(type = "false"))]
    Unavailable,
}

impl Serialize for PublishedWait {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            // Preserve the key order of the JSON value returned by the command.
            Self::Published(revisions) => serde_json::json!(revisions).serialize(serializer),
            Self::Refused { refused } => {
                serde_json::json!({ "refused": refused }).serialize(serializer)
            }
            Self::Unavailable => serializer.serialize_bool(false),
        }
    }
}

/// The bound of each wait inside one `page_wait` (REVIEW-3b-P1 F1). The call
/// holds the slot's host read lock for up to two of them, plus the witness
/// parse and the driver's ask grace (`wait_published`), and a restore or a
/// retirement of this binding waits that long. The window asks again while
/// its barrier still waits.
const PAGE_WAIT_BOUND: Duration = Duration::from_secs(5);

/// For the window `session` (F1): witnessed own revisions once every need is published;
/// `{ refused: files }` on a terminal notice for needed keys, naming their current
/// files; false (a refusal naming none) when the session is no longer current or the host is down; null at
/// `bound_ms` (at most 5 s), never success there (S1). With `departure` (the
/// window is leaving this graph for another, tine#1041) the wait is
/// `wait_departure`: an answer of revisions then lists only the needs that
/// published, not the ones left to their exact drafts.
#[tine_interface::command]
pub(crate) async fn page_wait(
    session: u64,
    needs: Vec<PublishedNeed>,
    bound_ms: u64,
    departure: bool,
    ctx: GraphContext<'_>,
) -> Result<Option<PublishedWait>, String> {
    let needs: Vec<_> = needs
        .into_iter()
        .map(|need| (need.key, need.version, need.witness))
        .collect();
    let bound = Duration::from_millis(bound_ms).min(PAGE_WAIT_BOUND);
    hosted(ctx, move |host| {
        let (outcome, revisions, stuck) = if departure {
            host.wait_departure(session, &needs, bound)
        } else {
            host.wait_published(session, &needs, bound)
        };
        match outcome {
            PageOperation::Applied => Some(PublishedWait::Published(revisions)),
            // `wait_published` answers only Applied, Pending or Refused.
            PageOperation::Pending
            | PageOperation::Waiting
            | PageOperation::Stale
            | PageOperation::Uncertain
            | PageOperation::Superseded
            | PageOperation::ReadOnly
            | PageOperation::NoOwnerLock => None,
            PageOperation::Refused if stuck.is_empty() => Some(PublishedWait::Unavailable),
            PageOperation::Refused => Some(PublishedWait::Refused { refused: stuck }),
        }
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn page_save_now(
    session: u64,
    keys: Vec<String>,
    ctx: GraphContext<'_>,
) -> Result<(), String> {
    hosted(ctx, move |host| host.save_now(session, &keys)).await
}

/// One `page_owed` entry (`protocol.ts` `OwedPage`).
#[derive(serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct OwedPage {
    key: String,
    version: u64,
}

/// The window `session`'s publication debt; null when that session is not
/// current (F1).
#[tine_interface::command]
pub(crate) async fn page_owed(
    session: u64,
    paths: Option<Vec<String>>,
    ctx: GraphContext<'_>,
) -> Result<Option<Vec<OwedPage>>, String> {
    hosted(ctx, move |host| {
        let paths: Option<Vec<PageId>> = paths.map(|paths| {
            paths
                .iter()
                .map(|path| PageId::from(path.as_str()))
                .collect()
        });
        host.owed(session, paths.as_deref()).map(|owed| {
            owed.into_iter()
                .map(|(key, version)| OwedPage { key, version })
                .collect()
        })
    })
    .await
}

/// Bound for `page_unsaved`: longer than the window's 1500 ms query timeout (R7)
/// so the window degrades cleanly without outlasting the host's own bound.
const PAGE_UNSAVED_BOUND: Duration = Duration::from_millis(2500);

/// Pages the host holds whose text is not on disk yet (`Holding::reported`),
/// for window `session`; null when the session is not current or timed out.
#[tine_interface::command]
pub(crate) async fn page_unsaved(
    session: u64,
    ctx: GraphContext<'_>,
) -> Result<Option<Vec<UnsavedPage>>, String> {
    hosted(ctx, move |host| host.unsaved(session, PAGE_UNSAVED_BOUND)).await
}

#[tine_interface::command]
pub(crate) async fn page_drafts_retry(ctx: GraphContext<'_>) -> Result<(), String> {
    hosted(ctx, PageHost::drafts_retry).await?
}

/// Bench-only (`tine_base::bench_events`): the window's `unfreeze` at `t`
/// (its epoch ms). The window sends it only while `__TINE_BENCH_EVENTS__`
/// is set; any other event name is ignored.
#[tine_interface::command]
pub(crate) fn bench_event(ev: String, t: f64) {
    if ev == "unfreeze" {
        tine_base::bench_events::unfreeze(t);
    }
}

/// The window's answer to an `owner-flush-request`. Only the window bound to
/// this graph (and this binding) can answer it; it runs no owner verb
/// (CLI PROTOCOL §6: no Tauri command reaches the owner endpoint).
#[tine_interface::command]
pub(crate) fn owner_flush_answer(
    id: u64,
    saved: bool,
    binding_generation: u64,
    state: crate::state::GraphContext<'_>,
) -> Result<(), String> {
    let slot = crate::state::slot_for_context(&state)?;
    if let Some(window) = slot.window.get() {
        window.answer_flush(id, saved, binding_generation);
    }
    Ok(())
}

/// Answer the owner's one route question using the existing graph binding.
#[tine_interface::command]
pub(crate) fn owner_current_page_answer(
    id: u64,
    page: tine_owner::wire::CurrentPage,
    binding_generation: u64,
    state: crate::state::GraphContext<'_>,
) -> Result<(), String> {
    let slot = crate::state::slot_for_context(&state)?;
    if let Some(window) = slot.window.get() {
        window.answer_current_page(id, page, binding_generation);
    }
    Ok(())
}

#[cfg(test)]
mod wire_tests {
    use super::*;

    #[test]
    fn publication_replies_keep_their_json_forms() {
        let root = tempfile::tempdir().unwrap();
        let app = tempfile::tempdir().unwrap();
        let path = "pages/a.md";
        std::fs::create_dir(root.path().join("pages")).unwrap();
        std::fs::write(root.path().join(path), "- before\n").unwrap();
        let store = std::sync::Arc::new(
            tine_store::Store::open(root.path(), Default::default())
                .unwrap()
                .0,
        );
        let host = PageHost::start_for_tests(&store, app.path()).unwrap();
        let page = PageId::from(path);
        let binding = serde_json::to_value(host.window_reloaded()).unwrap();
        let session = binding["session"].as_u64().unwrap();
        let request = binding["nextId"].as_u64().unwrap();
        let opened = serde_json::to_value(host.open(session, request, &page).unwrap()).unwrap();
        let key = opened["key"].as_str().unwrap();
        let version = host.read(&page).unwrap().revision.unwrap().1;
        let mut dto = store.page(&page).unwrap().doc;
        dto.blocks[0].raw = "after".into();
        host.submit(
            session,
            request + 1,
            key,
            &dto,
            version,
            None,
            &[EditKind::ReplacePage],
        )
        .unwrap();
        let (operation, revisions, stuck) =
            host.wait_published(session, &[(key.into(), version + 1, None)], PAGE_WAIT_BOUND);
        assert_eq!(operation, PageOperation::Applied, "{stuck:?}");
        assert!(stuck.is_empty());
        let published = serde_json::json!([{
            "key": key,
            "path": path,
            "rev": "9e1c11ae4509e2a8",
            "version": version + 1,
        }])
        .to_string();
        for (reply, bytes) in [
            (None, "null"),
            (Some(PublishedWait::Unavailable), "false"),
            (Some(PublishedWait::Published(vec![])), "[]"),
            (
                Some(PublishedWait::Published(revisions)),
                published.as_str(),
            ),
            (
                Some(PublishedWait::Refused {
                    refused: vec!["pages/a.md".into()],
                }),
                r#"{"refused":["pages/a.md"]}"#,
            ),
        ] {
            assert_eq!(serde_json::to_string(&reply).unwrap(), bytes);
        }
        assert_eq!(
            serde_json::to_value(DiskToken::File(tine_store::FileRev::from_bytes(b"abc"))).unwrap(),
            serde_json::json!({"kind": "file", "rev": "e71fa2190541574b"})
        );
    }

    #[test]
    fn editable_page_input_accepts_omitted_fields() {
        let page: PageInput = serde_json::from_value(serde_json::json!({
            "name": "A", "kind": "page", "title": "A", "pre_block": null, "blocks": []
        }))
        .unwrap();
        let body = serde_json::to_value(page.0).unwrap();
        assert_eq!(body["format"], "md");
        assert_eq!(body["read_only"], false);
        assert_eq!(body["guide"], false);
        assert!(body.get("rev").unwrap().is_null());
        let request: OpenPage =
            serde_json::from_str(r#"{"id":1,"path":"pages/a.md","name":"A"}"#).unwrap();
        assert_eq!(request.proposal_day, None);
        let need: PublishedNeed =
            serde_json::from_str(r#"{"key":"pages/a.md","version":1}"#).unwrap();
        assert_eq!(need.witness, None);
    }
}

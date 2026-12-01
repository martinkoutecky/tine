//! Page verbs call the app's host operations. Helpers use the same parser-owned
//! property edit as Copy block ref; no client writes graph files.
use serde::Deserialize;
use serde_json::{json, Value};
use tine_core::block_regions::{self, Edit};
use tine_core::model::{Format, PageDto};
use tine_store::{EditKind, HostReadError, PageId, PageOperation};

use super::verbs::{graph_load_failed, rename_source, resolve_write_page, Named};
use super::write::{self, apply_refused, host_failed, refused, store_refused, Planned};
use crate::state::GraphSlot;
use tine_owner::handles::{block_at_mut, parse_handle, resolve_on};
use tine_owner::verbs::{check_uuid, parse, whole_graph};
use tine_owner::wire::{ok, ErrorBody};

#[derive(Deserialize)]
struct PageArgs {
    name: String,
    #[serde(default)]
    rev: Option<String>,
    #[serde(default)]
    yes: bool,
}

fn name_valid(name: &str) -> Result<(), ErrorBody> {
    if name.trim().is_empty() {
        Err(ErrorBody::new("bad-args", "page name is empty", false))
    } else {
        Ok(())
    }
}

pub(super) fn create_named_page(slot: &GraphSlot, args: &Value) -> Result<Value, ErrorBody> {
    let args: PageArgs = parse(args)?;
    name_valid(&args.name)?;
    // Created under the whole graph's turn, in which the name is resolved again:
    // of two spellings of one new page the second finds the first (`page-exists`).
    let (Named::New(id), Some(turn)) =
        write::creation_turn(slot, &mut whole_graph(slot)?, args.name.trim())?
    else {
        return Err(refused(
            "page-exists",
            None,
            "a page or alias already owns this name; nothing changed",
        ));
    };
    write::write_page_in_turn(
        slot,
        turn,
        &id,
        EditKind::CreatePage,
        args.rev.as_deref(),
        true,
        |doc, _, _, _| {
            Ok(Planned {
                doc: doc.clone(),
                changed: vec![],
            })
        },
    )
}

fn flush_window(slot: &GraphSlot, page: Option<&str>) -> Result<(), ErrorBody> {
    if let Some(window) = slot.window.get() {
        let result = match page {
            Some(name) => window.flush_page(name),
            None => window.flush_all(),
        };
        match result {
            super::window::Flushed::Saved => {}
            super::window::Flushed::Unsaved => {
                return Err(refused(
                    "unsaved",
                    None,
                    "the window has text it could not save; save or discard the remaining edits and try again",
                ))
            }
            super::window::Flushed::NoAnswer => {
                return Err(refused(
                    "page-busy",
                    None,
                    "the window did not save its typed text in time; check the pending edits and try again",
                ))
            }
        }
    }
    Ok(())
}

pub(super) fn delete_named_page(slot: &GraphSlot, args: &Value) -> Result<Value, ErrorBody> {
    let run = super::git_run::run_of(args)?;
    let args: PageArgs = parse(args)?;
    name_valid(&args.name)?;
    if !args.yes {
        return Err(refused(
            "confirmation",
            None,
            "page deletion needs --yes (or --force); nothing changed",
        ));
    }
    // A delete expects the bytes it read, like a write, and its name resolves
    // after the commands ahead of it have landed (GH #842).
    let _turn = write::graph_turn(slot)?;
    // Unlike a read's preferred claimant, a mutation must not choose among
    // twins (`verbs::write_claimant`, CLI-DUPNAME), including one on disk the
    // watcher has not published.
    let planned = super::verbs::plan_view(slot)?;
    let page = resolve_write_page(slot, &planned, &args.name)?;
    if run.is_some() {
        super::git_run::check_page(slot, &page)?;
    }
    let canonical = slot
        .store
        .page(&page)
        .map_err(|e| store_refused(e, &page))?
        .doc
        .name;
    flush_window(slot, Some(&canonical))?;
    let read = crate::page_commands::with_host(slot, |host| {
        host.flush_input(std::slice::from_ref(&page))
            .map_err(|r| apply_refused(r, &page))?;
        host.read(&page).map_err(|e| match e {
            HostReadError::Ended => tine_owner::endpoint::busy(),
            HostReadError::Store(e) => store_refused(e, &page),
        })
    })
    .map_err(host_failed)??;
    let bytes = read.bytes.ok_or_else(|| {
        store_refused(
            tine_store::StoreError::NotFound(tine_store::PageReadSource::Disk),
            &page,
        )
    })?;
    let parsed = slot
        .store
        .page_of(&page, &bytes)
        .map_err(|e| store_refused(e, &page))?;
    if parsed.read_only.is_some() || parsed.doc.read_only || parsed.doc.guide {
        return Err(refused(
            "read-only",
            Some(&page),
            "the page is read-only in Tine",
        ));
    }
    if let Some(rev) = args.rev {
        if String::from(parsed.rev.clone()) != rev {
            return Err(stale(
                json!({"admitted":false,"rev":String::from(parsed.rev)}),
            ));
        }
    }
    // Count linked page referrers and references to every deleted block id,
    // using the same removal counter as block delete and the app's notice.
    let graph = planned.latest(&slot.store).map_err(graph_load_failed)?;
    let page_refs = graph
        .backlinks(&parsed.doc.name)
        .map_err(|e| refused("store", Some(&page), format!("{e:?}")))?
        .iter()
        .map(|group| group.blocks.len())
        .sum::<usize>();
    fn raws<'a>(
        blocks: &'a [tine_core::model::BlockDto],
        org: bool,
        out: &mut Vec<(&'a str, bool)>,
    ) {
        for block in blocks {
            out.push((&block.raw, org));
            raws(&block.children, org, out);
        }
    }
    let mut removed = Vec::new();
    raws(
        &parsed.doc.blocks,
        parsed.doc.format == Format::Org,
        &mut removed,
    );
    let broken = page_refs
        + tine_core::page_properties::refs_broken_by_removing(&graph.block_ref_counts(), &removed);
    let result =
        crate::page_commands::with_host(slot, |host| host.delete(None, &page, Some(&bytes)))
            .map_err(host_failed)?;
    host_deleted(result, &page)?;
    if let Some(window) = slot.window.get() {
        window.removed(page.as_str(), &parsed.doc.name, parsed.doc.kind);
    }
    let mut reply = ok(
        "page-deleted",
        json!({"page":page.as_str(),"name":parsed.doc.name,"broken_refs":broken}),
    );
    write::commit_if_in_run(slot, &page, Some(&bytes), None, &mut reply);
    Ok(reply)
}

/// The page changed since the caller read it; nothing was deleted.
fn stale(detail: Value) -> ErrorBody {
    let mut body = ErrorBody::new("stale", "the page changed; read it again", false);
    body.detail = Some(detail);
    body
}

/// The host's answer to a page deletion as this command's: `Ok` once applied.
pub(super) fn host_deleted(result: PageOperation, page: &PageId) -> Result<(), ErrorBody> {
    match result {
        PageOperation::Applied => Ok(()),
        PageOperation::Waiting => Err(refused(
            "page-busy",
            Some(page),
            "the page is busy; nothing changed",
        )),
        PageOperation::Refused => Err(refused(
            "host",
            Some(page),
            "the host refused the deletion; nothing changed",
        )),
        PageOperation::Stale => Err(stale(json!({"admitted": false, "page": page.as_str()}))),
        PageOperation::Pending => Err(apply_refused(
            tine_store::ApplyRefusal::Unwritten(page.clone()),
            page,
        )),
        PageOperation::Superseded => Err(apply_refused(
            tine_store::ApplyRefusal::Superseded(page.clone()),
            page,
        )),
        PageOperation::Uncertain => Err(apply_refused(tine_store::ApplyRefusal::Uncertain, page)),
    }
}

#[derive(Deserialize)]
struct RenameArgs {
    old: String,
    new: String,
    #[serde(default)]
    rev: Option<String>,
    #[serde(default)]
    run: Option<String>,
}

pub(super) fn rename_named_page(slot: &GraphSlot, args: &Value) -> Result<Value, ErrorBody> {
    let args: RenameArgs = parse(args)?;
    name_valid(&args.old)?;
    name_valid(&args.new)?;
    // The app operation is graph-wide, including config and namespace moves.
    // Single-page run commits / revision guards cannot cover that operation.
    if args.rev.is_some() || args.run.as_ref().is_some_and(|s| !s.is_empty()) {
        return Err(refused(
            "rename-options",
            None,
            "page rename does not support --rev or --run; nothing was renamed",
        ));
    }
    // It rewrites referrers too, so no command writes the graph meanwhile, and
    // its name resolves after the commands ahead of it have landed (GH #842).
    let _turn = write::graph_turn(slot)?;
    let page = rename_source(slot, &*super::verbs::plan_view(slot)?, &args.old)?;
    flush_window(slot, None)?;
    let parsed = page
        .as_ref()
        .map(|page| slot.store.page(page).map_err(|e| store_refused(e, page)))
        .transpose()?;
    // The planner is asked about the name the user typed, as every request
    // check (O0, O2) is: a journal's display title can be yearless (`10-26`)
    // and no longer reads as the day the user named. The page's own name is
    // what the window and the reply show.
    let typed = args.old.trim();
    let old = parsed
        .as_ref()
        .map_or_else(|| typed.to_owned(), |parsed| parsed.doc.name.clone());
    let kind = parsed
        .as_ref()
        .map_or(tine_core::model::PageKind::Page, |parsed| parsed.doc.kind);
    let new = args.new.trim();
    let path = page.as_ref().map(PageId::as_str);
    let notify = |report: &tine_graph_features::pages::RenameReport| {
        if let Some(window) = slot.window.get() {
            window.renamed(&old, new, path, kind, report);
        }
    };
    let report = crate::page_commands::with_host(slot, |host| {
        tine_graph_features::pages::rename_or_merge_page(
            &slot.store,
            host,
            typed,
            new,
            path,
            None,
            &[],
        )
    })
    .map_err(host_failed)?
    .map_err(|e| {
        let mut body = ErrorBody::new("uncertain", e.to_string(), false);
        if let Some(report) = tine_graph_features::pages::RenameReport::applied_before_error(&e) {
            notify(report);
            body.detail = Some(json!({"admitted":true,"page":path,"report":report}));
        } else if let Some(blocked) = tine_graph_features::pages::RenameBlocked::of(&e) {
            // The planner's refusal, before any write (O4, O5): no dialog
            // here, so a held destination is refused, never merged.
            return rename_refused(blocked, page.as_ref());
        } else if let Some(blocked) = tine_graph_features::pages::RewriteBlocked::of(&e) {
            return refused(
                "rename-refused",
                page.as_ref(),
                format!("{blocked}; nothing was renamed or merged"),
            );
        } else if let Some(check) =
            tine_store::io_error::CheckRefused::of(&e)
                .cloned()
                .or_else(|| {
                    tine_store::io_error::MergeRefused::of(&e)
                        .and_then(|merge| merge.check_refused())
                })
        {
            // The model's check of a file the rename would write (P2, P3),
            // before renaming: `rename-refused`, with its message. Pending
            // edits may already have been saved by the preparation flush.
            let mut body = refused("rename-refused", page.as_ref(), check.to_string());
            let detail = body.detail.as_mut().expect("refused carries detail");
            detail["guarantee"] = json!(check.guarantee);
            detail["file"] = json!(check.file);
            return body;
        } else if let Some(merge) = tine_store::io_error::MergeRefused::of(&e) {
            let mut body = refused("rename-refused", page.as_ref(), merge.to_string());
            body.detail.as_mut().expect("refused carries detail")["file"] = json!(merge.file);
            return body;
        } else {
            // Any I/O kind can also follow admission or incomplete rollback.
            body.detail = Some(json!({"admitted":null,"page":path}));
        }
        body
    })?;
    notify(&report);
    Ok(ok(
        "page-renamed",
        json!({"old":old,"name":new,"report":report}),
    ))
}

/// A rename the planner refused before writing, as a `refused` reply
/// (`admitted: false`). A destination another page holds (a file, or an
/// alias another page declares) is `page-exists`; every other model refusal
/// (no such page, a day, the page's own namespace, conflict markers) is
/// `rename-refused`, with the model's message.
fn rename_refused(
    blocked: &tine_graph_features::pages::RenameBlocked,
    page: Option<&PageId>,
) -> ErrorBody {
    use tine_graph_features::pages::RenameBlocked as B;
    let (reason, message) = match blocked {
        B::Taken { .. } => ("page-exists", blocked.to_string()),
        B::FileTaken { .. } | B::AliasHeld { .. } | B::Capture { .. } | B::Contested { .. } => {
            ("page-exists", blocked.to_string())
        }
        B::OwnChild { .. } | B::NotAPage { .. } | B::Day { .. } | B::ConflictMarkers { .. } => {
            ("rename-refused", blocked.to_string())
        }
    };
    refused(reason, page, format!("{message}; nothing was renamed"))
}

#[derive(Deserialize)]
struct RefArgs {
    handle: String,
    #[serde(default)]
    rev: Option<String>,
}

pub(super) fn block_reference(
    slot: &GraphSlot,
    args: &Value,
    embed: bool,
) -> Result<Value, ErrorBody> {
    let args: RefArgs = parse(args)?;
    let handle = parse_handle(&args.handle)?;
    let page = write::handle_page(slot, &handle)?;
    let mut uuid = String::new();
    let mut reply = write::write_page(
        slot,
        &page,
        EditKind::SaveBlock,
        args.rev.as_deref(),
        |doc, page| {
            let path = resolve_on(doc, page, &handle, &args.handle, args.rev.is_some())?;
            let mut next: PageDto = doc.clone();
            let block = block_at_mut(&mut next.blocks, &path).expect("resolved block");
            let org = doc.format == Format::Org;
            let existing = block_regions::parse(&block.raw, org)
                .id
                .map(|id| id.value.trim().to_lowercase());
            uuid = existing
                .clone()
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            check_uuid(&uuid)?;
            let owners = whole_graph(slot)?.block_pages(&uuid);
            if owners.len() > 1 {
                return Err(ErrorBody::new(
                    "ambiguous",
                    "several pages claim this block id",
                    false,
                ));
            }
            if existing.is_none() {
                block.raw = block_regions::edit(
                    &block.raw,
                    org,
                    Edit::Property {
                        key: "id".into(),
                        value: Some(uuid.clone()),
                        exact: false,
                    },
                )
                .map_err(|e| refused("kernel", Some(page), e))?;
            } else {
                resolve_on(doc, page, &parse_handle(&uuid)?, &uuid, true)?;
            }
            Ok(Planned {
                doc: next,
                changed: vec![path],
            })
        },
    )?;
    reply["kind"] = json!(if embed { "embed" } else { "ref" });
    reply["uuid"] = json!(uuid);
    reply["text"] = json!(if embed {
        format!("{{{{embed (({uuid}))}}}}")
    } else {
        format!("(({uuid}))")
    });
    Ok(reply)
}

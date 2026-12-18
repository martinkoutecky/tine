//! Early answers for an empty today's daily template (BqbeQ): the configured
//! template without waiting for the graph-wide parse when the graph's files
//! settle it.
use super::{GraphSlot, WholeGraph};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tine_core::model::TemplateDto;
use tine_ops::templates::{named_template_from_files, view_templates, NamedTemplate};

/// Names only, in discovery order. Same fallible graph load as the full listing.
#[tine_interface::command]
pub(crate) async fn list_template_names(
    state: super::GraphContext<'_>,
) -> Result<Vec<String>, String> {
    super::off_ui_graph_read(&state, |_, view| Ok(view.template_names())).await
}

/// All insertion DTOs, or the first template with the exact given name.
#[tine_interface::command]
pub(crate) async fn list_templates<R: tauri::Runtime>(
    name: Option<String>,
    state: super::GraphContext<'_, R>,
) -> Result<Vec<TemplateDto>, String> {
    let Some(name) = name else {
        return super::off_ui_graph_read(&state, |_, view| Ok(view_templates(&view, None))).await;
    };
    named_template(super::slot_for_context(&state)?, name).await
}

/// Whether this binding's launch warm already holds a graph view (a served
/// launch checkpoint or the loaded graph; `graph::warm_cache_async` sets it
/// once `whole_graph` returned). The early file answers stand down then: the
/// view answers at once. Before it flips, the named-template race below still
/// lets an arriving view stop the file lookup.
fn view_at_hand(slot: &GraphSlot) -> bool {
    slot.warm_done.load(Ordering::Acquire)
}

/// The template graph-wide discovery picks for `name` (at most one). The file
/// lookup and the graph wait run side by side on the blocking pool and the
/// first usable answer wins: a graph view (already loaded, or a served launch
/// checkpoint) answers at once and stops the file lookup between files; a
/// settled file answer returns without the graph, whose wait then ends with
/// the load. With a view already at hand only the graph answers. Cost: see
/// `named_template_from_files`.
pub(super) async fn named_template(
    slot: Arc<GraphSlot>,
    name: String,
) -> Result<Vec<TemplateDto>, String> {
    enum First {
        Graph(Result<WholeGraph, tine_store::LoadError>),
        Files(std::io::Result<NamedTemplate>),
    }
    let files = !view_at_hand(&slot);
    let arrived = Arc::new(AtomicBool::new(false));
    let (send, answers) = std::sync::mpsc::channel();
    {
        let (slot, arrived, send) = (Arc::clone(&slot), Arc::clone(&arrived), send.clone());
        tauri::async_runtime::spawn_blocking(move || {
            let view = slot.store.whole_graph();
            arrived.store(true, Ordering::Release);
            let _ = send.send(First::Graph(view));
        });
    }
    if files {
        let wanted = name.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let stop = || arrived.load(Ordering::Acquire);
            let _ = send.send(First::Files(named_template_from_files(
                &slot.store,
                &wanted,
                stop,
            )));
        });
    }
    tauri::async_runtime::spawn_blocking(move || loop {
        match answers.recv() {
            Ok(First::Graph(view)) => {
                let view = view.map_err(|e| format!("graph load failed: {e:?}"))?;
                return Ok(view_templates(&view, Some(&name)));
            }
            Ok(First::Files(Ok(NamedTemplate::Settled(found)))) => {
                return Ok(found.into_iter().collect())
            }
            // Unsettled, or a read error (a closed store also ends the graph
            // wait): the graph answers.
            Ok(First::Files(_)) => continue,
            Err(_) => return Err("template lookup ended without an answer".to_owned()),
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

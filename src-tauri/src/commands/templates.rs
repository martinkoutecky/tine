//! Early answers for an empty today's daily template (BqbeQ): the configured
//! template and the absent day's file id, without waiting for the graph-wide
//! parse when the graph's files settle them. The template's graph lookup
//! answers after the launch diff, never from the launch checkpoint.
use super::{GraphSlot, PageKind, ResolvedWire, StoreError, WholeGraph};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tine_core::model::TemplateDto;
use tine_graph_features::templates::{named_template_from_files, view_templates, NamedTemplate};

/// Names only, in discovery order. Same fallible graph load as the full listing.
#[tauri::command]
pub(crate) async fn list_template_names(
    state: super::GraphContext<'_>,
) -> Result<Vec<String>, String> {
    super::off_ui_graph_read(&state, |view| Ok(view.template_names())).await
}

/// All insertion DTOs, or the first template with the exact given name.
#[tauri::command]
pub(crate) async fn list_templates(
    name: Option<String>,
    state: super::GraphContext<'_>,
) -> Result<Vec<TemplateDto>, String> {
    let Some(name) = name else {
        return super::off_ui_graph_read(&state, |view| Ok(view_templates(&view, None))).await;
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

/// A journal day no file claims is absent at its configured id
/// (`absent_journal_id`); `None` leaves the answer to the graph.
pub(super) fn early_absent_journal(
    slot: &GraphSlot,
    name: &str,
    kind: PageKind,
) -> Option<Result<ResolvedWire, String>> {
    if kind != PageKind::Journal || view_at_hand(slot) {
        return None;
    }
    match tine_graph_features::journals::absent_journal_id(&slot.store, name) {
        Ok(Some(id)) => Some(Ok(ResolvedWire::Absent { id: id.to_string() })),
        Err(StoreError::Closed) => Some(Err("graph load failed: Closed".to_owned())),
        // Claimed, not a day, or a read error: the graph-wide answer decides.
        Ok(None) | Err(_) => None,
    }
}

/// The template graph-wide discovery picks for `name` (at most one). The file
/// lookup and the graph wait run side by side on the blocking pool and the
/// first usable answer wins: the graph view, taken after the launch diff and
/// never from the launch checkpoint, stops the file lookup between files; a
/// settled file answer returns without the graph, whose wait then ends with
/// the load. With a view already at hand only the graph answers, still after
/// the launch diff. Cost: see `named_template_from_files`.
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
            let view = slot.store.whole_graph_reconciled();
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

#[cfg(test)]
mod tests {
    use super::*;

    /// BqbeQ: the early absent-day answer runs only until the launch warm
    /// holds a view (a served launch checkpoint answers at once).
    #[test]
    fn the_early_absent_day_answer_stands_down_once_a_view_is_at_hand() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for area in ["pages", "journals", "logseq"] {
            std::fs::create_dir_all(root.join(area)).unwrap();
        }
        std::fs::write(root.join("pages/A.md"), "- a\n").unwrap();
        std::fs::write(root.join(".tine-test-pause-load"), "").unwrap();
        let store = tine_store::Store::open(root, Default::default()).unwrap().0;
        let slot = GraphSlot::new(store, root.to_path_buf());
        let today = tine_config::date::JournalDate::today().title();
        assert!(matches!(
            early_absent_journal(&slot, &today, PageKind::Journal),
            Some(Ok(ResolvedWire::Absent { .. }))
        ));
        assert!(early_absent_journal(&slot, "A", PageKind::Page).is_none());
        slot.warm_done.store(true, Ordering::Release);
        assert!(
            early_absent_journal(&slot, &today, PageKind::Journal).is_none(),
            "with a view at hand the graph answers"
        );
        std::fs::remove_file(root.join(".tine-test-pause-load")).unwrap();
        slot.store.close();
    }

    /// The daily template's lookup, asked right after a warm launch whose
    /// warm already holds the served checkpoint, answers with the templates
    /// as their files are now: a body edited while Tine was closed, and a
    /// template created then.
    #[test]
    fn a_template_lookup_right_after_launch_sees_templates_changed_while_closed() {
        use tine_store::{CheckpointWrite, OpenOptions, Store, WatchMode};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("graph");
        for area in ["pages", "journals", "logseq"] {
            std::fs::create_dir_all(root.join(area)).unwrap();
        }
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        let template = root.join("pages/zqx-tpl.md");
        std::fs::write(&template, "- zqxtpl\n  template:: zqxtpl\n\t- OLD body\n").unwrap();
        let checkpoint = dir.path().join("launch.bin");
        let options = || OpenOptions {
            watch: WatchMode::Poll,
            launch_checkpoint: Some(checkpoint.clone()),
            ..Default::default()
        };
        let store = Store::open(&root, options()).unwrap().0;
        store.whole_graph_reconciled().unwrap();
        assert!(matches!(
            store.write_checkpoint_now(),
            Some(CheckpointWrite::Written { .. })
        ));
        store.close();
        drop(store);
        let saved = std::fs::read(&checkpoint).unwrap();
        std::fs::write(
            &template,
            "- zqxtpl\n  template:: zqxtpl\n\t- NEW body text\n",
        )
        .unwrap();
        std::fs::write(
            root.join("pages/zqx-tpl2.md"),
            "- zqxtpl2\n  template:: zqxtpl2\n\t- second template\n",
        )
        .unwrap();
        let hold = root.join(".tine-test-pause-launch-diff");
        let lookup = |name: &str| -> String {
            std::fs::write(&checkpoint, &saved).unwrap();
            std::fs::write(&hold, "").unwrap();
            let store = Store::open(&root, options()).unwrap().0;
            let view = store.whole_graph().unwrap();
            assert!(matches!(store.is_graph_ready(), Ok(false)), "served");
            let served = serde_json::to_string(&view_templates(&view, None)).unwrap();
            assert!(served.contains("OLD body"), "{served}");
            drop(view);
            let slot = Arc::new(GraphSlot::new(store, root.clone()));
            // As the launch warm does once its view returned: the file
            // lookup stands down and only the graph answers.
            slot.warm_done.store(true, Ordering::Release);
            let release = {
                let hold = hold.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    std::fs::remove_file(hold).unwrap();
                })
            };
            let found =
                tauri::async_runtime::block_on(named_template(Arc::clone(&slot), name.to_owned()))
                    .unwrap();
            release.join().unwrap();
            slot.store.close();
            serde_json::to_string(&found).unwrap()
        };
        let edited = lookup("zqxtpl");
        assert!(
            edited.contains("NEW body text") && !edited.contains("OLD body"),
            "{edited}"
        );
        let created = lookup("zqxtpl2");
        assert!(created.contains("second template"), "{created}");
    }
}

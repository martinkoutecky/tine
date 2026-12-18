//! The template listing commands.
use super::{GraphSlot, Publication};
use tine_core::model::TemplateDto;
use tine_ops::templates::view_templates;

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
    let slot = super::slot_for_context(&state)?;
    crate::state::off_ui(move || templates(&slot, name.as_deref())).await
}

/// All templates as served, or the one named as on disk: a named template is
/// the daily template, written once into an empty today, so it is read after
/// the launch diff, never from the launch checkpoint (C2747; Logseq waits for
/// its load too).
fn templates(slot: &GraphSlot, name: Option<&str>) -> Result<Vec<TemplateDto>, String> {
    let at = match name {
        Some(_) => Publication::Ready,
        None => Publication::Served,
    };
    Ok(view_templates(&super::graph_view(slot, at)?, name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// The daily template's lookup, asked right after a warm launch whose
    /// served checkpoint still holds the old templates, answers with the
    /// templates as their files are now: a body edited while Tine was closed,
    /// and a template created then (restored from 551b58d1e, C2747).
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
            let release = {
                let hold = hold.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    std::fs::remove_file(hold).unwrap();
                })
            };
            let found = templates(&slot, Some(name)).unwrap();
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

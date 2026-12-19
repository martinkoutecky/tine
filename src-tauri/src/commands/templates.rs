//! Template listing commands: the picker (`None`) reads the served view, while
//! a named lookup (`Some(name)`, used for the daily journal template and
//! Settings "Edit") waits for `Publication::Ready` so disk wins over a stale
//! launch checkpoint.
use super::{GraphSlot, Publication};
use std::sync::Arc;
use tine_core::model::TemplateDto;
use tine_ops::templates::view_templates;

/// Names only, in discovery order. Same fallible graph load as the full listing.
#[tine_interface::command]
pub(crate) async fn list_template_names(
    state: super::GraphContext<'_>,
) -> Result<Vec<String>, String> {
    super::off_ui_graph_read(&state, |_, view| Ok(view.template_names())).await
}

/// All insertion DTOs (`Publication::Served`), or the first template with the
/// exact given name (`Publication::Ready`).
#[tine_interface::command]
pub(crate) async fn list_templates<R: tauri::Runtime>(
    name: Option<String>,
    state: super::GraphContext<'_, R>,
) -> Result<Vec<TemplateDto>, String> {
    templates(super::slot_for_context(&state)?, name).await
}

pub(super) async fn templates(
    slot: Arc<GraphSlot>,
    name: Option<String>,
) -> Result<Vec<TemplateDto>, String> {
    let at = if name.is_some() {
        Publication::Ready
    } else {
        Publication::Served
    };
    super::off_ui_slot_read(slot, at, move |_, view| {
        Ok(view_templates(&view, name.as_deref()))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::time::Duration;
    use tine_store::{CheckpointWrite, OpenOptions, Store, WatchMode};

    fn make_graph(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("graph");
        for sub in ["pages", "journals", "logseq"] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
        }
        std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
        for (rel, text) in files {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir
    }

    fn slot_for(root: &Path, checkpoint: Option<std::path::PathBuf>) -> Arc<GraphSlot> {
        let opts = OpenOptions {
            watch: WatchMode::Poll,
            launch_checkpoint: checkpoint,
            ..Default::default()
        };
        let (store, _, _) = Store::open(root, opts).unwrap();
        Arc::new(GraphSlot::new(store, root.to_path_buf()))
    }

    #[test]
    fn warm_named_template_waits_for_ready_so_disk_wins_over_checkpoint() {
        tauri::async_runtime::block_on(async {
            let dir = make_graph(&[(
                "pages/Templates.md",
                "- Daily\n  template:: Daily\n  template-including-parent:: false\n  - OLD body\n",
            )]);
            let root = dir.path().join("graph");
            let ckpt = dir.path().join("launch.bin");
            {
                let slot = slot_for(&root, Some(ckpt.clone()));
                slot.store.whole_graph_reconciled().unwrap();
                assert!(matches!(
                    slot.store.write_checkpoint_now(),
                    Some(CheckpointWrite::Written { .. })
                ));
                slot.store.close();
            }
            std::thread::sleep(Duration::from_millis(20));
            std::fs::write(
                root.join("pages/Templates.md"),
                "- Daily\n  template:: Daily\n  template-including-parent:: false\n  - NEW body text\n- Added\n  template:: Added\n  template-including-parent:: false\n  - second template\n",
            )
            .unwrap();
            let hold = root.join(".tine-test-pause-launch-diff");
            std::fs::write(&hold, "").unwrap();

            let slot = slot_for(&root, Some(ckpt));
            // Checkpoint is served immediately while launch diff is still held.
            let served = templates(Arc::clone(&slot), None).await.unwrap();
            assert!(matches!(slot.store.is_graph_ready(), Ok(false)));
            assert_eq!(served.len(), 1);
            assert_eq!(served[0].blocks[0].raw, "OLD body");

            let mut edited = Box::pin(templates(Arc::clone(&slot), Some("Daily".into())));
            let mut added = Box::pin(templates(Arc::clone(&slot), Some("Added".into())));
            assert!(
                tokio::time::timeout(Duration::from_millis(120), &mut edited)
                    .await
                    .is_err(),
                "named template must wait for Ready instead of returning stale checkpoint"
            );
            assert!(
                tokio::time::timeout(Duration::from_millis(20), &mut added)
                    .await
                    .is_err(),
                "added template must wait for Ready instead of returning empty from checkpoint"
            );

            std::fs::remove_file(&hold).unwrap();
            let edited = edited.await.unwrap();
            let added = added.await.unwrap();
            assert_eq!(edited.len(), 1);
            assert_eq!(edited[0].blocks[0].raw, "NEW body text");
            assert_eq!(added.len(), 1);
            assert_eq!(added[0].blocks[0].raw, "second template");
            slot.store.close();
        });
    }

    #[test]
    fn cold_named_template_waits_for_ready_excludes_stray_and_closed_store_errors() {
        tauri::async_runtime::block_on(async {
            let dir = make_graph(&[
                (
                    "pages/Daily.md",
                    "- Daily\n  template:: Daily\n  template-including-parent:: false\n  - disk body\n",
                ),
                ("journals/2026_01_02.md", "- canonical\n"),
                (
                    "pages/2026_01_02.md",
                    "- stray\n  template:: StrayOnly\n",
                ),
            ]);
            let root = dir.path().join("graph");
            let hold = root.join(".tine-test-pause-load");
            std::fs::write(&hold, "").unwrap();

            let slot = slot_for(&root, None);
            assert!(matches!(slot.store.is_graph_ready(), Ok(false)));

            let mut pending = Box::pin(templates(Arc::clone(&slot), Some("Daily".into())));
            assert!(
                tokio::time::timeout(Duration::from_millis(120), &mut pending)
                    .await
                    .is_err(),
                "cold named template must wait for Ready rather than scan files"
            );
            assert!(matches!(slot.store.is_graph_ready(), Ok(false)));

            std::fs::remove_file(&hold).unwrap();
            let found = pending.await.unwrap();
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].blocks[0].raw, "disk body");

            let stray = templates(Arc::clone(&slot), Some("StrayOnly".into()))
                .await
                .unwrap();
            assert!(stray.is_empty(), "duplicate-day stray must be excluded");

            slot.store.close();
            assert!(
                templates(Arc::clone(&slot), Some("Daily".into()))
                    .await
                    .is_err(),
                "closed store must return Err"
            );
        });
    }
}

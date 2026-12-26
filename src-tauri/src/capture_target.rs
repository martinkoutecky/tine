//! Where a native capture (Android photo or voice memo) lands (og H1b).
//!
//! The cache file handed back by the native recorder or camera is the capture's
//! only copy, and the user cannot reach it. A capture started in graph A that
//! finishes after the window switched to graph B must therefore be kept, and
//! kept in A: the frontend names the graph the capture was STARTED in, and it is
//! written there through the ordinary audited asset transaction, never into B.
//! This is the asset counterpart of og-T's `keepAtSwitch`, which wrote a draft
//! for an explicit root after the binding moved (the deleted v1 draft store;
//! drafts are now the page host's).
//!
//! The caller is still a live bound window (`slot_for_context` in the command).
//! Resolution, cheapest first: the graph of that key among those that are open (this
//! window's first), by the key each was opened with, so that its settings are not
//! needed; otherwise the graph that the register says a thing under that name is of
//! ([`GraphKey::whose`]), opened for this one write and closed again.
//!
//! Refusal: a key that is no known graph on this device. Threat scenario
//! (in scope, AGENTS.md storage trust boundary): plugins or web content running
//! in the WebView naming an arbitrary directory as a write target. The recorded
//! graph came from `graphMeta().key`, which is always a graph this device has
//! opened, so an honest capture never meets the refusal.
//!
//! Unit cost: no persisted record beyond the asset file itself (one file per
//! capture, as before). The rare cross-graph case adds one store open of the
//! target graph, O(page directory listing), with its parse worker closed after
//! the write.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tine_owner::register::{Folder, GraphKey};
use tine_store::{OpenOptions, Store, WatchMode};

use crate::state::{AppState, GraphSlot};

pub(crate) enum CaptureTarget {
    Bound(Arc<GraphSlot>),
    Opened(Store),
}

impl CaptureTarget {
    pub(crate) fn store(&self) -> &Store {
        match self {
            Self::Bound(slot) => &slot.store,
            Self::Opened(store) => store,
        }
    }

    pub(crate) fn asset_error(&self, error: std::io::Error) -> String {
        tine_ops::assets::error_for_user(self.store(), error)
    }
}

impl Drop for CaptureTarget {
    fn drop(&mut self) {
        if let Self::Opened(store) = self {
            store.close();
        }
    }
}

/// The command's entry, for a caller that holds `graph_load`. `graph` is the key of the
/// graph the capture belongs to; `None` is the window's own graph.
pub(crate) fn pick(
    window_slot: Arc<GraphSlot>,
    graph: Option<String>,
    app: &tauri::AppHandle,
    state: &AppState,
) -> Result<CaptureTarget, String> {
    let Some(key) = graph else {
        return Ok(CaptureTarget::Bound(window_slot));
    };
    let bound = state.graphs.read().unwrap().entries();
    let mut open = vec![window_slot];
    open.extend(bound.into_iter().map(|(_, slot)| slot));
    resolve(&open, &key, || crate::settings::read_register(app))
}

/// The folder of the graph that a thing kept under the name `key` belongs to, and that
/// graph if it is one of the `open` ones: by the key it was opened with, or else by what the
/// device `settings` say, which are read only then.
pub(crate) fn whose(
    open: &[Arc<GraphSlot>],
    key: &str,
    settings: impl Fn() -> Result<serde_json::Value, String>,
) -> Result<(PathBuf, Option<Arc<GraphSlot>>), String> {
    if let Some(slot) = open.iter().find(|slot| slot.key.as_str() == key) {
        return Ok((slot.root_key.clone(), Some(slot.clone())));
    }
    let settings = settings()?;
    // Another graph can be in its folder by now.
    let is_there = |at: &Path| Folder::read(at).graph(&settings).0;
    let known = GraphKey::whose(&settings, &[], |known| known.as_str() == key)
        .map(|(_, graph)| graph)
        .filter(|graph| !graph.is_given_up(&settings))
        .filter(|graph| graph.place().map(is_there) == Some(graph.key()));
    // Scenario: plugin/web content naming an arbitrary directory (module doc).
    let known = known.ok_or_else(|| format!("capture target {key} is not a known graph"))?;
    let root = crate::state::canonical_graph_root(&known.called())?;
    // Opened under another key, while the settings could not be read.
    let slot = open.iter().find(|slot| slot.root_key == root).cloned();
    Ok((root, slot))
}

/// [`whose`], open for one write.
pub(crate) fn resolve(
    open: &[Arc<GraphSlot>],
    key: &str,
    settings: impl Fn() -> Result<serde_json::Value, String>,
) -> Result<CaptureTarget, String> {
    let (root, slot) = whose(open, key, &settings)?;
    if let Some(slot) = slot {
        return Ok(CaptureTarget::Bound(slot));
    }
    let settings = settings()?;
    let (graph, _) = Folder::read(&root).graph(&settings);
    let (store, _, _) = Store::open(
        &root,
        OpenOptions {
            approved_external_assets: crate::settings::approved_external_assets_in(
                &settings, &graph,
            ),
            watch: WatchMode::Poll,
            launch_checkpoint: None,
        },
    )
    .map_err(|error| error.to_string())?;
    Ok(CaptureTarget::Opened(store))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn graph(dir: &Path, name: &str) -> PathBuf {
        let root = dir.join(name);
        for area in ["pages", "journals", "assets"] {
            fs::create_dir_all(root.join(area)).unwrap();
        }
        fs::canonicalize(root).unwrap()
    }

    fn slot(root: &Path) -> Arc<GraphSlot> {
        let store = Store::open(root, OpenOptions::default()).unwrap().0;
        Arc::new(GraphSlot::new(store, root.to_path_buf()))
    }

    fn write(target: &CaptureTarget, name: &str) -> String {
        tine_ops::assets::import_asset_file(
            target.store(),
            name,
            tine_engine::Content::Bytes(b"memo".to_vec()),
        )
        .unwrap()
    }

    /// Device settings that know the graphs in `roots`, and nobody else.
    fn known(roots: &[&Path]) -> serde_json::Value {
        let mut settings = serde_json::json!({});
        for root in roots {
            let folder = Folder::read(root);
            crate::settings::arrive(&mut settings, &folder, &folder);
        }
        settings
    }

    fn key(root: &Path) -> String {
        crate::state::first_key(root).as_str().to_owned()
    }

    #[test]
    fn a_capture_finished_after_a_switch_lands_in_the_graph_it_started_in() {
        let dir = tempfile::tempdir().unwrap();
        let (started, current) = (graph(dir.path(), "A"), graph(dir.path(), "B"));
        let settings = known(&[&started, &current]);
        let target = resolve(&[slot(&current)], &key(&started), || Ok(settings.clone())).unwrap();
        assert!(matches!(target, CaptureTarget::Opened(_)));
        let stored = write(&target, "memo.m4a");
        drop(target);
        assert_eq!(
            fs::read(started.join("assets").join(&stored)).unwrap(),
            b"memo"
        );
        assert_eq!(fs::read_dir(current.join("assets")).unwrap().count(), 0);
    }

    /// The graph of the window, or of another one, whatever its settings say: they cannot
    /// be read, or have no entry for it. Its key can be the path of another folder.
    #[test]
    fn an_open_graph_is_found_by_the_key_it_was_opened_with_and_without_its_settings() {
        let dir = tempfile::tempdir().unwrap();
        let (old, now, other) = (
            graph(dir.path(), "A"),
            graph(dir.path(), "moved"),
            graph(dir.path(), "B"),
        );
        // Moved from A to `moved`; another graph is at A now, and is open too.
        let mut settings = known(&[&old]);
        crate::settings::arrive(&mut settings, &Folder::read(&old), &Folder::read(&now));
        let (moved, _) = Folder::read(&now).graph(&settings);
        assert_eq!(moved.as_str(), key(&old));
        let store = |root: &Path| Store::open(root, OpenOptions::default()).unwrap().0;
        let own = Arc::new(GraphSlot::of(store(&now), now.clone(), moved));
        let (at_a, _) = Folder::read(&old).graph(&settings);
        let at_a = Arc::new(GraphSlot::of(store(&old), old.clone(), at_a));
        for open in [
            vec![own.clone(), at_a.clone()],
            vec![slot(&other), at_a, own.clone()],
        ] {
            let target = resolve(&open, &key(&old), || panic!("no settings are needed"));
            assert!(matches!(&target, Ok(CaptureTarget::Bound(s)) if Arc::ptr_eq(s, &own)));
        }
    }

    /// Opened while the settings could not be read, a moved graph went by its path. What
    /// was started then is that graph's, and no other's.
    #[test]
    fn a_capture_started_under_the_path_of_a_moved_graph_lands_in_that_graph() {
        let dir = tempfile::tempdir().unwrap();
        let (old, now, other) = (
            graph(dir.path(), "A"),
            graph(dir.path(), "moved"),
            graph(dir.path(), "B"),
        );
        let mut settings = known(&[&old, &other]);
        crate::settings::arrive(&mut settings, &Folder::read(&old), &Folder::read(&now));
        let target = resolve(&[slot(&other)], &key(&now), || Ok(settings.clone())).unwrap();
        assert!(matches!(target, CaptureTarget::Opened(_)));
        let stored = write(&target, "memo.m4a");
        assert!(now.join("assets").join(stored).exists());
    }

    /// The key of no open graph is never used as a path, not even that of a real folder.
    #[test]
    fn a_key_the_settings_do_not_know_is_refused_and_its_path_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let (current, stranger) = (graph(dir.path(), "B"), graph(dir.path(), "elsewhere"));
        for settings in [Ok(known(&[&current])), Err("cannot be read".to_owned())] {
            let refused = resolve(&[slot(&current)], &key(&stranger), || settings.clone());
            assert!(matches!(refused, Err(message)
                if message.contains("not a known graph") || message == "cannot be read"));
        }
        assert_eq!(fs::read_dir(stranger.join("assets")).unwrap().count(), 0);
    }
}

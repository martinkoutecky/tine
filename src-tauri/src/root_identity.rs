//! Unsaved texts of a graph nobody finds, offered to the graph that is open.
#[cfg(test)]
#[path = "root_identity_m4_environment_tests.rs"]
mod m4_environment_tests;

use std::path::Path;
use std::{fs, io};

use tine_owner::register::{Entry, Folder, GraphKey};

#[path = "root_identity_elsewhere.rs"]
pub(crate) mod elsewhere;

static CONTAINER_CHANGE: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

pub(crate) fn container_change() -> &'static str {
    CONTAINER_CHANGE.get().copied().unwrap_or("unknown")
}

// Use the existing last-graph setting before this launch remembers any graph.
// A cloud graph, missing setting or unrecognizable path supplies no evidence.
pub(crate) fn capture_container_change(app: &tauri::AppHandle) {
    #[cfg(target_os = "ios")]
    {
        use tauri::Manager;
        let previous = crate::settings::last_graph_path(app);
        let current = app.path().document_dir().ok();
        let token = compare_container_paths(previous.as_deref(), current.as_deref());
        let _ = CONTAINER_CHANGE.set(token);
    }
    #[cfg(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "windows",
        target_os = "android"
    ))]
    {
        let _ = app;
        let _ = CONTAINER_CHANGE.set("not-applicable");
    }
}

#[cfg(any(test, target_os = "ios"))]
fn compare_container_paths(previous: Option<&str>, current: Option<&Path>) -> &'static str {
    match (
        previous.and_then(|p| container_parts(Path::new(p))),
        current.and_then(container_parts),
    ) {
        (Some((prefix, id, _)), Some((next_prefix, next_id, _))) if prefix == next_prefix => {
            if id == next_id {
                "unchanged"
            } else {
                "changed"
            }
        }
        _ => "unknown",
    }
}

#[cfg(any(test, target_os = "ios"))]
fn container_parts(path: &Path) -> Option<(Vec<String>, uuid::Uuid, Vec<String>)> {
    tine_base::graph_paths::ios_container_parts(path)
}

fn remove_skeleton(dir: &Path) -> io::Result<()> {
    if !dir.try_exists()? {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        fs::remove_dir(entry?.path())?;
    }
    fs::remove_dir(dir)
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct Orphan {
    pub(crate) id: String,
    /// The folder that is gone; or the open graph's own, for texts kept under its name.
    pub(crate) old_root: String,
}

/// Every graph but `open` that keeps unsaved texts, of pages or of boxes
/// ([`crate::kept_text`]): its name in the app folder, and the graph when Tine can tell
/// which it is. `folder` is the open graph's.
fn keepers<'a>(
    data: &Path,
    settings: &'a serde_json::Value,
    open: &GraphKey,
    folder: &'a Folder,
) -> impl Iterator<Item = (String, Option<Entry>)> + 'a {
    let dirs = fs::read_dir(data.join("drafts-v2")).into_iter().flatten();
    let pages = dirs.flatten().filter(|entry| {
        entry.file_type().is_ok_and(|kind| kind.is_dir())
            && !tine_pagehost::drafts_dir_empty(&entry.path()).unwrap_or(false)
    });
    let pages = pages.filter_map(|entry| entry.file_name().into_string().ok());
    let mut ids: Vec<_> = pages.chain(crate::kept_text::graphs_in(data)).collect();
    ids.sort();
    ids.dedup();
    let open = open.id();
    ids.retain(|id| *id != open && valid_graph_id(id));
    ids.into_iter().map(|id| {
        let owner = GraphKey::whose(settings, &[&folder.place], |key| key.id() == id);
        (id, owner.map(|(_, owner)| owner))
    })
}

/// The device setting that names whose texts the user wants no reminder of.
const NOT_REMINDED: &str = "kept_texts_not_reminded";

/// Whether the start of a graph may remind of the texts kept under the name `id`.
fn reminds(settings: &serde_json::Value, id: &str) -> bool {
    let off = settings[NOT_REMINDED].as_array();
    !off.is_some_and(|off| off.iter().any(|name| name == id))
}

fn set_reminder(settings: &mut serde_json::Value, id: &str, on: bool) {
    let mut off = settings[NOT_REMINDED]
        .as_array()
        .cloned()
        .unwrap_or_default();
    off.retain(|name| name != id);
    off.extend((!on).then(|| id.into()));
    settings[NOT_REMINDED] = off.into();
}

/// The [`keepers`] whose texts may be offered in `folder`
/// ([`tine_owner::register::Entry::is_offered`]), but those the user wants no reminder of.
pub(crate) fn find_orphans(
    data: &Path,
    settings: &serde_json::Value,
    graph: &GraphKey,
    folder: &Folder,
) -> Vec<Orphan> {
    let offered = keepers(data, settings, graph, folder).filter_map(|(id, owner)| {
        let owner = owner.filter(|owner| owner.is_offered(folder) && reminds(settings, &id))?;
        let old_root = owner.called();
        Some(Orphan { id, old_root })
    });
    offered.collect()
}

fn valid_graph_id(id: &str) -> bool {
    id.rsplit_once('-').is_some_and(|(label, hash)| {
        !label.is_empty()
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && hash.len() == 16
            && hash
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    })
}

const HELD: &str = "draft-recovery-owner-held";

/// The owner lock of a graph last in the folder `place`.
pub(crate) fn orphan_owner_lock(
    place: &Path,
) -> Result<Option<tine_owner::lock::OwnerLock>, String> {
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    {
        let paths = tine_owner::namespace::Namespace::resolve()
            .and_then(|ns| ns.graph(place))
            .map_err(|e| e.to_string())?;
        tine_owner::lock::OwnerLock::try_take(&paths.lock, "draft-adoption")
            .map_err(|e| e.to_string())?
            .map(Some)
            .ok_or_else(|| HELD.into())
    }
    #[cfg(any(target_os = "ios", target_os = "android"))]
    {
        let _ = place;
        Ok(None)
    } // Cross-process sandbox exclusion; the registry also excludes local hosts.
}

/// A graph whose folder was renamed from `was` can still be open there, and two
/// page hosts must not drive its unsaved texts. `held`: in this process.
pub(crate) fn refuse_if_open_at(was: &Path, held: bool) -> Result<(), String> {
    // A lock that cannot be asked for never refuses an open.
    let lock = orphan_owner_lock(was);
    if !held && lock.err().as_deref() != Some(HELD) {
        return Ok(());
    }
    Err(format!(
        "This graph is still open in Tine under the name its folder had before, {}. Close it \
         there, then open it again.",
        was.display()
    ))
}

/// Move the unsaved texts `id` to the graph `target`, which has none. `moved` runs
/// once they are its own.
fn adopt_drafts(
    data: &Path,
    id: &str,
    target: &GraphKey,
    moved: impl FnOnce(),
    sync: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<(), String> {
    if !valid_graph_id(id) {
        return Err("invalid draft namespace".into());
    }
    let drafts = data.join("drafts-v2");
    let (old, new) = (drafts.join(id), drafts.join(target.id()));
    if old == new || !old.is_dir() {
        return Err("draft-recovery-no-longer-available".into());
    }
    if !tine_pagehost::drafts_dir_empty(&new).map_err(|e| e.to_string())? {
        return Err("draft-recovery-current-unsaved".into());
    }
    remove_skeleton(&new).map_err(|e| e.to_string())?;
    // Existing audited move: no replacement, with WRITE_THROUGH on Windows,
    // where private-directory sync has no OS flush primitive.
    tine_files::no_replace::move_file_noreplace(&old, &new).map_err(|e| e.to_string())?;
    moved();
    sync(&drafts).map_err(|e| format!("draft-recovery-moved-durability-unwitnessed: {e}"))
}

// Shared recovery boundary; the caller holds graph_load and the target's
// saved-stop barrier. The preflight must also exclude in-process hosts.
pub(crate) fn recover_namespace(
    data: &Path,
    id: &str,
    target: &std::sync::Arc<crate::state::GraphSlot>,
    registry: &crate::state::GraphRegistry,
) -> Result<(), String> {
    if registry.draft_namespace_held(id, &target.key.id(), Some(target)) {
        return Err(HELD.into());
    }
    let adopted = || {
        let reason = tine_store::DraftAdoptionReason::UserRecovery;
        target.store.record_draft_namespace_adoption(reason);
    };
    let sync = tine_files::directory_durability::sync_private_directory;
    adopt_drafts(data, id, &target.key, adopted, sync)
}

// Keep the command's desktop lease check ahead of every recovery side effect.
// The caller still serializes graph opens/retirement with graph_load.
fn with_current_recovery_lease<T>(
    slot: &crate::state::GraphSlot,
    recover: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    if slot
        .owner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_none()
    {
        return Err("draft-recovery-lock-unavailable".into());
    }
    #[cfg(any(target_os = "ios", target_os = "android"))]
    let _ = slot;
    recover()
}

#[tine_interface::command]
pub(crate) async fn orphan_drafts(
    app: tauri::AppHandle,
    state: crate::state::GraphContext<'_>,
) -> Result<Vec<Orphan>, String> {
    use tauri::Manager;
    let slot = crate::state::slot_for_context(&state)?;
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    crate::state::off_ui(move || {
        let settings = crate::settings::read_register(&app)?;
        let folder = Folder::read(&slot.root_key);
        Ok(find_orphans(&data, &settings, &slot.key, &folder))
    })
    .await
}

/// Give the open graph the unsaved texts `id`.
#[tine_interface::command]
pub(crate) async fn recover_orphan_drafts(
    id: String,
    consumed_last_id: u64,
    app: tauri::AppHandle,
    state: crate::state::GraphContext<'_>,
) -> Result<crate::backup::RestoreReply, String> {
    use tauri::Manager;
    let slot = crate::state::slot_for_context(&state)?;
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    crate::state::off_ui(move || {
        // Serialize graph opens, host retirement/adoption and namespace rename.
        let state = app.state::<crate::state::AppState>();
        let _load = state.graph_load.lock().unwrap();
        with_current_recovery_lease(&slot, || {
            let settings = crate::settings::read_register(&app)?;
            let folder = Folder::read(&slot.root_key);
            let owner = GraphKey::whose(&settings, &[&folder.place], |key| key.id() == id);
            let owner = owner.filter(|(_, owner)| owner.is_offered(&folder));
            let (_, owner) = owner.ok_or("draft-recovery-no-longer-available")?;
            // This process has the lock of the open graph's own folder.
            let old = owner.place().filter(|place| *place != slot.root_key);
            let _lock = old.map(orphan_owner_lock).transpose()?;
            crate::backup::restore_hosted(&slot.host, consumed_last_id, || {
                // The pages do not wait for texts that cannot move: those are offered again.
                if let Err(error) = crate::kept_text::hand_texts_to(&data, &id, &slot.key) {
                    crate::debug::diag_private("kept-text-not-moved", &error);
                }
                let pages = data.join("drafts-v2").join(&id);
                if tine_pagehost::drafts_dir_empty(&pages).unwrap_or(false) {
                    return Ok(());
                }
                recover_namespace(&data, &id, &slot, &state.graphs.read().unwrap())
            })
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::first_key;
    use serde_json::Value;
    use std::path::PathBuf;

    #[test]
    fn storage_container_evidence_uses_existing_paths_without_exporting_them() {
        // Reuse the validator fixture's absolute host spelling on Windows too.
        let (a, b) = roots();
        let a = a.parent().unwrap().to_str().unwrap();
        let b = b.parent().unwrap().to_str().unwrap();
        assert_eq!(
            compare_container_paths(Some(&format!("{a}/PrivateGraph")), Some(Path::new(b))),
            "changed"
        );
        assert_eq!(
            compare_container_paths(Some(&format!("{a}/PrivateGraph")), Some(Path::new(a))),
            "unchanged"
        );
        assert_eq!(compare_container_paths(None, Some(Path::new(a))), "unknown");
        assert_eq!(
            compare_container_paths(Some("/iCloud/PrivateGraph"), Some(Path::new(a))),
            "unknown"
        );
        assert_eq!(compare_container_paths(Some(a), None), "unknown");
    }
    use std::fs;
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    #[test]
    fn recovery_without_current_lease_refuses_before_adopting_any_input() {
        let dir = tempfile::tempdir().unwrap();
        let graph = dir.path().join("graph");
        fs::create_dir(&graph).unwrap();
        let store = std::sync::Arc::new(
            tine_store::Store::open(&graph, Default::default())
                .unwrap()
                .0,
        );
        let root = tine_store::Store::canonical_root(&graph).unwrap();
        let slot = std::sync::Arc::new(crate::state::GraphSlot::new(store, root));
        assert!(slot.owner.lock().unwrap().is_none());
        let data = dir.path().join("app");
        let id = first_key(&dir.path().join("old-graph")).id();
        let source = data.join("drafts-v2").join(&id);
        let target = data.join("drafts-v2").join(slot.key.id());
        fs::create_dir_all(source.join("trash-custody")).unwrap();
        fs::write(source.join("vehicle"), b"irreplaceable draft").unwrap();
        fs::write(source.join("trash-custody/marker"), b"retained custody").unwrap();
        let registry = crate::state::GraphRegistry::default();
        let entered = std::cell::Cell::new(false);
        assert_eq!(
            with_current_recovery_lease(&slot, || {
                entered.set(true);
                recover_namespace(&data, &id, &slot, &registry)
            }),
            Err("draft-recovery-lock-unavailable".into())
        );
        assert!(
            !entered.get(),
            "refuse before owner acquisition, host stop or adoption"
        );
        assert_eq!(
            fs::read(source.join("vehicle")).unwrap(),
            b"irreplaceable draft"
        );
        assert_eq!(
            fs::read(source.join("trash-custody/marker")).unwrap(),
            b"retained custody"
        );
        assert!(!target.exists(), "no target namespace was adopted");
        // Control: these very same bytes are otherwise eligible for adoption.
        recover_namespace(&data, &id, &slot, &registry).unwrap();
        assert_eq!(
            fs::read(target.join("vehicle")).unwrap(),
            b"irreplaceable draft"
        );
        assert!(!source.exists());
    }

    #[test]
    fn moved_namespace_with_failed_sync_reports_unwitnessed_durability() {
        let data = tempfile::tempdir().unwrap();
        let graph = first_key(Path::new("/new/notes"));
        let id = first_key(Path::new("/old/notes")).id();
        let old = data.path().join("drafts-v2").join(&id);
        let new = data.path().join("drafts-v2").join(graph.id());
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("vehicle"), b"kept input").unwrap();
        let result = adopt_drafts(
            data.path(),
            &id,
            &graph,
            || {},
            |_| Err(io::Error::other("sync fault")),
        );
        assert_eq!(
            result.unwrap_err(),
            "draft-recovery-moved-durability-unwitnessed: sync fault"
        );
        assert!(!old.exists());
        assert_eq!(fs::read(new.join("vehicle")).unwrap(), b"kept input");
    }
    fn roots() -> (PathBuf, PathBuf) {
        // This iOS-shaped validator fixture must also be absolute according
        // to the Windows host's Path semantics when its app filter runs.
        let prefix = if cfg!(windows) { "C:" } else { "" };
        (PathBuf::from(format!("{prefix}/private/var/mobile/Containers/Data/Application/11111111-1111-1111-1111-111111111111/Documents/g")),
         PathBuf::from(format!("{prefix}/private/var/mobile/Containers/Data/Application/22222222-2222-2222-2222-222222222222/Documents/g")))
    }
    #[test]
    fn orphan_census_is_bounded_by_device_namespaces_including_empty_subdirectories() {
        let data = tempfile::tempdir().unwrap();
        for n in 0..4 {
            let dir = data
                .path()
                .join("drafts-v2")
                .join(first_key(Path::new(&format!("/missing/{n}"))).id());
            fs::create_dir_all(dir.join("trash-custody")).unwrap();
            fs::create_dir_all(dir.join("unreadable")).unwrap();
        }
        assert!(find_orphans(
            data.path(),
            &Value::Null,
            &first_key(Path::new("/current")),
            &Folder::read(Path::new("/current"))
        )
        .is_empty());
    }
    #[test]
    fn adoption_requires_an_empty_target_and_moves_the_whole_census() {
        let data = tempfile::tempdir().unwrap();
        let old = Path::new("/old/notes");
        let new = &first_key(Path::new("/new/notes"));
        let id = first_key(old).id();
        let source = data.path().join("drafts-v2").join(&id);
        let target = data.path().join("drafts-v2").join(new.id());
        fs::create_dir_all(source.join("trash-custody")).unwrap();
        fs::write(source.join("vehicle"), b"draft bytes").unwrap();
        fs::write(source.join("trash-custody/marker"), b"custody bytes").unwrap();
        fs::create_dir_all(target.join("unreadable")).unwrap();
        fs::write(target.join("unreadable/kept"), b"unreadable input").unwrap();
        assert_eq!(
            adopt_drafts(data.path(), &id, new, || {}, |_| Ok(())).unwrap_err(),
            "draft-recovery-current-unsaved"
        );
        assert!(source.join("vehicle").exists());
        fs::remove_file(target.join("unreadable/kept")).unwrap();
        let moves = std::cell::Cell::new(0);
        adopt_drafts(
            data.path(),
            &id,
            new,
            || moves.set(moves.get() + 1),
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(moves.get(), 1);
        assert!(adopt_drafts(
            data.path(),
            &id,
            new,
            || moves.set(moves.get() + 1),
            |_| Ok(())
        )
        .is_err());
        assert_eq!(
            moves.get(),
            1,
            "an unavailable namespace is not an adoption"
        );
        assert_eq!(fs::read(target.join("vehicle")).unwrap(), b"draft bytes");
        assert_eq!(
            fs::read(target.join("trash-custody/marker")).unwrap(),
            b"custody bytes"
        );
        assert!(!source.exists());
        assert!(adopt_drafts(data.path(), "../escape", new, || {}, |_| Ok(())).is_err());
    }
    #[test]
    fn old_graph_id_uses_the_same_owner_lock_as_the_host() {
        let data = tempfile::tempdir().unwrap();
        let namespace = tine_owner::namespace::Namespace::at(data.path().join("owners")).unwrap();
        let old = Path::new("/old/notes");
        let host = namespace.graph(old).unwrap();
        // By the graph's id, which names its texts; and by the folder, as an adoption does.
        let lock = host.lock.file_stem().unwrap().to_str().unwrap();
        assert!(first_key(old).id().ends_with(&format!("-{lock}")));
        let adoption = namespace.graph(old).unwrap();
        let first = tine_owner::lock::OwnerLock::try_take(&host.lock, "app")
            .unwrap()
            .unwrap();
        assert!(
            tine_owner::lock::OwnerLock::try_take(&adoption.lock, "draft-adoption")
                .unwrap()
                .is_none()
        );
        drop(first);
        assert!(
            tine_owner::lock::OwnerLock::try_take(&adoption.lock, "draft-adoption")
                .unwrap()
                .is_some()
        );
    }
    #[test]
    fn adoption_exclusion_pins_desktop_locks_and_mobile_sandboxes() {
        let source = include_str!("root_identity.rs");
        let production = &source[..source.find("#[cfg(test)]\nmod tests").unwrap()];
        let arm = &production[production.find("fn orphan_owner_lock").unwrap()
            ..production.find("pub(crate) fn refuse_if_open_at").unwrap()];
        assert!(arm.contains(
            "#[cfg(any(target_os = \"linux\", target_os = \"macos\", target_os = \"windows\"))]"
        ));
        assert!(arm.contains("OwnerLock::try_take"));
        assert!(arm.contains("#[cfg(any(target_os = \"ios\", target_os = \"android\"))]"));
        assert!(arm.contains("Ok(None)"));
    }
    /// Texts kept for the graph `key`, and the settings after a graph was opened in
    /// each of `opened`.
    pub(super) fn kept(data: &Path, key: &GraphKey) {
        let dir = data.join("drafts-v2").join(key.id());
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("vehicle"), b"typed").unwrap();
    }

    pub(super) fn open(settings: &mut Value, folder: &Path) -> GraphKey {
        let folder = Folder::read(folder);
        let (key, _) = folder.graph(settings);
        crate::settings::arrive(settings, &folder, &folder);
        key
    }

    pub(super) fn graph_with_id(root: &Path, id: &str) {
        fs::create_dir_all(root.join("logseq")).unwrap();
        fs::write(root.join("logseq/tine-graph-id"), format!("{id}\n")).unwrap();
    }

    pub(super) const ID: &str = "7b0e2c1a-5d3f-4e8a-9c41-0123456789ab";

    #[test]
    fn orphan_detection_ignores_a_present_old_graph() {
        let data = tempfile::tempdir().unwrap();
        let graph = tempfile::tempdir().unwrap();
        let old = graph.path().join("old");
        fs::create_dir(&old).unwrap();
        // Record the spelling the store compares against (a verbatim prefix on
        // Windows, the resolved temp alias on macOS).
        let old = fs::canonicalize(&old).unwrap();
        let key = first_key(&old);
        kept(data.path(), &key);
        // As an earlier Tine left it: known, with no entry in the register.
        let place = old.display().to_string();
        let settings = serde_json::json!({ "known_graphs": [{ "path": place }] });
        let new = first_key(Path::new("/new"));
        let folder = Folder::read(Path::new("/new"));
        let found = || find_orphans(data.path(), &settings, &new, &folder);
        assert!(found().is_empty());
        fs::rename(&old, graph.path().join("moved")).unwrap();
        let orphan = Orphan {
            id: key.id(),
            old_root: place.clone(),
        };
        assert_eq!(found(), vec![orphan.clone()]);
        // A link there leads to another place.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(graph.path().join("moved"), &old).unwrap();
            assert_eq!(found(), vec![orphan]);
        }
    }

    /// A graph that lives elsewhere than its name says is healthy: no other graph
    /// is offered its texts.
    #[test]
    fn a_moved_graph_is_not_offered_to_another() {
        let data = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(dir.path()).unwrap();
        let (old, new, other) = (base.join("a"), base.join("b"), base.join("c"));
        graph_with_id(&old, ID);
        fs::create_dir(&other).unwrap();
        let mut settings = serde_json::json!({});
        let key = open(&mut settings, &old);
        kept(data.path(), &key);
        fs::rename(&old, &new).unwrap();
        assert_eq!(open(&mut settings, &new), key, "the rename is followed");
        assert!(!old.exists());
        let theirs = open(&mut settings, &other);
        let mut folder = Folder::read(&other);
        assert!(find_orphans(data.path(), &settings, &theirs, &folder).is_empty());
        folder.id = Some(ID.into());
        assert!(find_orphans(data.path(), &settings, &theirs, &folder).is_empty());
    }

    /// Only the id agrees and the old place is gone: it opens as another graph, and is
    /// offered its unsaved text.
    #[test]
    fn a_graph_copied_to_another_disk_is_offered_its_unsaved_text() {
        let data = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(dir.path()).unwrap();
        let (old, new) = (base.join("drive/notes"), base.join("disk/notes"));
        graph_with_id(&old, ID);
        let mut settings = serde_json::json!({});
        let key = open(&mut settings, &old);
        graph_with_id(&new, ID);
        let copy = open(&mut settings, &new);
        assert_ne!(copy, key);
        let offers = |settings: &Value, graph: &GraphKey| {
            find_orphans(data.path(), settings, graph, &Folder::read(&new))
        };
        assert!(offers(&settings, &copy).is_empty(), "the original is there");
        fs::rename(base.join("drive"), base.join("unplugged")).unwrap();
        let offer = Orphan {
            id: key.id(),
            old_root: old.display().to_string(),
        };
        assert_eq!(offers(&settings, &copy), vec![], "nothing is kept for it");
        kept(data.path(), &key);
        assert_eq!(offers(&settings, &copy), vec![offer]);
        assert_eq!(open(&mut settings, &new), copy, "not taken without a word");

        // A text that waited in a box is offered alike, and goes over with its file.
        fs::remove_dir_all(data.path().join("drafts-v2")).unwrap();
        assert_eq!(offers(&settings, &copy), vec![]);
        let texts = |graph: &GraphKey| data.path().join("kept-text").join(graph.id());
        fs::create_dir_all(texts(&key)).unwrap();
        fs::write(texts(&key).join("a.json"), b"a style").unwrap();
        assert_eq!(offers(&settings, &copy).len(), 1);
        crate::kept_text::hand_texts_to(data.path(), &key.id(), &copy).unwrap();
        assert_eq!(fs::read(texts(&copy).join("a.json")).unwrap(), b"a style");
        assert_eq!(offers(&settings, &copy), vec![]);
        kept(data.path(), &key);

        // Declined, and the drive is back: it has lost nothing.
        fs::rename(base.join("unplugged"), base.join("drive")).unwrap();
        assert_eq!(open(&mut settings, &old), key);
        assert_eq!(open(&mut settings, &new), copy);
        assert!(offers(&settings, &copy).is_empty());
    }
}

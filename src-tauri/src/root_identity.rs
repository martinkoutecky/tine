//! Device-local namespaces follow a validated relocation, never graph content.
#[cfg(test)]
#[path = "root_identity_m4_environment_tests.rs"]
mod m4_environment_tests;

use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
use std::{fs, io};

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

fn container_parts(path: &Path) -> Option<(Vec<String>, uuid::Uuid, Vec<String>)> {
    tine_base::graph_paths::ios_container_parts(path)
}

/// Pure validator is tested on the host; only iOS may authorize it in production.
pub(crate) fn is_container_rebase(old: &Path, new: &Path) -> bool {
    match (container_parts(old), container_parts(new)) {
        (Some((a, id, rel)), Some((b, next, other))) => a == b && id != next && rel == other,
        _ => false,
    }
}

/// Every place the graph at `root` was, for its snapshots in `base`
/// (`<app-data>/backups/<id>`): a sealed snapshot keeps naming the folder it
/// was made in after the graph moved.
pub(crate) fn backup_roots(base: &Path, root: &Path) -> Vec<std::path::PathBuf> {
    match base.parent().and_then(Path::parent) {
        Some(data) => crate::graph_move::places(data, root),
        None => vec![root.to_path_buf()],
    }
}

/// Whether a snapshot recorded at `old` belongs to the graph with these places
/// ([`backup_roots`]).
pub(crate) fn backup_root_matches(old: &str, roots: &[std::path::PathBuf]) -> bool {
    roots.iter().any(|root| same_backup_root(old, root))
}

fn same_backup_root(old: &str, new: &Path) -> bool {
    if old == new.to_string_lossy() {
        return true;
    }
    #[cfg(target_os = "ios")]
    {
        is_container_rebase(Path::new(old), new)
    }
    #[cfg(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "windows",
        target_os = "android"
    ))]
    {
        false
    }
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

#[derive(Debug)]
enum NamespaceMove {
    Skipped,
    Moved { durability_error: Option<io::Error> },
}

fn rename_empty_target(old: &Path, new: &Path, drafts: bool) -> io::Result<NamespaceMove> {
    rename_empty_target_with_sync(
        old,
        new,
        drafts,
        tine_files::directory_durability::sync_private_directory,
    )
}

fn rename_empty_target_with_sync(
    old: &Path,
    new: &Path,
    drafts: bool,
    sync: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<NamespaceMove> {
    if !old.try_exists()? {
        return Ok(NamespaceMove::Skipped);
    }
    if new.try_exists()? {
        if drafts {
            if !tine_pagehost::drafts_dir_empty(new)? {
                return Ok(NamespaceMove::Skipped);
            }
            remove_skeleton(new)?;
        } else {
            if fs::read_dir(new)?.next().transpose()?.is_some() {
                return Ok(NamespaceMove::Skipped);
            }
            fs::remove_dir(new)?;
        }
    }
    // Existing audited move: no replacement, with WRITE_THROUGH on Windows,
    // where private-directory sync has no OS flush primitive.
    tine_files::no_replace::move_file_noreplace(old, new)?;
    Ok(NamespaceMove::Moved {
        durability_error: sync(new.parent().expect("namespace parent")).err(),
    })
}

/// Every device namespace and setting kept by graph root, moved from `old` to
/// `new`. True when crash drafts moved.
pub(crate) fn relocate_namespaces(data: &Path, old: &Path, new: &Path) -> bool {
    let draft_adopted = rename_namespaces(data, old, new);
    if let Err(e) =
        crate::settings::update_settings_at(&crate::settings::settings_path_in(data), |json| {
            follow_in_settings(json, old, new)
        })
    {
        crate::debug::diag_private("graph-relocation-step-failed", e);
    }
    draft_adopted
}

/// [`relocate_namespaces`] without the settings, for a caller whose own settings
/// write carries [`follow_in_settings`]. Each independent rename can be retried
/// after a partial failure. No vehicle, v1 draft or sealed archive is decoded or
/// rewritten here.
pub(crate) fn rename_namespaces(data: &Path, old: &Path, new: &Path) -> bool {
    let mut draft_adopted = false;
    let a = crate::settings::host_graph_id(old);
    let b = crate::settings::host_graph_id(new);
    let ba = crate::backup::root_backup_id(old);
    let bb = crate::backup::root_backup_id(new);
    let mut steps = vec![
        (
            data.join("drafts-v2").join(&a),
            data.join("drafts-v2").join(&b),
            true,
        ),
        (
            data.join("backups").join(&ba),
            data.join("backups").join(&bb),
            false,
        ),
        (
            data.join("backups").join(format!("{ba}.zips")),
            data.join("backups").join(format!("{bb}.zips")),
            false,
        ),
        (
            data.join("concord-ledger-og").join(ba),
            data.join("concord-ledger-og").join(bb),
            false,
        ),
        (
            data.join("drafts").join(format!("{a}.v1.json")),
            data.join("drafts").join(format!("{b}.v1.json")),
            false,
        ),
        (
            data.join("seen-git").join(format!("{a}.json")),
            data.join("seen-git").join(format!("{b}.json")),
            false,
        ),
    ];
    for suffix in [".json", "-workspaces.json", "-notices.json"] {
        steps.push((
            data.join("sessions").join(format!("{a}{suffix}")),
            data.join("sessions").join(format!("{b}{suffix}")),
            false,
        ));
    }
    for (old, new, drafts) in steps {
        let result = rename_empty_target(&old, &new, drafts);
        if drafts && matches!(&result, Ok(NamespaceMove::Moved { .. })) {
            draft_adopted = true;
        }
        match result {
            Err(e)
            | Ok(NamespaceMove::Moved {
                durability_error: Some(e),
            }) => {
                crate::debug::diag_private("graph-relocation-step-failed", e.to_string());
            }
            _ => {}
        }
    }
    if let Err(e) = tine_pagehost::move_kept(data, &a, &b) {
        crate::debug::diag_private("graph-relocation-step-failed", e.to_string());
    }
    let checkpoint = data.join("launch-checkpoints").join(format!("{a}.bin"));
    if let Err(e) = fs::remove_file(checkpoint) {
        if e.kind() != io::ErrorKind::NotFound {
            crate::debug::diag_private("graph-relocation-step-failed", e.to_string());
        }
    }
    draft_adopted
}

/// Every device setting kept by graph root, moved from `old` to `new`. Repeating
/// it changes nothing.
pub(crate) fn follow_in_settings(json: &mut serde_json::Value, old: &Path, new: &Path) {
    crate::git_settings::follow(json, old, new);
    let old = old.to_string_lossy();
    let new = new.to_string_lossy();
    let (css_draft, _) = crate::settings::file_prefs::CSSDRAFT;
    if let Some(settings) = json.as_object_mut() {
        if let Some(draft) = settings.remove(&format!("{css_draft}{old}")) {
            settings.entry(format!("{css_draft}{new}")).or_insert(draft);
        }
    }
    if let Some(graphs) = json.get_mut("known_graphs").and_then(|v| v.as_array_mut()) {
        for graph in graphs {
            if graph["path"].as_str() == Some(old.as_ref()) {
                graph["path"] = serde_json::json!(new);
            }
        }
    }
    if json["last_graph_path"].as_str() == Some(old.as_ref()) {
        json["last_graph_path"] = serde_json::json!(new);
    }
    if let Some(approvals) = json
        .get_mut("external_assets_approvals")
        .and_then(|v| v.as_object_mut())
    {
        if let Some(approval) = approvals.remove(old.as_ref()) {
            approvals.entry(new.into_owned()).or_insert(approval);
        }
    }
}

pub(crate) fn relocate_if_idle(
    data: &Path,
    old: &Path,
    new: &Path,
    registry: &crate::state::GraphRegistry,
) -> Result<bool, String> {
    if registry.draft_namespace_held(
        &crate::settings::host_graph_id(old),
        &crate::settings::host_graph_id(new),
        None,
    ) {
        return Err("draft-recovery-owner-held".into());
    }
    Ok(relocate_namespaces(data, old, new))
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct Orphan {
    pub(crate) id: String,
    pub(crate) old_root: Option<String>,
}

pub(crate) fn find_orphans(data: &Path, root: &Path, known: &[String]) -> Vec<Orphan> {
    let current = crate::settings::host_graph_id(root);
    let roots: std::collections::HashMap<_, _> = known
        .iter()
        .map(|root| (crate::settings::host_graph_id(Path::new(root)), root))
        .collect();
    let drafts = fs::read_dir(data.join("drafts-v2")).into_iter().flatten();
    let drafts = drafts.flatten().filter(|entry| {
        entry.file_type().is_ok_and(|kind| kind.is_dir())
            && !tine_pagehost::drafts_dir_empty(&entry.path()).unwrap_or(false)
    });
    let drafts = drafts.filter_map(|entry| entry.file_name().to_str().map(str::to_owned));
    let kept = tine_pagehost::kept_graphs(data).unwrap_or_default();
    let mut found = vec![];
    for id in drafts
        .chain(kept)
        .collect::<std::collections::BTreeSet<_>>()
    {
        if id == current || !valid_graph_id(&id) {
            continue;
        }
        let old_root = roots.get(&id).copied();
        let missing =
            old_root.is_none_or(
                |old| match tine_store::Store::canonical_root(Path::new(old)) {
                    Ok(canonical) => canonical != Path::new(old),
                    Err(_) => true,
                },
            );
        if missing {
            found.push(Orphan {
                id,
                old_root: old_root.cloned(),
            });
        }
    }
    found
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

/// Unknown old roots still have their original FNV owner key in the existing
/// graph id. Validation prevents a caller supplying a path or arbitrary lock.
pub(crate) fn orphan_owner_lock(id: &str) -> Result<Option<tine_owner::lock::OwnerLock>, String> {
    if !valid_graph_id(id) {
        return Err("invalid draft namespace".into());
    }
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    {
        let paths = tine_owner::namespace::Namespace::resolve()
            .and_then(|ns| ns.graph_id(id))
            .map_err(|e| e.to_string())?;
        tine_owner::lock::OwnerLock::try_take(&paths.lock, "draft-adoption")
            .map_err(|e| e.to_string())?
            .map(Some)
            .ok_or_else(|| "draft-recovery-owner-held".into())
    }
    #[cfg(any(target_os = "ios", target_os = "android"))]
    {
        Ok(None)
    } // Cross-process sandbox exclusion; the registry also excludes local hosts.
}

pub(crate) fn adopt_namespace(
    data: &Path,
    id: &str,
    root: &Path,
    moved: impl FnOnce(),
) -> Result<(), String> {
    if !valid_graph_id(id) {
        return Err("invalid draft namespace".into());
    }
    let target = crate::settings::host_graph_id(root);
    let old = data.join("drafts-v2").join(id);
    let new = data.join("drafts-v2").join(&target);
    let kept = tine_pagehost::kept_graphs(data).map_err(|e| e.to_string())?;
    let kept = kept.iter().any(|graph| graph == id);
    if old == new || !(old.is_dir() || kept) {
        return Err("draft-recovery-no-longer-available".into());
    }
    if !tine_pagehost::drafts_dir_empty(&new).map_err(|e| e.to_string())? {
        return Err("draft-recovery-current-unsaved".into());
    }
    if kept {
        tine_pagehost::move_kept(data, id, &target).map_err(|e| e.to_string())?;
        if tine_pagehost::drafts_dir_empty(&old).map_err(|e| e.to_string())? {
            moved();
            return Ok(());
        }
    }
    let result = rename_empty_target(&old, &new, true);
    if matches!(&result, Ok(NamespaceMove::Moved { .. })) {
        moved();
    }
    adoption_result(result)
}

fn adoption_result(result: io::Result<NamespaceMove>) -> Result<(), String> {
    match result.map_err(|e| e.to_string())? {
        NamespaceMove::Skipped => Err("draft-recovery-no-longer-available".into()),
        NamespaceMove::Moved {
            durability_error: None,
        } => Ok(()),
        NamespaceMove::Moved {
            durability_error: Some(error),
        } => Err(format!(
            "draft-recovery-moved-durability-unwitnessed: {error}"
        )),
    }
}

// Shared recovery boundary; the caller holds graph_load and the target's
// saved-stop barrier. The preflight must also exclude in-process hosts.
pub(crate) fn recover_namespace(
    data: &Path,
    id: &str,
    target: &std::sync::Arc<crate::state::GraphSlot>,
    registry: &crate::state::GraphRegistry,
) -> Result<(), String> {
    if registry.draft_namespace_held(
        id,
        &crate::settings::host_graph_id(&target.root_key),
        Some(target),
    ) {
        return Err("draft-recovery-owner-held".into());
    }
    adopt_namespace(data, id, &target.root_key, || {
        target
            .store
            .record_draft_namespace_adoption(tine_store::DraftAdoptionReason::UserRecovery);
    })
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
        let known = crate::settings::read_settings_value(&app)
            .and_then(|json| json.get("known_graphs").and_then(|v| v.as_array()).cloned())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|g| g["path"].as_str().map(str::to_owned))
            .collect::<Vec<_>>();
        Ok(find_orphans(&data, &slot.root_key, &known))
    })
    .await
}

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
            let _old = orphan_owner_lock(&id)?;
            let known = crate::settings::read_settings_value(&app)
                .and_then(|json| json.get("known_graphs").and_then(|v| v.as_array()).cloned())
                .unwrap_or_default()
                .into_iter()
                .filter_map(|g| g["path"].as_str().map(str::to_owned))
                .collect::<Vec<_>>();
            if !find_orphans(&data, &slot.root_key, &known)
                .iter()
                .any(|orphan| orphan.id == id)
            {
                return Err("draft-recovery-no-longer-available".into());
            }
            crate::backup::restore_hosted(&slot.host, consumed_last_id, || {
                recover_namespace(&data, &id, &slot, &state.graphs.read().unwrap())
            })
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let id = crate::settings::host_graph_id(&dir.path().join("old-graph"));
        let source = data.join("drafts-v2").join(&id);
        let target = data
            .join("drafts-v2")
            .join(crate::settings::host_graph_id(&slot.root_key));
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
        let old = data.path().join("old");
        let new = data.path().join("new");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("vehicle"), b"kept input").unwrap();
        let result = rename_empty_target_with_sync(&old, &new, true, |_| {
            Err(io::Error::other("sync fault"))
        });
        assert_eq!(
            adoption_result(result).unwrap_err(),
            "draft-recovery-moved-durability-unwitnessed: sync fault"
        );
        assert!(!old.exists());
        assert_eq!(fs::read(new.join("vehicle")).unwrap(), b"kept input");
        assert_eq!(
            adoption_result(Ok(NamespaceMove::Skipped)).unwrap_err(),
            "draft-recovery-no-longer-available"
        );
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
                .join(crate::settings::host_graph_id(Path::new(&format!(
                    "/missing/{n}"
                ))));
            fs::create_dir_all(dir.join("trash-custody")).unwrap();
            fs::create_dir_all(dir.join("unreadable")).unwrap();
        }
        assert!(find_orphans(data.path(), Path::new("/current"), &[]).is_empty());
    }
    #[test]
    fn a_failed_relocation_step_leaves_the_source_and_retry_finishes() {
        let data = tempfile::tempdir().unwrap();
        let (a, b) = roots();
        let ba = crate::backup::root_backup_id(&a);
        let bb = crate::backup::root_backup_id(&b);
        let old = data.path().join("backups").join(ba);
        let blocked = data.path().join("backups").join(bb);
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("snapshot"), b"sealed").unwrap();
        fs::write(&blocked, b"partial setup").unwrap();
        relocate_namespaces(data.path(), &a, &b);
        assert_eq!(fs::read(old.join("snapshot")).unwrap(), b"sealed");
        fs::remove_file(&blocked).unwrap();
        relocate_namespaces(data.path(), &a, &b);
        assert_eq!(fs::read(blocked.join("snapshot")).unwrap(), b"sealed");
    }
    #[test]
    fn adoption_requires_an_empty_target_and_moves_the_whole_census() {
        let data = tempfile::tempdir().unwrap();
        let old = Path::new("/old/notes");
        let new = Path::new("/new/notes");
        let id = crate::settings::host_graph_id(old);
        let source = data.path().join("drafts-v2").join(&id);
        let target = data
            .path()
            .join("drafts-v2")
            .join(crate::settings::host_graph_id(new));
        fs::create_dir_all(source.join("trash-custody")).unwrap();
        fs::write(source.join("vehicle"), b"draft bytes").unwrap();
        fs::write(source.join("trash-custody/marker"), b"custody bytes").unwrap();
        fs::create_dir_all(target.join("unreadable")).unwrap();
        fs::write(target.join("unreadable/kept"), b"unreadable input").unwrap();
        assert_eq!(
            adopt_namespace(data.path(), &id, new, || {}).unwrap_err(),
            "draft-recovery-current-unsaved"
        );
        assert!(source.join("vehicle").exists());
        fs::remove_file(target.join("unreadable/kept")).unwrap();
        let moves = std::cell::Cell::new(0);
        adopt_namespace(data.path(), &id, new, || moves.set(moves.get() + 1)).unwrap();
        assert_eq!(moves.get(), 1);
        assert!(adopt_namespace(data.path(), &id, new, || moves.set(moves.get() + 1)).is_err());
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
        assert!(adopt_namespace(data.path(), "../escape", new, || {}).is_err());
    }
    #[test]
    fn old_graph_id_uses_the_same_owner_lock_as_the_host() {
        let data = tempfile::tempdir().unwrap();
        let namespace = tine_owner::namespace::Namespace::at(data.path().join("owners")).unwrap();
        let old = Path::new("/old/notes");
        let host = namespace.graph(old).unwrap();
        let adoption = namespace
            .graph_id(&crate::settings::host_graph_id(old))
            .unwrap();
        assert_eq!(host.lock, adoption.lock);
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
            ..production.find("pub(crate) fn adopt_namespace").unwrap()];
        assert!(arm.contains(
            "#[cfg(any(target_os = \"linux\", target_os = \"macos\", target_os = \"windows\"))]"
        ));
        assert!(arm.contains("OwnerLock::try_take"));
        assert!(arm.contains("#[cfg(any(target_os = \"ios\", target_os = \"android\"))]"));
        assert!(arm.contains("Ok(None)"));
    }
    #[test]
    fn only_the_container_uuid_can_change() {
        let (a, b) = roots();
        assert!(is_container_rebase(&a, &b));
        assert!(!is_container_rebase(&a, &a));
        assert!(!is_container_rebase(&a, &b.join("other")));
        assert!(!is_container_rebase(&a,Path::new("/elsewhere/Containers/Data/Application/22222222-2222-2222-2222-222222222222/Documents/g")));
        assert!(!is_container_rebase(
            &a,
            Path::new("/private/var/mobile/Containers/Data/Application/not-a-uuid/Documents/g")
        ));
        assert!(!is_container_rebase(
            Path::new("/graphs/g"),
            Path::new("/elsewhere/g")
        ));
        assert!(!is_container_rebase(&a, &b.join("../different")));
    }
    #[test]
    fn relocation_is_idempotent_and_preserves_sealed_bytes() {
        let data = tempfile::tempdir().unwrap();
        let (a, b) = roots();
        let old = crate::settings::host_graph_id(&a);
        let new = crate::settings::host_graph_id(&b);
        let draft = data.path().join("drafts-v2").join(&old);
        fs::create_dir_all(&draft).unwrap();
        fs::write(draft.join("vehicle"), b"typed").unwrap();
        let checkpoint = data.path().join("launch-checkpoints");
        fs::create_dir_all(&checkpoint).unwrap();
        fs::write(checkpoint.join(format!("{old}.bin")), b"cache").unwrap();
        let backups = data.path().join("backups");
        fs::create_dir_all(backups.join(format!("{}.zips", crate::backup::root_backup_id(&a))))
            .unwrap();
        fs::write(
            backups.join(format!(
                "{}.zips/sealed.zip",
                crate::backup::root_backup_id(&a)
            )),
            b"sealed",
        )
        .unwrap();
        assert!(relocate_namespaces(data.path(), &a, &b));
        assert!(!relocate_namespaces(data.path(), &a, &b));
        assert_eq!(
            fs::read(data.path().join("drafts-v2").join(new).join("vehicle")).unwrap(),
            b"typed"
        );
        assert_eq!(
            fs::read(backups.join(format!(
                "{}.zips/sealed.zip",
                crate::backup::root_backup_id(&b)
            )))
            .unwrap(),
            b"sealed"
        );
        assert!(!checkpoint.join(format!("{old}.bin")).exists());
    }
    #[test]
    fn relocation_never_merges_nonempty_namespaces() {
        let data = tempfile::tempdir().unwrap();
        let (a, b) = roots();
        for (root, text) in [(&a, "old"), (&b, "new")] {
            let dir = data
                .path()
                .join("drafts-v2")
                .join(crate::settings::host_graph_id(root));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("vehicle"), text).unwrap();
        }
        assert!(!relocate_namespaces(data.path(), &a, &b));
        for (root, text) in [(&a, "old"), (&b, "new")] {
            assert_eq!(
                fs::read_to_string(
                    data.path()
                        .join("drafts-v2")
                        .join(crate::settings::host_graph_id(root))
                        .join("vehicle")
                )
                .unwrap(),
                text
            );
        }
    }
    /// The kept texts of a graph follow it beside those of its new place, and
    /// alone they make it one whose unsaved text can be recovered.
    #[test]
    fn kept_texts_follow_a_moved_graph() {
        let data = tempfile::tempdir().unwrap();
        let (a, b) = (Path::new("/old/notes"), Path::new("/new/notes"));
        let folder = |root| (data.path().join("kept")).join(crate::settings::host_graph_id(root));
        for (root, name) in [(a, "one.kept"), (a, "lock"), (b, "two.kept")] {
            fs::create_dir_all(folder(root)).unwrap();
            fs::write(folder(root).join(name), name).unwrap();
        }
        let id = crate::settings::host_graph_id(a);
        let orphans = || find_orphans(data.path(), b, &[]);
        assert_eq!(orphans().len(), 1);
        adopt_namespace(data.path(), &id, b, || {}).unwrap();
        assert!(folder(b).join("one.kept").exists() && folder(b).join("two.kept").exists());
        assert_eq!(orphans(), []);
        relocate_namespaces(data.path(), b, a);
        assert!(folder(a).join("one.kept").exists() && folder(a).join("two.kept").exists());
    }
    #[test]
    fn orphan_detection_ignores_a_present_old_graph() {
        let data = tempfile::tempdir().unwrap();
        let graph = tempfile::tempdir().unwrap();
        let old = graph.path().join("old");
        fs::create_dir(&old).unwrap();
        // Record the spelling the store compares against (a verbatim prefix on
        // Windows, the resolved temp alias on macOS).
        let old = fs::canonicalize(&old).unwrap();
        let id = crate::settings::host_graph_id(&old);
        let dir = data.path().join("drafts-v2").join(&id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("vehicle"), b"typed").unwrap();
        let known = vec![old.display().to_string()];
        assert!(find_orphans(data.path(), Path::new("/new"), &known).is_empty());
        fs::rename(&old, graph.path().join("moved")).unwrap();
        assert_eq!(
            find_orphans(data.path(), Path::new("/new"), &known),
            vec![Orphan {
                id,
                old_root: Some(known[0].clone())
            }]
        );
    }
}

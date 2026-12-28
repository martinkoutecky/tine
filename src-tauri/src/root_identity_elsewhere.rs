//! The unsaved texts of other graphs, as "Unsaved work" shows them and throws them away.
//!
//! **What is listed** ([`listed`]): every graph that keeps texts and is not here (its folder
//! is gone, its place is unknown, or Tine cannot name it), and whatever the open graph is
//! offered. A graph whose folder is there keeps its texts to itself.
//!
//! **A state of a file** is its `token`: its name and bytes. Throwing away takes the tokens
//! that were shown, so a file that came or changed since stays.
//!
//! **Cost.** A listing of graphs reads no text. The texts are read when asked for.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::{fs, io};

use sha2::{Digest, Sha256};
use tine_owner::lock::OwnerLock;
use tine_owner::namespace::Namespace;
use tine_owner::register::{Entry, Folder, GraphKey};

use super::keepers;

/// A graph that keeps unsaved texts which are not the open graph's.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct Elsewhere {
    pub(crate) id: String,
    /// The folder it was in; `None`: Tine cannot name the graph.
    pub(crate) folder: Option<String>,
    pub(crate) name: Option<String>,
    /// It is not here. Otherwise its texts are offered to the open graph.
    pub(crate) missing: bool,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ElsewhereText {
    /// The page's file; `None` for a text that waited in a box.
    pub(crate) page: Option<String>,
    /// What a box's text belongs to, in the window's words.
    #[cfg_attr(test, ts(type = "unknown"))]
    pub(crate) place: serde_json::Value,
    /// `None`: the record has none (a deletion that was not finished), or it cannot be read.
    pub(crate) text: Option<String>,
    /// The file that cannot be read.
    pub(crate) unreadable: Option<String>,
    /// A newer text of the same page is listed before it.
    pub(crate) earlier: bool,
}

#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ElsewhereTexts {
    pub(crate) graph: Elsewhere,
    /// The tokens of the files that these texts are all of.
    pub(crate) files: Vec<String>,
    pub(crate) texts: Vec<ElsewhereText>,
}

/// The graphs whose unsaved texts the open graph `open`, in `folder`, lists.
pub(crate) fn listed(
    data: &Path,
    settings: &serde_json::Value,
    open: &GraphKey,
    folder: &Folder,
) -> Vec<Elsewhere> {
    let listed = keepers(data, settings, open, folder).filter_map(|(id, owner)| {
        let missing = owner.as_ref().is_none_or(Entry::is_missing);
        let offered = owner.as_ref().is_some_and(|owner| owner.is_offered(folder));
        let at = owner.as_ref().map(Entry::called);
        let name = at.as_deref().map(crate::settings::graph_display_name);
        let graph = Elsewhere {
            id,
            folder: at,
            name,
            missing,
        };
        (missing || offered).then_some(graph)
    });
    listed.collect()
}

fn token(data: &Path, file: &Path, bytes: &[u8]) -> String {
    let mut digest = Sha256::new();
    let name = file.strip_prefix(data).unwrap_or(file);
    digest.update(name.as_os_str().as_encoded_bytes());
    digest.update([0]);
    digest.update(bytes);
    format!("{:x}", digest.finalize())
}

fn drafts_of(data: &Path, id: &str) -> Result<Vec<tine_pagehost::KeptDraft>, String> {
    let dir = data.join("drafts-v2").join(id);
    tine_pagehost::kept_drafts(&dir).map_err(|error| format!("{}: {error}", dir.display()))
}

/// The texts of `graph`, those of pages first and the newest of a page before the others.
pub(crate) fn texts(data: &Path, graph: Elsewhere) -> Result<ElsewhereTexts, String> {
    let (mut files, mut pages, mut others) = (vec![], vec![], vec![]);
    let unreadable = |file: &Path| ElsewhereText {
        unreadable: Some(file.display().to_string()),
        ..Default::default()
    };
    for draft in drafts_of(data, &graph.id)? {
        files.push(token(data, &draft.file, &draft.bytes));
        let Some(kept) = draft.pages else {
            others.push(unreadable(&draft.file));
            continue;
        };
        for page in kept {
            match page.text.map(String::from_utf8).transpose() {
                Ok(text) => pages.push((page.path, page.wseq, text)),
                Err(_) => others.push(unreadable(&draft.file)),
            }
        }
    }
    pages.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    // Copies of one record, as a cut-off retirement leaves them.
    pages.dedup_by(|a, b| a.0 == b.0 && a.2 == b.2);
    let mut texts: Vec<ElsewhereText> = vec![];
    for (page, _, text) in pages {
        let earlier = texts
            .last()
            .is_some_and(|last| last.page.as_ref() == Some(&page));
        texts.push(ElsewhereText {
            page: Some(page),
            text,
            earlier,
            ..Default::default()
        });
    }
    let mut boxes = crate::kept_text::files_of(data, &graph.id)?;
    boxes.sort_by_key(|kept| std::cmp::Reverse(kept.text.as_ref().map(|text| text.2)));
    for kept in boxes {
        files.push(token(data, &kept.file, &kept.bytes));
        match kept.text {
            Some((place, text, _)) => texts.push(ElsewhereText {
                place,
                text: Some(text),
                ..Default::default()
            }),
            None => others.push(unreadable(&kept.file)),
        }
    }
    texts.extend(others);
    Ok(ElsewhereTexts {
        graph,
        files,
        texts,
    })
}

/// The graph was listed and is not any more: its folder is back, or its texts are gone.
const BACK: &str = "kept-elsewhere-back";

/// Every other Tine is kept away from the graph `id`; this process has the one in `here`.
fn reserve(settings: &serde_json::Value, id: &str, here: &Path) -> Result<Vec<OwnerLock>, String> {
    // One process has the app's folder there.
    if cfg!(any(target_os = "ios", target_os = "android")) {
        return Ok(vec![]);
    }
    let reserved = Namespace::resolve().and_then(|owners| owners.reserve(settings, id, here));
    let reserved = reserved.map_err(|error| error.to_string())?;
    reserved.ok_or_else(|| super::HELD.into())
}

/// Remove the files of the graph `id` whose tokens `shown` holds, once `claim` keeps every
/// host away from it, and while it is still listed. `true`: it keeps none any more.
pub(crate) fn throw_away<Claim>(
    data: &Path,
    settings: &serde_json::Value,
    open: &GraphKey,
    folder: &Folder,
    id: &str,
    shown: &[String],
    claim: impl FnOnce() -> Result<Claim, String>,
) -> Result<bool, String> {
    let _claim = claim()?;
    let mut graphs = listed(data, settings, open, folder).into_iter();
    graphs.find(|graph| graph.id == id).ok_or(BACK)?;
    let shown: HashSet<&str> = shown.iter().map(String::as_str).collect();
    let was_shown = |file: &Path, bytes: &[u8]| shown.contains(token(data, file, bytes).as_str());
    let mut parents: Vec<PathBuf> = vec![];
    for draft in drafts_of(data, id)? {
        if !was_shown(&draft.file, &draft.bytes) {
            continue;
        }
        match fs::remove_file(&draft.file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(format!("{}: {e}", draft.file.display()))
            }
            _ => parents.extend(draft.file.parent().map(Path::to_owned)),
        }
    }
    parents.dedup();
    for dir in parents {
        tine_files::directory_durability::sync_private_directory(&dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    crate::kept_text::drop_files_of(data, id, |kept| was_shown(&kept.file, &kept.bytes))?;
    Ok(keepers(data, settings, open, folder).all(|(kept, _)| kept != id))
}

#[tine_interface::command]
pub(crate) async fn kept_elsewhere(
    app: tauri::AppHandle,
    state: crate::state::GraphContext<'_>,
) -> Result<Vec<Elsewhere>, String> {
    use tauri::Manager;
    let slot = crate::state::slot_for_context(&state)?;
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    crate::state::off_ui(move || {
        let settings = crate::settings::read_register(&app)?;
        let folder = Folder::read(&slot.root_key);
        Ok(listed(&data, &settings, &slot.key, &folder))
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn read_kept_elsewhere(
    app: tauri::AppHandle,
    state: crate::state::GraphContext<'_>,
) -> Result<Vec<ElsewhereTexts>, String> {
    use tauri::Manager;
    let slot = crate::state::slot_for_context(&state)?;
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    crate::state::off_ui(move || {
        let settings = crate::settings::read_register(&app)?;
        let folder = Folder::read(&slot.root_key);
        let graphs = listed(&data, &settings, &slot.key, &folder).into_iter();
        graphs.map(|graph| texts(&data, graph)).collect()
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn throw_away_kept_elsewhere(
    id: String,
    files: Vec<String>,
    app: tauri::AppHandle,
    state: crate::state::GraphContext<'_>,
) -> Result<bool, String> {
    use tauri::Manager;
    let slot = crate::state::slot_for_context(&state)?;
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    crate::state::off_ui(move || {
        // No graph opens, and none takes these texts, while they go.
        let state = app.state::<crate::state::AppState>();
        let _load = state.graph_load.lock().unwrap();
        let settings = crate::settings::read_register(&app)?;
        let folder = Folder::read(&slot.root_key);
        let claim = || {
            if (state.graphs.read().unwrap()).draft_namespace_held(&id, &id, None) {
                return Err(super::HELD.into());
            }
            reserve(&settings, &id, &slot.root_key)
        };
        throw_away(&data, &settings, &slot.key, &folder, &id, &files, claim)
    })
    .await
}

#[cfg(test)]
#[path = "root_identity_elsewhere_tests.rs"]
mod tests;

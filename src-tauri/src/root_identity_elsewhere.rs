//! The unsaved texts of other graphs, as "Unsaved work" shows them. Nothing here changes them.
//!
//! **What is listed** ([`listed`]): every graph that keeps texts and is not here (its folder
//! does not hold it, or Tine cannot name it), and whatever the open graph is offered. A graph
//! that is where it was keeps its texts to itself.
//!
//! **Failure.** A file or folder that cannot be read is named, and hides no other.
//!
//! **Cost.** A listing of graphs reads no text. The texts are read when asked for.

use std::path::Path;

use tine_owner::register::{Folder, GraphKey};

use super::{keepers, reminds, set_reminder};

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
    /// Whether the notice reminds of its texts; `None`: it does not offer them here.
    pub(crate) remind: Option<bool>,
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
    /// The file or folder that cannot be read.
    pub(crate) unreadable: Option<String>,
    /// A newer text of the same page is listed before it.
    pub(crate) earlier: bool,
}

#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ElsewhereTexts {
    pub(crate) graph: Elsewhere,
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
        let missing = !owner.as_ref().is_some_and(|owner| owner.is_here(settings));
        let offered = owner.as_ref().is_some_and(|owner| owner.is_offered(folder));
        let at = owner.map(|owner| owner.called());
        let graph = Elsewhere {
            remind: offered.then(|| reminds(settings, &id)),
            id,
            name: at.as_deref().map(crate::settings::graph_display_name),
            folder: at,
            missing,
        };
        (missing || offered).then_some(graph)
    });
    listed.collect()
}

/// The texts of `graph`, those of pages first and the newest of a page before the others.
pub(crate) fn texts(data: &Path, graph: Elsewhere) -> ElsewhereTexts {
    let (mut pages, mut others) = (vec![], vec![]);
    let unreadable = |file: &Path| ElsewhereText {
        unreadable: Some(file.display().to_string()),
        ..Default::default()
    };
    for draft in tine_pagehost::kept_drafts(&data.join("drafts-v2").join(&graph.id)) {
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
    let mut boxes = vec![];
    for (file, kept) in crate::kept_text::files_of(data, &graph.id) {
        match kept {
            Some(kept) => boxes.push(kept),
            None => others.push(unreadable(&file)),
        }
    }
    boxes.sort_by_key(|kept| std::cmp::Reverse(kept.at));
    texts.extend(boxes.into_iter().map(|kept| ElsewhereText {
        place: kept.place,
        text: Some(kept.text),
        ..Default::default()
    }));
    texts.extend(others);
    ElsewhereTexts { graph, texts }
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
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let graphs = kept_elsewhere(app, state).await?;
    crate::state::off_ui(move || {
        let graphs = graphs.into_iter();
        Ok(graphs.map(|graph| texts(&data, graph)).collect())
    })
    .await
}

/// Whether the notice reminds of the texts kept under the name `id`, on this device.
#[tine_interface::command]
pub(crate) async fn remind_of_kept_elsewhere(
    id: String,
    on: bool,
    app: tauri::AppHandle,
) -> Result<(), String> {
    crate::state::off_ui(move || {
        crate::settings::update_settings(&app, |settings| set_reminder(settings, &id, on))
    })
    .await
}

#[cfg(test)]
#[path = "root_identity_elsewhere_tests.rs"]
mod tests;

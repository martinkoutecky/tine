//! Graph config edits. Each operation reads one Meta file and commits one guarded
//! create or replace; conflicts retry with fresh bytes at most four times.
//! File work: O(config.edn bytes) per attempt. Settings-only changes retain
//! parsed pages; publication may still enumerate names (reading page preambles)
//! and rebuild in-memory indexes. Changing a build-key field also re-reads and
//! re-parses the graph.
//! Errors are I/O errors; exhausted conflicts return WouldBlock. Callers need
//! no graph path, lock, or cache state.
//! A known config read problem needs no reread; fresh read failures carry the
//! same typed ConfigUnreadable family as the transaction guard.

use std::io;
use tine_base::format::Format;
use tine_engine::WriteEngine;

use tine_config::edit::{self, check_root};

use tine_engine::Content;
use tine_names::FileId;
use tine_store::io_error::config_unreadable;
use tine_store::{Area, FileRev, Store};

use tine_pagehost::host_write::Attempt;

fn config_id(store: &Store) -> io::Result<FileId> {
    store
        .file_id(Area::Meta, "config.edn")
        .map_err(std::io::Error::from)
}

fn read_config(store: &Store, id: &FileId) -> io::Result<Option<(String, FileRev)>> {
    match store.read_text(id) {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn update(store: &Store, edit: impl Fn(&str) -> io::Result<String>) -> io::Result<()> {
    if let Some(problem) = store.config().problem {
        return Err(config_unreadable(problem));
    }
    let id = config_id(store)?;
    Attempt::run(Attempt::CONFIG, |attempt| {
        let current = read_config(store, &id).map_err(|error| config_unreadable(error.into()))?;
        let text = current.as_ref().map_or("{}\n", |(text, _)| text);
        let next = edit(text)?;
        if next == text {
            return Ok(());
        }
        check_root(&next)?;
        let tx = store.transaction(None);
        let tx = match current {
            Some((_, rev)) => tx.replace(&id, rev, next.into_bytes()),
            None => tx.create(&id, Content::Bytes(next.into_bytes())),
        };
        attempt.commit(tx)
    })
}

/// One change to the favorites, as the user made it. The window never sends
/// its list, so a favorite another program added meanwhile stays.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FavoritesChange {
    /// Add `name` at the end; a name already there stays where it is.
    Add { name: String },
    /// Remove every entry spelled as one of `names`.
    Remove { names: Vec<String> },
    /// Move the first `name` before the first `before`, or to the end.
    Move {
        name: String,
        before: Option<String>,
    },
    /// Record `page` as the Favorites page. `:favorites` keeps its entries.
    StartPage { page: String },
    /// Copy the Favorites page's page names, in order, over `:favorites`.
    CopyPage,
}

impl FavoritesChange {
    /// Apply this change to `:favorites` (or `:tine/favorites-page`) as config.edn
    /// holds it now, and return the list it then holds. The value is replaced
    /// whatever its shape (vector, `nil`, …) or the key inserted into the
    /// top-level map; the rest of the file is preserved. One guarded write, none
    /// when nothing changes. Conflicts retry with fresh bytes up to four times,
    /// then `WouldBlock`; a missing config.edn is created. A file whose value or
    /// top-level form cannot be edited safely is refused (`InvalidData`).
    pub fn apply(&self, store: &Store) -> io::Result<Vec<String>> {
        let copied = match self {
            Self::CopyPage => {
                let page = store.config().config.favorites_page.clone();
                let whole = store.whole_graph()?;
                page.and_then(|page| whole.favorite_rows(&page))
            }
            _ => None,
        };
        let list = std::cell::RefCell::new(Vec::new());
        update(store, |content| {
            let before = tine_config::Config::parse(content).favorites;
            let mut names = before.clone();
            let mut page = None;
            match self {
                Self::Add { name } if names.contains(name) => {}
                Self::Add { name } => names.push(name.clone()),
                Self::Remove { names: gone } => names.retain(|name| !gone.contains(name)),
                Self::Move { name, before } => {
                    if let Some(from) = names.iter().position(|entry| entry == name) {
                        let entry = names.remove(from);
                        let to = (before.as_ref())
                            .and_then(|before| names.iter().position(|entry| entry == before));
                        names.insert(to.unwrap_or(names.len()), entry);
                    }
                }
                Self::StartPage { page: name } => page = Some(name.as_str()),
                Self::CopyPage => names = copied.clone().unwrap_or(names),
            }
            let next = if names == before && page.is_none() {
                content.to_owned()
            } else {
                edit::set_favorites(content, &names, page)?
            };
            *list.borrow_mut() = names;
            Ok(next)
        })?;
        Ok(list.into_inner())
    }
}

/// Set or clear the graph's Logseq `:default-home {:page "Name"}` value.
/// Sibling entries (including `:sidebar`) and unrelated bytes are preserved.
/// A malformed root or non-map `:default-home` is refused with InvalidData;
/// storage conflicts retry through the usual guarded config transaction.
/// Cost: O(config.edn bytes) per attempt, up to four attempts.
pub fn set_default_home_page(store: &Store, name: Option<&str>) -> io::Result<()> {
    update(store, |source| edit::set_default_home(source, name))
}

/// What a page rename (or an observed page-name change) does to
/// `config.edn`: the ONE answer for `:default-home`, `:favorites` and
/// `:tine/favorites-page` after it (CM step 2, census Q12). `write` is the
/// guarded replacement `(id, base rev, bytes)` when anything moved.
#[derive(Debug, Default)]
pub(crate) struct ConfigAfterRename {
    pub write: Option<(FileId, FileRev, Vec<u8>)>,
    /// The new home name, when home moved.
    pub home: Option<String>,
    /// The new favorites, when they changed.
    pub favorites: Option<FavoritesAfter>,
    /// Why a move the rename called for was not written (config.edn
    /// unreadable, or a value it cannot edit safely).
    pub skipped: Option<String>,
}

/// The favorites list and arrangement page name after a rename.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FavoritesAfter {
    /// `:favorites`, in order.
    pub names: Vec<String>,
    /// `:tine/favorites-page`, when the graph has one.
    pub page: Option<String>,
}

/// The favorites a rename carries, or `None` when it changes nothing.
/// `renamed` maps a stored name to its new name (model r6 O1: the namespace
/// prefix substitution, days pinned). OG `rename-page-aux` (page.cljs:507 at
/// 6e7afa8eb) moves a favorite with its page; Tine keeps its position and the
/// new spelling. Deliberate OG difference (FAV-MERGE, manager ruling
/// 2026-11-03): OG's `merge-pages!` drops the merged-away page's favorite
/// (`delete!` -> `unfavorite-page!`); here it moves to the survivor, because
/// a favorite is a link and a merge rewrites links. After a merge (`merged`:
/// the graph after it) the list keeps only the first entry of each thing it
/// opens (O8): an alias spelling and its page are one entry, as two spellings
/// of a day are; a plain rename drops none (Lean `favorites_rename`), and a
/// stored alias spelling is not a renamed name. O(favorites) resolutions.
pub(crate) fn favorites_after_rename(
    config: &tine_config::Config,
    renamed: &dyn Fn(&str) -> Option<String>,
    merged: Option<&tine_store::WholeGraph>,
) -> Option<FavoritesAfter> {
    let mut names: Vec<String> = config
        .favorites
        .iter()
        .map(|name| renamed(name).unwrap_or_else(|| name.clone()))
        .collect();
    let page = config
        .favorites_page
        .as_deref()
        .and_then(|page| renamed(page));
    // After a merge the one-entry rule covers the whole list, entries the
    // merge did not move too (Lean `favoritesAfter`).
    if let Some(graph) = merged {
        let known = graph.names();
        let mut seen = std::collections::BTreeSet::new();
        names.retain(|name| seen.insert(known.identity(name)));
    }
    if page.is_none() && names == config.favorites {
        return None;
    }
    Some(FavoritesAfter {
        names,
        page: page.or_else(|| config.favorites_page.clone()),
    })
}

/// The config.edn step a page rename carries (one guarded replacement, after
/// the page operation): home (OG `rename-page-aux`, page.cljs:491 at
/// 6e7afa8eb) via `home_renamed`, favorites via `renamed` (deduplicated after
/// a merge, `merged`). Nothing is written when config.edn is absent or
/// nothing moves. All of it or none (model r6 O8): a config.edn that cannot
/// be read, or any value of it that cannot be edited safely, leaves the whole
/// file unchanged and is reported in `skipped` ("pages done, settings not
/// updated"); it never blocks the rename (refusal scenario: external-editor
/// race / sync delivery, docs/contracts/config-live-reload.md).
pub(crate) fn config_after_rename(
    store: &Store,
    home_renamed: &dyn Fn(&str) -> Option<String>,
    renamed: &dyn Fn(&str) -> Option<String>,
    merged: bool,
) -> ConfigAfterRename {
    let Ok(id) = config_id(store) else {
        return ConfigAfterRename::default();
    };
    let (text, rev) = match read_config(store, &id) {
        Ok(Some(read)) => read,
        Ok(None) => return ConfigAfterRename::default(),
        Err(error) => {
            return ConfigAfterRename {
                skipped: Some(format!("config.edn could not be read: {error}")),
                ..Default::default()
            }
        }
    };
    let config = tine_config::Config::parse(&text);
    let graph = merged.then(|| store.whole_graph().ok()).flatten();
    let mut step = ConfigAfterRename::default();
    let mut next = text.clone();
    let mut apply = || -> io::Result<()> {
        if let Some(new) = config.default_home.as_deref().and_then(home_renamed) {
            let edited = edit::set_default_home(&next, Some(&new))?;
            if edited != next {
                next = edited;
                step.home = Some(new);
            }
        }
        if let Some(after) = favorites_after_rename(&config, renamed, graph.as_ref()) {
            let page = (after.page != config.favorites_page)
                .then_some(after.page.as_deref())
                .flatten();
            let edited = edit::set_favorites(&next, &after.names, page)?;
            if edited != next {
                next = edited;
                step.favorites = Some(after);
            }
        }
        Ok(())
    };
    if let Err(error) = apply() {
        return ConfigAfterRename {
            skipped: Some(error.to_string()),
            ..Default::default()
        };
    }
    if next != text {
        if let Err(error) = check_root(&next) {
            return ConfigAfterRename {
                skipped: Some(error.to_string()),
                ..Default::default()
            };
        }
        step.write = Some((id, rev, next.into_bytes()));
    }
    step
}

fn update_scalar(store: &Store, key: &str, value: &str) -> io::Result<()> {
    update(store, |content| edit::set_scalar(content, key, value))
}

fn bool_text(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

/// Persist the task workflow to `:preferred-workflow :todo`/`:now`.
pub fn set_preferred_workflow(store: &Store, wf: &str) -> io::Result<()> {
    let kw = if wf == "todo" { ":todo" } else { ":now" };
    update_scalar(store, ":preferred-workflow", kw)
}

/// Persist `:feature/enable-timetracking?`. OG treats an absent key as ON,
/// but writing the explicit boolean keeps the Settings toggle reversible.
pub fn set_timetracking_enabled(store: &Store, enabled: bool) -> io::Result<()> {
    update_scalar(store, ":feature/enable-timetracking?", bool_text(enabled))
}

/// Persist `:ui/show-brackets?`. OG treats an absent key as ON, but writing
/// the explicit boolean keeps the Settings toggle reversible.
pub fn set_show_brackets(store: &Store, enabled: bool) -> io::Result<()> {
    update_scalar(store, ":ui/show-brackets?", bool_text(enabled))
}

/// Persist `:ui/enable-tooltip?` (OG `config-handler/toggle-ui-enable-tooltip!`).
/// OG treats an absent key as ON, but writing the explicit boolean keeps the
/// Settings toggle reversible.
pub fn set_enable_tooltip(store: &Store, enabled: bool) -> io::Result<()> {
    update_scalar(store, ":ui/enable-tooltip?", bool_text(enabled))
}

/// Persist the document-mode escape hatch. OG declares the equivalent key in
/// `src/main/frontend/schema/handler/common_config.cljc:41` at `6e7afa8eb`.
pub fn set_doc_mode_enter_for_new_block(store: &Store, enabled: bool) -> io::Result<()> {
    update_scalar(
        store,
        ":shortcut/doc-mode-enter-for-new-block?",
        bool_text(enabled),
    )
}

/// Persist logical (Roam-like) outdenting. OG declares the equivalent key in
/// `src/main/frontend/schema/handler/common_config.cljc:83` at `6e7afa8eb`.
pub fn set_logical_outdenting(store: &Store, enabled: bool) -> io::Result<()> {
    update_scalar(store, ":editor/logical-outdenting?", bool_text(enabled))
}

/// Persist the one-time in-app Guide announcement flag, graph-locally.
pub fn set_guide_announced(store: &Store, announced: bool) -> io::Result<()> {
    update_scalar(store, ":tine/guide-announced?", bool_text(announced))
}

/// Persist the preferred format for new pages/journals as
/// `:preferred-format "Markdown"|"Org"` (the capitalized string OG uses),
/// replacing the whole existing value token (string or keyword).
pub fn set_preferred_format(store: &Store, fmt: Format) -> io::Result<()> {
    let val = match fmt {
        Format::Org => "\"Org\"",
        Format::Md => "\"Markdown\"",
    };
    update_scalar(store, ":preferred-format", val)
}

/// `:journal/page-title-format "<pattern>"` — the journal *display* title
/// format (e.g. `MMM do, yyyy`). Affects how journal dates render and how new
/// journal titles/`[[date]]` references are written; the on-disk file name
/// (governed by `:journal/file-name-format`, default `yyyy_MM_dd`) is left
/// untouched, so existing journal files keep working.
pub fn set_journal_page_title_format(store: &Store, fmt: &str) -> io::Result<()> {
    update_scalar(
        store,
        ":journal/page-title-format",
        &tine_base::edn::quote(fmt),
    )
}

/// Effective settings returned after writing an authored journal title pattern.
#[derive(serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JournalTitleSetting {
    journal_page_title_format: String,
    journal_title_format_refusal: Option<tine_config::JournalTitleFormatRefusal>,
    journal_config_diagnostics: Vec<String>,
}

/// Persist a journal title pattern and return the effective setting read back
/// from the graph's config. The graph's journal files stay in place.
pub fn store_journal_page_title_format(
    store: &Store,
    fmt: &str,
) -> io::Result<JournalTitleSetting> {
    set_journal_page_title_format(store, fmt)?;
    let config = store.config();
    Ok(JournalTitleSetting {
        journal_page_title_format: config.journal_format().title_format().to_owned(),
        journal_title_format_refusal: config.journal_title_format_refusal,
        journal_config_diagnostics: config.journal_config_diagnostics.clone(),
    })
}

/// Persist the new-journal default template as `:default-templates {:journals
/// "Name"}`. `Some` sets/replaces the `:journals` entry; `None` removes it.
/// Other keys in `:default-templates`, the rest of the file, and comments are
/// preserved. A non-map `:default-templates` value (`nil`) is replaced by a
/// map on `Some` and left alone on `None`.
pub fn set_default_journal_template(store: &Store, name: Option<&str>) -> io::Result<()> {
    update(store, |source| {
        edit::set_default_journal_template(source, name)
    })
}

/// Persist the first day of week to `:start-of-week N` (Logseq convention:
/// 0=Monday … 6=Sunday).
pub fn set_start_of_week(store: &Store, n: u32) -> io::Result<()> {
    update_scalar(store, ":start-of-week", &n.min(6).to_string())
}

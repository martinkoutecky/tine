//! The rename dialog's question (`rename_offer`): what renaming a page asks
//! of the user, answered by the rename's own planner (one guard, M-Q6: the
//! window never re-derives it); and the rename with the user's answer
//! (`rename_page_as`). Split from `pages.rs` along this seam
//! (CM step 2 batch 12, PARITY-CAMPAIGN §3).
use std::io;

use tine_names::rename::{select_source, TagUnion};
use tine_names::PageId;
use tine_pagehost::PageHost;
use tine_store::Store;

use super::rename_helpers::{
    self, released_alias_retarget, summarize_names, AliasEdit, Effect, Retarget,
};
use super::rename_plan::{name_of, plan_released_rename, plan_rename, RenameBlocked, RenameChoice};
use super::{error, existing, rename_page_after_inventory, rewrite_refusal, RenameReport};

/// What renaming `old` to `new` asks of the user, decided by the rename's own
/// planner (one guard: the dialog never re-derives it). See [`RenameOffer`].
/// Read-only: one [`Store::plan_view`] (a stat walk of graph text); the plan
/// and every dialog detail read that view. Cost: the walk plus the rename's
/// planning cost (O(P)); a merge adds the two files' reads for its tag union,
/// and an alias-held name the alias dialog's reads ([`alias_dialog`]).
pub fn rename_offer(
    store: &Store,
    old: &str,
    new: &str,
    expected_path: Option<&str>,
) -> io::Result<RenameOffer> {
    let [old, new] = [old, new].map(tine_base::key_fold::PageKey::trim);
    if new.is_empty() {
        let stem = expected_path.and_then(|path| std::path::Path::new(path).file_stem()?.to_str());
        return match stem {
            Some(stem) => Ok(RenameOffer::Untitled {
                name: tine_names::decode_page_name(stem, store.config().file_name_format),
            }),
            None => Err(error(io::ErrorKind::InvalidInput, "empty name")),
        };
    }
    if old.is_empty() {
        return Ok(RenameOffer::Rename);
    }
    let graph = store.plan_view()?;
    let planned = plan_rename(
        store,
        (*graph).clone(),
        old,
        new,
        expected_path,
        RenameChoice::Rename,
        #[cfg(test)]
        &|| {},
    );
    let blocked = match planned {
        Ok(_) => return Ok(RenameOffer::Rename),
        Err(e) => match RenameBlocked::of(&e) {
            Some(blocked) => blocked.clone(),
            None => return Err(e),
        },
    };
    let entry = |path: &str| {
        graph
            .inventory(tine_names::inventory::InventoryScope::File(&PageId::from(
                path.to_owned(),
            )))
            .0
            .first()
            .map(|entry| (entry.name.clone(), entry.is_journal))
    };
    Ok(match blocked {
        RenameBlocked::Taken { into } => {
            let (name, journal) = entry(&into).unwrap_or_else(|| (new.to_owned(), false));
            let tags = match if expected_path.is_some_and(|p| p.trim().is_empty()) {
                None
            } else {
                select_source(&graph.names(), old, expected_path).map_err(rewrite_refusal)?
            } {
                Some(source) => {
                    rename_helpers::tag_union(store, &PageId::from(into.clone()), &source)?
                }
                None => None,
            };
            RenameOffer::Merge {
                into,
                name,
                journal,
                tags,
            }
        }
        held @ RenameBlocked::AliasHeld { .. } => {
            RenameOffer::Alias(alias_dialog(store, &graph, old, new, expected_path, held)?)
        }
        day @ RenameBlocked::Day { .. } => day_move(store, &graph, old, new, expected_path, day)?,
        RenameBlocked::Contested { name, files } => contested(&graph, name, files),
        refused => RenameOffer::Refused {
            message: refused.to_string(),
            reason: refused,
        },
    })
}

/// The rename question's answer ([`rename_offer`]), serialized for the
/// window's dialog (`kind` tag, camelCase).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RenameOffer {
    /// Rename without asking (the name is free or the page's own).
    Rename,
    /// No new name was given: `name` is the one the file `expected_path` has
    /// without a title. Asked again with it.
    Untitled { name: String },
    /// The name is one other page's or journal day's: ask to merge into it
    /// (`into` its file, `name` its own name). `tags`: both files have a
    /// `tags::` line, which the window unites before the merge.
    Merge {
        into: String,
        name: String,
        journal: bool,
        tags: Option<TagUnion>,
    },
    /// Model r6 O3 refuses the name: it is only another page's alias. The
    /// alias dialog shows its component and the requests the model allows.
    Alias(AliasDialog),
    /// Model r6 O0/O2 refuses a day as a rename source; the window offers to
    /// move the day's notes to the typed name instead ([`DayMove`]).
    DayMove(DayMove),
    /// Several files claim `name` (O3, O4 contested): the window shows them
    /// and offers the file merge into the one the user keeps.
    /// `opens`: the file the name opens now.
    Contested {
        reason: RenameBlocked,
        message: String,
        name: String,
        files: Vec<String>,
        opens: Option<String>,
    },
    /// Refused before anything is written, with the reason to show.
    Refused {
        reason: RenameBlocked,
        message: String,
    },
}

/// The alias dialog: the typed name is only an alias (`reason`), opening
/// `opens`. The component is every page of the name's alias group (`InventoryScope::
/// AliasGroup`, the declarers and the pages linked to them through other
/// aliases, the source included when it is one) with its alias lines, and
/// the source. The requests offered, each with what it changes:
/// - `merges`: for each component page other than the source, the ordinary
///   request "rename the source to that page's name", whose answer is the
///   merge confirm (the dialog's button is that confirm); `mergesRefused`
///   names each component page whose merge the model refuses, and why.
/// - `own`: "use the name for this page": the ordinary edits that drop the
///   alias from every other declarer, then the plain rename to `alias`;
///   `ownRefused` says why it is not offered.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AliasDialog {
    /// The model's refusal of the typed request (O3), and its words.
    pub reason: RenameBlocked,
    pub message: String,
    pub opens: DialogPage,
    pub component: Vec<DialogPage>,
    pub source: DialogPage,
    pub merges: Vec<MergeChoice>,
    pub merges_refused: Vec<RefusedMerge>,
    pub own: Option<OwnChoice>,
    pub own_refused: Option<OwnRefusal>,
}

/// A day keeps its date, so renaming it offers to move its blocks to the
/// page `name` names, by the ordinary cross-page block move. The day keeps its
/// header (its `alias::` line included) and gains one `Moved to [[name]]`
/// block. Read-only; what the dialog shows:
/// - `into`: the existing page that receives the blocks (the merge is then an
///   explicit choice), or None: a new page `name`;
/// - `references`/`reference_count`: the pages whose links to the day keep
///   opening it (they do not follow the notes);
/// - `release` (MOA, `name` is the day's own alias): the alias edit made before
///   the move, so the new page can be opened, and put back by the move itself;
///   `retargeted`: the links to `name` that will open the new page.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DayMove {
    /// The model's refusal (`Day`, O0/O2) the move is offered instead of.
    pub reason: RenameBlocked,
    pub message: String,
    pub day: DialogPage,
    pub name: String,
    /// The destination is a journal day.
    pub journal: bool,
    pub into: Option<DialogPage>,
    /// The file the notes go to: `into`'s, or the file the new page is
    /// created as (the store's proposal, in the graph's preferred format).
    pub path: String,
    pub references: Vec<String>,
    pub reference_count: usize,
    pub release: Option<AliasEdit>,
    pub retargeted: Option<Retarget>,
}

/// A component page the source cannot be merged into, with the model's
/// refusal of that request.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RefusedMerge {
    pub name: String,
    pub path: String,
    pub reason: RenameBlocked,
}

/// One page of the alias component: its name, file (None for a name with
/// no file), kind and the aliases it declares.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DialogPage {
    pub name: String,
    pub path: Option<String>,
    pub journal: bool,
    pub aliases: Vec<String>,
}

/// The merge request the alias dialog offers: as [`RenameOffer::Merge`],
/// with what it changes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MergeChoice {
    pub into: String,
    pub name: String,
    pub journal: bool,
    pub tags: Option<TagUnion>,
    pub effect: Effect,
}

/// "Use the name for this page": the alias edits, then the rename's effect.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OwnChoice {
    pub edits: Vec<AliasEdit>,
    pub effect: Effect,
}

/// Why "use the name for this page" is not offered.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OwnRefusal {
    /// The rename after the edits would be refused for `reason`.
    Plan { reason: RenameBlocked },
    /// `page`'s alias line holding the name cannot be edited without losing
    /// other text (several lines hold it, its key repeats, or its value has
    /// text besides names): the user edits it.
    AliasLine { page: String, path: String },
    /// The rename after the edits would fail for a reason the dialog cannot
    /// word; the rename itself would report it.
    Other,
}

fn dialog_page(graph: &tine_store::WholeGraph, id: &PageId) -> DialogPage {
    let entry = graph
        .inventory(tine_names::inventory::InventoryScope::File(id))
        .0
        .first()
        .cloned();
    let aliases = graph
        .inventory(tine_names::inventory::InventoryScope::AliasesOf(id))
        .0
        .iter()
        .map(|entry| entry.name.clone())
        .collect();
    DialogPage {
        name: entry
            .as_ref()
            .map_or_else(|| id.as_str().to_owned(), |e| e.name.clone()),
        path: Some(id.as_str().to_owned()),
        journal: entry.is_some_and(|e| e.is_journal),
        aliases,
    }
}

/// Build the alias dialog for the refused request `old` → `new` (O3's
/// `held`: the alias, the page it opens and that page's file). Read-only:
/// the component from the alias-group inventory, each merge request's plan,
/// the released rename's plan ([`plan_released_rename`]), and one file read
/// per other declarer. Cost: one plan per component page other than the
/// source plus one, on the offer's view `graph` (no further walk),
/// O(declarers) file reads and each merge's tag reads.
fn alias_dialog(
    store: &Store,
    graph: &tine_store::WholeGraph,
    old: &str,
    new: &str,
    expected_path: Option<&str>,
    reason: RenameBlocked,
) -> io::Result<AliasDialog> {
    let RenameBlocked::AliasHeld {
        path: opens_path, ..
    } = reason.clone()
    else {
        unreachable!("the alias dialog answers O3's alias-held refusal only");
    };
    let owners = graph
        .resolve(&tine_names::persisted(new, tine_names::PageKind::Page))
        .alias_owners()
        .to_vec();
    let source_id = if expected_path.is_some_and(|p| p.trim().is_empty()) {
        None
    } else {
        select_source(&graph.names(), old, expected_path).map_err(rewrite_refusal)?
    };
    let source = match &source_id {
        Some(id) => dialog_page(graph, id),
        None => DialogPage {
            name: old.to_owned(),
            path: None,
            journal: false,
            aliases: Vec::new(),
        },
    };
    // The component: every file of the name's alias group (its declarers
    // included), once, by path.
    let mut ids: Vec<PageId> = graph
        .inventory(tine_names::inventory::InventoryScope::AliasGroup(new))
        .0
        .iter()
        .filter_map(|entry| entry.target.claimant().cloned())
        .chain(owners.iter().cloned())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let component: Vec<DialogPage> = ids.iter().map(|id| dialog_page(graph, id)).collect();
    let opens = component
        .iter()
        .find(|page| page.path.as_deref() == Some(opens_path.as_str()))
        .cloned()
        .unwrap_or_else(|| dialog_page(graph, &PageId::from(opens_path.clone())));
    // Choice 1, per component page: the ordinary request "rename the source
    // to that page's name", answered by merging into it. Planned exactly
    // (`MergeInto`) on the offer's view; a
    // merge the planner would not ask about (the name opens another file)
    // is no choice, as the rename's own question would not offer it.
    let (mut merges, mut merges_refused) = (Vec::new(), Vec::new());
    for target in component
        .iter()
        .filter(|page| page.path.is_some() && page.path != source.path)
    {
        let into = target.path.clone().unwrap_or_default();
        match plan_rename(
            store,
            graph.clone(),
            old,
            &target.name,
            expected_path,
            RenameChoice::MergeInto(&into),
            #[cfg(test)]
            &|| {},
        ) {
            Ok(plan) => {
                let tags = match &source_id {
                    Some(source) => {
                        rename_helpers::tag_union(store, &PageId::from(into.clone()), source)?
                    }
                    None => None,
                };
                let effect = rename_helpers::plan_effect(store, &plan, &target.name, &[])?;
                merges.push(MergeChoice {
                    into,
                    name: target.name.clone(),
                    journal: target.journal,
                    tags,
                    effect,
                });
            }
            Err(e) => match RenameBlocked::of(&e) {
                Some(reason) => merges_refused.push(RefusedMerge {
                    name: target.name.clone(),
                    path: into,
                    reason: reason.clone(),
                }),
                // Not offered: the merge's own refusal (O3 unasked, O4).
                None if super::RewriteBlocked::of(&e).is_some() => {}
                None => return Err(e),
            },
        }
    }
    // Choice 2: drop the alias from every other declarer, then rename.
    let mut edits = Vec::new();
    let mut own_refused = None;
    for id in owners.iter().filter(|id| Some(*id) != source_id.as_ref()) {
        match rename_helpers::alias_release(store, graph, id, new)? {
            Some(edit) => edits.push(edit),
            None => {
                own_refused = Some(OwnRefusal::AliasLine {
                    page: name_of(graph, id).unwrap_or_else(|| id.as_str().to_owned()),
                    path: id.as_str().to_owned(),
                });
                break;
            }
        }
    }
    let mut own = None;
    if own_refused.is_none() {
        match plan_released_rename(store, graph.clone(), old, new, expected_path) {
            Ok(plan) if !plan.unchanged => {
                let released: Vec<PageId> = edits
                    .iter()
                    .map(|edit| PageId::from(edit.path.as_str()))
                    .collect();
                let mut effect = rename_helpers::plan_effect(store, &plan, new, &released)?;
                for edit in &edits {
                    if !effect.pages.contains(&edit.page) {
                        effect.page_count += 1;
                        if effect.pages.len() < 8 {
                            effect.pages.push(edit.page.clone());
                        }
                    }
                }
                own = Some(OwnChoice { edits, effect });
            }
            Ok(_) => own_refused = Some(OwnRefusal::Other),
            Err(e) => {
                own_refused = Some(match RenameBlocked::of(&e) {
                    Some(reason) => OwnRefusal::Plan {
                        reason: reason.clone(),
                    },
                    None => OwnRefusal::Other,
                })
            }
        }
    }
    Ok(AliasDialog {
        message: reason.to_string(),
        reason,
        opens,
        component,
        source,
        merges,
        merges_refused,
        own,
        own_refused,
    })
}

/// The day move offer for the refused request `old` (a day) → `new`, or the
/// refusal that stays: the day has no file, `new` is the same day, or `new`
/// opens no single page the notes could go to. The destination is the store's
/// one name answer (`resolve`): a file (the receiving page; several files: the
/// contested dialog), the day's own alias (MOA: a new page), another page's
/// alias (the page it opens), or absent (a new page). Cost: two name
/// resolutions, one referrers lookup, and for MOA one file read.
fn day_move(
    store: &Store,
    graph: &tine_store::WholeGraph,
    old: &str,
    new: &str,
    expected_path: Option<&str>,
    reason: RenameBlocked,
) -> io::Result<RenameOffer> {
    let refused = |reason: RenameBlocked| RenameOffer::Refused {
        message: reason.to_string(),
        reason,
    };
    let days = store.config().config.journal_format();
    let same_day = days
        .parse_written(new)
        .is_some_and(|day| days.parse_written(old) == Some(day));
    let Some(day_id) =
        existing(graph.resolve(&tine_names::persisted(old, tine_names::PageKind::Journal)))
            .into_iter()
            .find(|id| expected_path.is_none_or(|path| id.as_str() == path))
    else {
        return Ok(refused(reason));
    };
    if same_day {
        return Ok(refused(reason));
    }
    let day = dialog_page(graph, &day_id);
    let mut release = None;
    let mut retargeted = None;
    let mut path = None;
    let resolved_new = graph.resolve(&tine_names::persisted(new, tine_names::PageKind::Page));
    let into = if let Some(id) = resolved_new.claimant() {
        let others = resolved_new.alternates();
        if !others.is_empty() {
            let mut files: Vec<String> = std::iter::once(id)
                .chain(others.iter())
                .map(|id| id.as_str().to_owned())
                .collect();
            files.sort_unstable();
            return Ok(contested(graph, new.to_owned(), files));
        }
        if *id == day_id {
            return Ok(refused(reason));
        }
        Some(dialog_page(graph, id))
    } else if resolved_new.is_alias() {
        let owners = resolved_new.alias_owners();
        match resolved_new.file() {
            // MOA: the day's own alias becomes a page; the day keeps the line.
            Some(first) if *first == day_id => {
                if owners.len() > 1 {
                    let other = &owners[1];
                    return Ok(refused(RenameBlocked::AliasHeld {
                        alias: new.to_owned(),
                        page: name_of(graph, other).unwrap_or_else(|| other.as_str().to_owned()),
                        path: other.as_str().to_owned(),
                    }));
                }
                match rename_helpers::alias_release(store, graph, &day_id, new)? {
                    Some(edit) => release = Some(edit),
                    None => return Ok(refused(reason)),
                }
                retargeted = released_alias_retarget(graph, new, &day_id);
                None
            }
            Some(first) => Some(dialog_page(graph, first)),
            None => None,
        }
    } else if let Some(proposal) = resolved_new.proposal() {
        path = Some(proposal.path().as_str().to_owned());
        None
    } else {
        None
    };
    let journal = into
        .as_ref()
        .map_or_else(|| days.parse_written(new).is_some(), |page| page.journal);
    let path = into
        .as_ref()
        .and_then(|page| page.path.clone())
        .or(path)
        .unwrap_or_else(|| {
            let op = match days.parse_written(new) {
                Some(d) if journal => tine_names::ProposalOp::Day(tine_names::Day::from_date(d)),
                _ if journal => tine_names::ProposalOp::UndatedJournal(new),
                _ => tine_names::ProposalOp::Page(new),
            };
            tine_names::propose(&graph.config().config, &days, op)
                .path()
                .as_str()
                .to_owned()
        });
    let mut referrers = graph.explicit_referrers(graph.name_owners(&day.name).spellings());
    referrers.retain(|id| *id != day_id);
    let (references, reference_count) = summarize_names(
        referrers
            .iter()
            .map(|id| name_of(graph, id).unwrap_or_else(|| id.as_str().to_owned())),
    );
    Ok(RenameOffer::DayMove(DayMove {
        journal,
        path,
        name: into
            .as_ref()
            .map_or_else(|| new.to_owned(), |page| page.name.clone()),
        message: reason.to_string(),
        reason,
        day,
        into,
        references,
        reference_count,
        release,
        retargeted,
    }))
}

/// The contested dialog's answer: the claiming files and the one `name`
/// opens now. Cost: one name resolution.
fn contested(graph: &tine_store::WholeGraph, name: String, files: Vec<String>) -> RenameOffer {
    let opens = graph
        .resolve(&tine_names::persisted(&name, tine_names::PageKind::Page))
        .claimant()
        .map(|id| id.as_str().to_owned());
    let reason = RenameBlocked::Contested {
        name: name.clone(),
        files: files.clone(),
    };
    RenameOffer::Contested {
        message: reason.to_string(),
        reason,
        name,
        files,
        opens,
    }
}

/// [`super::rename_or_merge_page`] with the user's answer to the rename question
/// ([`rename_offer`]) as a [`RenameChoice`]. Planner, file-context, check and
/// realization refusals retain their types inside the returned I/O error.
/// `unsaved_keys` names window drafts by host key. Admission protects each
/// key, its current entry and any participant whose path equals the key.
#[allow(clippy::too_many_arguments)]
pub fn rename_page_as(
    store: &Store,
    host: &PageHost,
    old: &str,
    new: &str,
    expected_path: Option<&str>,
    choice: RenameChoice<'_>,
    unsaved_paths: &[String],
    unsaved_keys: &[String],
) -> io::Result<RenameReport> {
    rename_page_after_inventory(
        store,
        host,
        old,
        new,
        expected_path,
        choice,
        unsaved_paths,
        unsaved_keys,
        None,
        #[cfg(test)]
        || {},
    )
}

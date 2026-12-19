//! Rename dialog helpers: header member union, alias-line release, and the
//! single-answerer preview/retarget effect planner (`plan_effects`) over
//! `WholeGraph` and `tine_names::Claims::simulate_owners`.
use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;
use tine_store::io_error::store_error;

use tine_base::format::Format;
use tine_base::key_fold::{page_key, PageKey};
use tine_names::cm_check;
use tine_names::rename::{merge_members, release_alias_line, Substitution, TagUnion};
use tine_names::PageId;
use tine_store::{query_rename_macros as qm, Store, WholeGraph};

use super::rename_plan::{name_of, RenamePlan};

/// How many page names an effect or reference list displays; `*_count` carries
/// the full total.
pub const LISTED_EFFECT_NAMES: usize = 8;

/// What one request changes, from its plan: the pages whose text changes
/// (the moved or merged files and the pages whose links are rewritten), and
/// the links that open another page with their text unchanged.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub pages: Vec<String>,
    pub page_count: usize,
    pub retargeted: Vec<Retarget>,
}

/// Links to `name` in `pages` open `after` instead of `before`; their text
/// stays.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Retarget {
    pub name: String,
    pub before: String,
    pub after: String,
    pub pages: Vec<String>,
    pub page_count: usize,
}

/// One page edit of the alias dialog's "use the name for this page": the
/// `key` line of `page` drops the alias, reading `after` (None: the line
/// goes). `before` is the line's value as the file has it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AliasEdit {
    pub page: String,
    pub path: String,
    pub journal: bool,
    pub key: String,
    pub before: String,
    pub after: Option<String>,
}

fn read_text(store: &Store, id: &PageId) -> io::Result<Option<String>> {
    match store.read(&id.file(), Some(tine_store::PARSE_INPUT_MAX_BYTES)) {
        Ok((bytes, _)) => Ok(String::from_utf8(bytes).ok()),
        Err(tine_store::StoreError::NotFound(_)) => Ok(None),
        Err(e) => Err(store_error(e)),
    }
}

fn is_org(id: &PageId) -> bool {
    Format::from_path(id.as_str().as_ref()) == Format::Org
}

fn name_or_id(graph: &WholeGraph, id: &PageId) -> String {
    name_of(graph, id).unwrap_or_else(|| id.as_str().to_owned())
}

/// Cap a list of displayed page names to [`LISTED_EFFECT_NAMES`] while counting
/// all of them.
pub(super) fn summarize_names(shown: impl Iterator<Item = String>) -> (Vec<String>, usize) {
    let mut count = 0;
    let mut listed = Vec::new();
    for name in shown {
        count += 1;
        if listed.len() < LISTED_EFFECT_NAMES {
            listed.push(name);
        }
    }
    (listed, count)
}

/// D-20261116-TAGH: when both merged files have a `tags::` line, delegate the
/// K33 union to `tine_names::rename::merge_members`.
pub(super) fn tag_union(
    store: &Store,
    survivor: &PageId,
    source: &PageId,
) -> io::Result<Option<TagUnion>> {
    let org = is_org(survivor);
    if org != is_org(source) {
        return Ok(None);
    }
    let (Some(kept), Some(gone)) = (read_text(store, survivor)?, read_text(store, source)?) else {
        return Ok(None);
    };
    Ok(merge_members(&kept, &gone, org))
}

/// Drop `alias` from one declaring page's header line via
/// `tine_names::rename::release_alias_line`.
pub(super) fn alias_release(
    store: &Store,
    graph: &WholeGraph,
    declarer: &PageId,
    alias: &str,
) -> io::Result<Option<AliasEdit>> {
    let Some(text) = read_text(store, declarer)? else {
        return Ok(None);
    };
    let Some(edit) = release_alias_line(&text, is_org(declarer), alias) else {
        return Ok(None);
    };
    let entry = graph
        .inventory(tine_store::InventoryScope::File(declarer))
        .0
        .first()
        .cloned();
    Ok(entry.map(|entry| AliasEdit {
        page: entry.name,
        path: declarer.as_str().to_owned(),
        journal: entry.is_journal,
        key: edit.key,
        before: edit.before,
        after: edit.after,
    }))
}

#[cfg(test)]
thread_local! {
    /// Files whose non-alias sites were read and parsed on this thread.
    static SITE_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn cached_sites<'a>(
    cache: &'a mut HashMap<PageId, (HashSet<String>, bool)>,
    store: &Store,
    plan: &RenamePlan,
    id: &PageId,
) -> io::Result<&'a (HashSet<String>, bool)> {
    match cache.entry(id.clone()) {
        Entry::Occupied(entry) => Ok(entry.into_mut()),
        Entry::Vacant(entry) => {
            #[cfg(test)]
            SITE_READS.with(|n| n.set(n.get() + 1));
            let mut keys = HashSet::new();
            let mut skipped = false;
            if let Some(text) = read_text(store, id)? {
                skipped = plan.skips(id, &text);
                let format = Format::from_path(id.as_str().as_ref());
                let content = cm_check::observe(&text, format, plan.config.file_name_format, qm());
                let headers = (content.header.iter())
                    .filter(|header| header.role != cm_check::HeaderRole::Aliases)
                    .map(|header| &header.text);
                for atom in headers
                    .chain(content.blocks.iter().map(|block| &block.body))
                    .flatten()
                {
                    match atom {
                        cm_check::Atom::Text(_) => {}
                        cm_check::Atom::Site(s) => site_keys(s, &mut keys),
                        cm_check::Atom::Title(s, parts) => {
                            site_keys(s, &mut keys);
                            for part in parts {
                                if let cm_check::Part::Site(s) = part {
                                    site_keys(s, &mut keys);
                                }
                            }
                        }
                    }
                }
            }
            Ok(entry.insert((keys, skipped)))
        }
    }
}

/// Compute the complete preview [`Effect`] of `plan`: the changed pages and
/// every link retarget produced by overlaying dropped, moved, respelled and
/// released claims onto the same `tine_names::Claims::simulate_owners` resolver.
pub(super) fn plan_effect(
    store: &Store,
    plan: &RenamePlan,
    typed: &str,
    released: &[PageId],
) -> io::Result<Effect> {
    let retargeted = compute_retargets(store, plan, typed, released)?;
    let mut ids: Vec<&PageId> = plan
        .moves
        .keys()
        .chain(&plan.candidates)
        .chain(&plan.moved_titles_to_rebind)
        .chain(plan.merge.as_ref().into_iter().flat_map(|(a, b)| [a, b]))
        .collect();
    ids.sort_unstable_by(|a, b| a.as_str().cmp(b.as_str()));
    ids.dedup();
    let (pages, page_count) =
        summarize_names(ids.into_iter().map(|id| name_or_id(&plan.graph, id)));
    Ok(Effect {
        pages,
        page_count,
        retargeted,
    })
}

fn compute_retargets(
    store: &Store,
    plan: &RenamePlan,
    typed: &str,
    released: &[PageId],
) -> io::Result<Vec<Retarget>> {
    let graph = &plan.graph;
    let subst = Substitution::from_borrowed(&plan.lookup, None);
    let (source, survivor) = plan.merge.as_ref().map(|(a, b)| (a, b)).unzip();
    let moved = |id: &PageId| plan.moves.get(id).map(|to| PageId::from(to.as_str()));
    let lands = |id: &PageId| match survivor.filter(|_| Some(id) == source) {
        Some(survivor) => survivor.clone(),
        None => moved(id).unwrap_or_else(|| id.clone()),
    };
    let shown = |id: &PageId| {
        plan.renamed
            .iter()
            .find(|p| {
                p.path
                    .as_deref()
                    .is_some_and(|path| moved(&PageId::from(path)).as_ref() == Some(id))
            })
            .map_or_else(|| name_or_id(graph, id), |page| page.to.clone())
    };
    let gained: Vec<(&str, PageId)> = plan
        .renamed
        .iter()
        .filter_map(|page| {
            Some((
                page.to.as_str(),
                moved(&PageId::from(page.path.as_deref()?))?,
            ))
        })
        .collect();
    let mut given: HashMap<PageKey, Vec<&str>> = HashMap::new();
    for page in &plan.renamed {
        given
            .entry(page_key(&page.to))
            .or_default()
            .push(&page.from);
    }
    let affected: Vec<String> = plan
        .moves
        .keys()
        .chain(source)
        .flat_map(|id| {
            graph
                .inventory(tine_store::InventoryScope::AliasesOf(id))
                .0
                .iter()
                .map(|entry| entry.name.clone())
                .collect::<Vec<_>>()
        })
        .chain(plan.renamed.iter().map(|page| page.to.clone()))
        .chain((!released.is_empty()).then(|| typed.to_owned()))
        .collect();
    let (mut seen, mut rows, mut site_cache) = (HashSet::new(), Vec::new(), HashMap::new());
    for name in affected {
        if subst.map_name(&name).is_some() {
            continue;
        }
        let before = graph.name_owners(&name);
        if !seen.insert(before.spellings()[0].clone()) {
            continue;
        }
        let mut after = before.clone();
        after.retain_claimants(|entry| {
            entry
                .rel_path
                .as_ref()
                .is_none_or(|id| !plan.moves.contains_key(id) && Some(id) != source)
        });
        let name_key = page_key(&name);
        for (to, id) in gained.iter().filter(|(to, _)| page_key(to) == name_key) {
            after.add_moved_page_claim((*to).to_owned(), id.clone());
        }
        let dropped = name_key == page_key(typed);
        let mut respelled = Vec::new();
        for from in given.get(&name_key).into_iter().flatten() {
            for id in graph.name_owners(from).declarers() {
                if !cached_sites(&mut site_cache, store, plan, id)?.1 {
                    respelled.push(id.clone());
                }
            }
        }
        after.retain_declarers(|id| !(dropped && released.contains(id)));
        for id in respelled {
            after.add_declarer(id);
        }
        after.remap_declarers(|id| lands(id));
        let Some(was) = before.opens() else {
            continue;
        };
        let will = after.opens();
        if will.is_some_and(|will| moved(was).as_ref().unwrap_or(was) == will) {
            continue;
        }
        let mut pages = BTreeSet::new();
        for id in graph.explicit_referrers(before.spellings()) {
            let declares = before.declarers().contains(&id) || Some(&id) == source;
            if !declares || {
                let (keys, _) = cached_sites(&mut site_cache, store, plan, &id)?;
                before.spellings().iter().any(|k| keys.contains(k))
            } {
                pages.insert(lands(&id));
            }
        }
        let (listed, page_count) = summarize_names(pages.iter().map(shown));
        if page_count > 0 {
            rows.push(Retarget {
                before: name_or_id(graph, was),
                after: will.map_or_else(|| name.clone(), shown),
                name,
                pages: listed,
                page_count,
            });
        }
    }
    Ok(rows)
}

/// The day move's released-alias retarget row (D-20261111-MOA).
pub(super) fn released_alias_retarget(
    graph: &WholeGraph,
    name: &str,
    day: &PageId,
) -> Option<Retarget> {
    let before = graph.name_owners(name);
    if before.opens() != Some(day) {
        return None;
    }
    let mut referrers = graph.explicit_referrers(before.spellings());
    referrers.retain(|id| id != day);
    let (pages, page_count) = summarize_names(referrers.iter().map(|id| name_or_id(graph, id)));
    (page_count > 0).then(|| Retarget {
        name: name.to_owned(),
        before: name_or_id(graph, day),
        after: name.to_owned(),
        pages,
        page_count,
    })
}

/// A site's page key and those of the sites the parser reads inside it.
fn site_keys(site: &cm_check::Site, keys: &mut HashSet<String>) {
    keys.insert(tine_names::page_key(&site.name).into_string());
    for (_, inner) in &site.inner {
        site_keys(inner, keys);
    }
}

#[cfg(test)]
mod tests {
    use crate::pages::{rename_offer, RenameOffer};

    fn store(files: &[(String, String)]) -> (tempfile::TempDir, tine_store::Store) {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("pages")).unwrap();
        for (rel, body) in files {
            std::fs::write(root.path().join(rel), body).unwrap();
        }
        let store = tine_store::Store::open(root.path(), Default::default())
            .unwrap()
            .0;
        (root, store)
    }

    /// PC-1 (review of 0a3d95eae, finding 3): the alias dialog reads and
    /// parses each declaring file once, however many of its aliases the
    /// request moves: N aliases on the source once cost N rereads and
    /// parses (69/261/1,029 outline reads at 32/128/512).
    #[test]
    fn the_dialogs_site_reads_are_per_file_not_per_alias() {
        let mut reads = Vec::new();
        for n in [32, 128, 512] {
            let aliases: Vec<String> = (0..n).map(|i| format!("A{i}")).collect();
            let (_root, store) = store(&[
                (
                    "pages/Source.md".into(),
                    format!("alias:: {}\n\n- s\n", aliases.join(", ")),
                ),
                ("pages/Z.md".into(), "alias:: ML\n\n- z\n".into()),
            ]);
            super::SITE_READS.with(|c| c.set(0));
            let RenameOffer::Alias(dialog) = rename_offer(&store, "Source", "ML", None).unwrap()
            else {
                panic!("the alias dialog");
            };
            assert_eq!(dialog.merges.len(), 1);
            assert!(dialog.own.is_some());
            reads.push(super::SITE_READS.with(|c| c.get()));
            store.close();
        }
        // The source, once per request (its merge and "use the name").
        assert_eq!(reads, [2, 2, 2], "site reads at 32/128/512 aliases");
    }

    /// PC-2, PC-4 (review of 0a3d95eae, finding 4): one graph-wide stamp
    /// walk per dialog, the typed request's own, whatever the number of merge
    /// choices (each choice once asked the whole rename question again).
    #[test]
    fn the_dialog_walks_the_graph_once_for_any_number_of_merge_choices() {
        if tine_store::test_binary::isolated_cost_case(concat!(
            module_path!(),
            "::the_dialog_walks_the_graph_once_for_any_number_of_merge_choices"
        )) {
            return;
        }

        let mut walks = Vec::new();
        for c in [1, 4, 16] {
            let mut files: Vec<(String, String)> = (0..c)
                .map(|i| {
                    (
                        format!("pages/P{i:02}.md"),
                        "alias:: ML\n\n- p\n".to_owned(),
                    )
                })
                .collect();
            files.push(("pages/Source.md".into(), "- s\n".into()));
            let (_root, store) = store(&files);
            // Count from Ready: the launch's own listing is not the dialog's.
            store.plan_view().unwrap();
            tine_base::cost_counters::reset();
            let RenameOffer::Alias(dialog) = rename_offer(&store, "Source", "ML", None).unwrap()
            else {
                panic!("the alias dialog");
            };
            assert_eq!(dialog.merges.len(), c, "{:?}", dialog.merges_refused);
            // One walk stamps each text file once: the choices and Source.
            walks.push(tine_base::cost_counters::snapshot().listing_stamps);
            store.close();
        }
        assert_eq!(
            walks,
            [2, 5, 17],
            "one walk of 2/5/17 files for 1/4/16 merge choices"
        );
    }
}

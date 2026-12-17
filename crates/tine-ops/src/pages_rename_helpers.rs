//! Thin store/I/O adapter for rename dialog helpers (D-20261115-HELP,
//! D-20261116-TAGH). All member union, alias-line release, retarget overlay,
//! and effect calculation logic lives in `tine_names::rename`.
use std::collections::HashSet;
use std::io;
use tine_store::io_error::store_error;

use tine_base::format::Format;
use tine_core::cm_check;
use tine_names::rename::{
    merge_members, plan_effects, release_alias_line, released_alias_retarget, summarize_names,
    FileSiteSummary, PlanEffectsInput, PlannedIdentity, RenameGraphFacts, Substitution,
};
use tine_names::PageId;
use tine_store::{Store, WholeGraph};

use super::rename_plan::{name_of, RenamePlan};

pub(crate) use tine_names::rename::{Effect, Retarget, TagUnion};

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

struct PlanFacts<'a> {
    store: &'a Store,
    plan: &'a RenamePlan,
}

impl RenameGraphFacts for PlanFacts<'_> {
    fn name_of(&self, id: &PageId) -> Option<String> {
        name_of(&self.plan.graph, id)
    }

    fn aliases_of(&self, id: &PageId) -> Vec<String> {
        self.plan
            .graph
            .inventory(tine_store::InventoryScope::AliasesOf(id))
            .0
            .iter()
            .map(|entry| entry.name.clone())
            .collect()
    }

    fn explicit_referrers(&self, spellings: &[String]) -> Vec<PageId> {
        self.plan.graph.explicit_referrers(spellings)
    }

    fn file_sites(&mut self, id: &PageId) -> io::Result<FileSiteSummary> {
        #[cfg(test)]
        SITE_READS.with(|n| n.set(n.get() + 1));
        let mut keys = HashSet::new();
        let mut skipped = false;
        if let Some(text) = read_text(self.store, id)? {
            skipped = self.plan.skips(id, &text);
            let format = Format::from_path(id.as_str().as_ref());
            let content = cm_check::observe(&text, format, self.plan.config.file_name_format);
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
        Ok(FileSiteSummary { keys, skipped })
    }
}

struct DayGraphFacts<'a> {
    graph: &'a WholeGraph,
}

impl RenameGraphFacts for DayGraphFacts<'_> {
    fn name_of(&self, id: &PageId) -> Option<String> {
        name_of(self.graph, id)
    }

    fn aliases_of(&self, id: &PageId) -> Vec<String> {
        self.graph
            .inventory(tine_store::InventoryScope::AliasesOf(id))
            .0
            .iter()
            .map(|entry| entry.name.clone())
            .collect()
    }

    fn explicit_referrers(&self, spellings: &[String]) -> Vec<PageId> {
        self.graph.explicit_referrers(spellings)
    }

    fn file_sites(&mut self, _id: &PageId) -> io::Result<FileSiteSummary> {
        Ok(FileSiteSummary::default())
    }
}

/// Compute the complete preview [`Effect`] of `plan` via
/// `tine_names::rename::plan_effects`.
pub(super) fn plan_effect(
    store: &Store,
    plan: &RenamePlan,
    typed: &str,
    released: &[PageId],
) -> io::Result<Effect> {
    let substitution = Substitution::from_keyed(
        plan.lookup.clone(),
        plan.config.file_name_format,
        Some(&plan.days),
    );
    let renamed: Vec<PlannedIdentity<'_>> = plan
        .renamed
        .iter()
        .map(|page| PlannedIdentity {
            from: &page.from,
            to: &page.to,
            path: page.path.as_deref(),
        })
        .collect();
    let input = PlanEffectsInput {
        moves: &plan.moves,
        candidates: &plan.candidates,
        moved_titles_to_rebind: &plan.moved_titles_to_rebind,
        merge: plan.merge.as_ref().map(|(a, b)| (a, b)),
        renamed: &renamed,
        substitution: &substitution,
    };
    let mut facts = PlanFacts { store, plan };
    plan_effects(&plan.graph.names(), &input, typed, released, &mut facts)
}

/// The day move's released-alias retarget row via
/// `tine_names::rename::released_alias_retarget`.
pub(super) fn day_released_retarget(
    graph: &WholeGraph,
    name: &str,
    day: &PageId,
) -> Option<Retarget> {
    let facts = DayGraphFacts { graph };
    released_alias_retarget(&graph.names(), name, day, &facts)
}

/// A site's page key and those of the sites the parser reads inside it.
fn site_keys(site: &cm_check::Site, keys: &mut HashSet<String>) {
    keys.insert(tine_names::page_key(&site.name).into_string());
    for (_, inner) in &site.inner {
        site_keys(inner, keys);
    }
}

pub(super) fn names(shown: impl Iterator<Item = String>) -> (Vec<String>, usize) {
    summarize_names(shown)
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

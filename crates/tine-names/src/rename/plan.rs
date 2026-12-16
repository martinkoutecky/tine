//! Pure rename effects and retarget preview over `Claims` overlays (T13).
//! Consumes captured graph facts without depending on `tine-store`.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;

use tine_base::key_fold::{page_key, PageKey};

use crate::identity::{FileId, PageId};
use crate::target::Inventory;

use super::Substitution;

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

/// Per-file site summary outside alias declarations, read and cached once per
/// declaring file.
#[derive(Debug, Clone, Default)]
pub struct FileSiteSummary {
    pub keys: HashSet<String>,
    pub skipped: bool,
}

/// One renamed page identity from a plan, projected for pure effect analysis.
#[derive(Debug, Clone, Copy)]
pub struct PlannedIdentity<'a> {
    pub from: &'a str,
    pub to: &'a str,
    pub path: Option<&'a str>,
}

/// Pure inputs captured from a rename plan for effect & retarget evaluation.
pub struct PlanEffectsInput<'a> {
    pub moves: &'a HashMap<PageId, FileId>,
    pub candidates: &'a [PageId],
    pub moved_titles_to_rebind: &'a HashSet<PageId>,
    pub merge: Option<(&'a PageId, &'a PageId)>,
    pub renamed: &'a [PlannedIdentity<'a>],
    pub substitution: &'a Substitution<'a>,
}

/// Pure fact source supplied by the caller (`tine-ops`) without leaking store
/// types into `tine-names`.
pub trait RenameGraphFacts {
    fn name_of(&self, id: &PageId) -> Option<String>;
    fn aliases_of(&self, id: &PageId) -> Vec<String>;
    fn explicit_referrers(&self, spellings: &[String]) -> Vec<PageId>;
    fn file_sites(&mut self, id: &PageId) -> io::Result<FileSiteSummary>;
}

fn simulate_owners_in(claims: &crate::claims::Claims, name: &str) -> crate::claims::ClaimsOverlay {
    let format = claims.format();
    claims.simulate_owners(name, |day, lookup| {
        std::iter::once(lookup.to_owned())
            .chain(format.spellings(day))
            .map(|spelling| page_key(&spelling).into_string())
            .collect()
    })
}

/// Cap a list of displayed page names to [`LISTED_EFFECT_NAMES`] while counting
/// all of them.
pub fn summarize_names(shown: impl Iterator<Item = String>) -> (Vec<String>, usize) {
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

/// Compute the complete [`Effect`] of a planned rename or merge: the changed
/// pages and every link retarget produced by overlaying dropped, moved,
/// respelled and released claims onto the same [`Inventory`] resolver (T13).
pub fn plan_effects(
    inventory: &Inventory<'_>,
    plan: &PlanEffectsInput<'_>,
    typed: &str,
    released: &[PageId],
    facts: &mut impl RenameGraphFacts,
) -> io::Result<Effect> {
    let retargeted = compute_retargets(inventory, plan, typed, released, facts)?;
    let mut ids: Vec<&PageId> = plan
        .moves
        .keys()
        .chain(plan.candidates.iter())
        .chain(plan.moved_titles_to_rebind.iter())
        .chain(plan.merge.iter().flat_map(|(a, b)| [*a, *b]))
        .collect();
    ids.sort_unstable_by(|a, b| a.as_str().cmp(b.as_str()));
    ids.dedup();
    let shown = ids
        .into_iter()
        .map(|id| facts.name_of(id).unwrap_or_else(|| id.as_str().to_owned()));
    let (pages, page_count) = summarize_names(shown);
    Ok(Effect {
        pages,
        page_count,
        retargeted,
    })
}

fn compute_retargets(
    inventory: &Inventory<'_>,
    plan: &PlanEffectsInput<'_>,
    typed: &str,
    released: &[PageId],
    facts: &mut impl RenameGraphFacts,
) -> io::Result<Vec<Retarget>> {
    let claims = inventory.claims();
    let (source, survivor) = match plan.merge {
        Some((source, survivor)) => (Some(source), Some(survivor)),
        None => (None, None),
    };
    let moved = |id: &PageId| plan.moves.get(id).map(|to| PageId::from(to.as_str()));
    let lands = |id: &PageId| match survivor.filter(|_| Some(id) == source) {
        Some(survivor) => survivor.clone(),
        None => moved(id).unwrap_or_else(|| id.clone()),
    };
    let shown = |id: &PageId, facts: &dyn RenameGraphFacts| {
        let renamed = plan.renamed.iter().find(|page| {
            page.path
                .is_some_and(|path| moved(&PageId::from(path)).as_ref() == Some(id))
        });
        renamed.map_or_else(
            || facts.name_of(id).unwrap_or_else(|| id.as_str().to_owned()),
            |page| page.to.to_owned(),
        )
    };
    let gained: Vec<(&str, PageId)> = plan
        .renamed
        .iter()
        .filter_map(|page| Some((page.to, moved(&PageId::from(page.path?))?)))
        .collect();
    let mut given: HashMap<PageKey, Vec<&str>> = HashMap::new();
    for page in plan.renamed {
        given.entry(page_key(page.to)).or_default().push(page.from);
    }
    let affected: Vec<String> = plan
        .moves
        .keys()
        .chain(source)
        .flat_map(|id| facts.aliases_of(id))
        .chain(plan.renamed.iter().map(|page| page.to.to_owned()))
        .chain((!released.is_empty()).then(|| typed.to_owned()))
        .collect();
    let (mut seen, mut rows, mut site_cache): (
        HashSet<String>,
        Vec<Retarget>,
        HashMap<PageId, FileSiteSummary>,
    ) = (HashSet::new(), Vec::new(), HashMap::new());
    for name in affected {
        if plan.substitution.map_name(&name).is_some() {
            continue;
        }
        let before = simulate_owners_in(claims, &name);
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
            let from_owners = simulate_owners_in(claims, from);
            for id in from_owners.declarers() {
                let summary = cached_sites(&mut site_cache, facts, id)?;
                if !summary.skipped {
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
        // A moved page is the same page; a merged source is not.
        if will.is_some_and(|will| moved(was).as_ref().unwrap_or(was) == will) {
            continue;
        }
        let mut pages = BTreeSet::new();
        for id in facts.explicit_referrers(before.spellings()) {
            let declares = before.declarers().contains(&id) || Some(&id) == source;
            if !declares || {
                let summary = cached_sites(&mut site_cache, facts, &id)?;
                before
                    .spellings()
                    .iter()
                    .any(|key| summary.keys.contains(key))
            } {
                pages.insert(lands(&id));
            }
        }
        let (listed, page_count) = summarize_names(pages.iter().map(|id| shown(id, facts)));
        if page_count > 0 {
            rows.push(Retarget {
                before: facts
                    .name_of(was)
                    .unwrap_or_else(|| was.as_str().to_owned()),
                after: will.map_or_else(|| name.clone(), |id| shown(id, facts)),
                name,
                pages: listed,
                page_count,
            });
        }
    }
    Ok(rows)
}

fn cached_sites<'a>(
    cache: &'a mut HashMap<PageId, FileSiteSummary>,
    facts: &mut impl RenameGraphFacts,
    id: &PageId,
) -> io::Result<&'a FileSiteSummary> {
    if !cache.contains_key(id) {
        let summary = facts.file_sites(id)?;
        cache.insert(id.clone(), summary);
    }
    Ok(&cache[id])
}

/// The day move's released-alias retarget row (D-20261111-MOA): `name` is
/// declared by `day` alone, and releasing it stops links to `name` from opening
/// the day. Uses the same [`Claims::simulate_owners`] rule as [`plan_effects`].
pub fn released_alias_retarget(
    inventory: &Inventory<'_>,
    name: &str,
    day: &PageId,
    facts: &impl RenameGraphFacts,
) -> Option<Retarget> {
    let before = simulate_owners_in(inventory.claims(), name);
    if before.opens() != Some(day) {
        return None;
    }
    let mut referrers = facts.explicit_referrers(before.spellings());
    referrers.retain(|id| id != day);
    let (pages, page_count) = summarize_names(
        referrers
            .iter()
            .map(|id| facts.name_of(id).unwrap_or_else(|| id.as_str().to_owned())),
    );
    (page_count > 0).then(|| Retarget {
        name: name.to_owned(),
        before: facts
            .name_of(day)
            .unwrap_or_else(|| day.as_str().to_owned()),
        after: name.to_owned(),
        pages,
        page_count,
    })
}

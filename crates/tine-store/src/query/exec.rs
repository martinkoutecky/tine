//! In-memory execution of a resolved query (SPEC §3.5, §5.9, §7.1): the ONE
//! answerer for `query_run`, `query_explain_empty`, the legacy `run_query` /
//! `run_advanced_query` bridges and Copy/Export (I-12).
//!
//! Semantics are master's (walk + results, production comparison mode):
//! - block rows: OG top-level roots per page (a match whose immediate parent
//!   matched is dropped, unless an advanced query sets
//!   `:remove-block-children? false`), base order journal day newest first (non-journal pages
//!   last), then page name, kind rank and physical path, document order within a
//!   page;
//! - `sort-by` is global over single blocks, re-coalescing adjacent same-page
//!   runs; `sample` applies after sorting; admission charges each offered row
//!   and `total` counts every offered row;
//! - page rows (`@page`): pages ordered by physical path, sorted by the page
//!   decorations, sampled, then admitted at the raw page estimate (og: master
//!   admitted before sampling, refusing a sampled query over the bound);
//! - statistics fold the ordered sample, never retained rows.
//!
//! og-only: page-ref queries narrow the scanned pages through each page's
//! reference set ([`PageFacts::may_reference`]), and `and` conjuncts are
//! evaluated cheapest first. Both are evaluation-order changes only.

use crate::model::ReadSnapshot;
use std::collections::HashSet;
use std::sync::Arc;

use tine_config::date::JournalDate;
use tine_core::model::{BlockDto, RefGroup};
use tine_core::query::atom::ParseConfig;
use tine_core::query::path_refs::{PathRefCounts, PathRefVisitor};
use tine_core::query::registry::Registry;
use tine_core::query::statistics::{StatisticsFold, StatisticsResourceLimit};
use tine_core::query::AdvancedResult;
use tine_core::query::{PageRow, QueryResult, QueryRows};
use tine_core::refs;
use tine_names::{PageEntry, PageKind};
use tine_query::ir::{
    Anchor, Attr, Bounds, CmpOp, ExecutionContext, ExplainEmptyResult, Filter, Leaf, Quant, Query,
    Rel, SortDir, Source, ViewSettings,
};
use tine_query::og::rebase_to_block;
#[cfg(test)]
use tine_query::parse_query_text;
use tine_query::sort::{compare_sort_decorations, SortDecor};
use tine_query::view::{explain_empty_plan, statistics_execution_view};
use tine_query::{
    parse_query_input, resolve_for_execution, QueryDialect, QueryInput, ResolvedQuery,
};
use tine_text::doc::{DocBlock, Document};

use super::eval::ref_classes::RefClasses;
use super::eval::{self, CompiledLeaves, EvalCache, EvalCtx};
use super::index::{atom_format, PageFacts, QueryIndex};
use super::link_graph::{LinkAnswers, LinkGraph, VirtualNode};
use super::{result_dto, shallow_dto_estimated_bytes, BoundedGroups, ConstructionBudget};

#[path = "exec_candidates.rs"]
mod candidates;

#[path = "exec_order.rs"]
mod order;
use order::{base_order, is_recency_field, recency, statistics_keys, statistics_values};
pub(crate) use order::{block_sort_decor, page_sort_decor};

#[path = "exec_sample.rs"]
mod sample;
#[cfg(test)]
pub(crate) use sample::pin_sample_seed;
use sample::take_random_subset;

#[cfg(test)]
#[path = "exec_key_tests.rs"]
mod key_tests;
#[cfg(test)]
pub(crate) fn take_candidate_pages() -> usize {
    candidates::CANDIDATE_PAGES.with(|count| count.replace(0))
}
#[cfg(test)]
#[path = "exec_scope_tests.rs"]
mod scope_tests;

/// One query, ready to evaluate against pages: the anchor-adjusted evaluable
/// filter, its compiled patterns and the registry snapshot it coerces by.
pub(crate) struct Plan {
    anchor: Anchor,
    /// Whether the header page-property block is one of the page's block rows
    /// ([`Query::shows_header_rows`]).
    page_property_rows: bool,
    /// Whether a block row whose immediate parent also matched is absorbed
    /// (OG `tree/filter-top-level-blocks`). False only for an advanced query
    /// with `:remove-block-children? false`.
    top_level_only: bool,
    filter: Filter,
    compiled: CompiledLeaves,
    track: bool,
    today: JournalDate,
    remove_accents: bool,
    registry: Option<Arc<Registry>>,
    /// The page keys some page's `tags::` names, built once per plan when the
    /// filter reads `used_as_tag` (graph-wide, so the memo cannot treat such a
    /// plan as page-local: see [`Plan::reads_tag_targets`]).
    tag_targets: Option<Arc<HashSet<String>>>,
    /// What each reference operand names in the generation the plan runs on
    /// (alias class and journal days, D-20261019-Q8). Not persisted: set by
    /// [`plan`], or built on first use from the graph a carried or restored
    /// plan is asked about ([`Self::ref_classes`]).
    ref_classes: std::sync::OnceLock<Arc<RefClasses>>,
}

/// A [`Plan`]'s persisted half (launch checkpoint, ADR 0070): every field
/// but the compiled patterns.
pub(crate) struct PlanCheckpointParts<'a> {
    pub(crate) anchor: Anchor,
    pub(crate) page_property_rows: bool,
    pub(crate) top_level_only: bool,
    pub(crate) filter: &'a Filter,
    pub(crate) track: bool,
    pub(crate) today: JournalDate,
    pub(crate) remove_accents: bool,
    pub(crate) registry: Option<&'a Arc<Registry>>,
    pub(crate) tag_targets: Option<&'a Arc<HashSet<String>>>,
}

impl Plan {
    /// The shared page-edit predicate for memo eviction and mounted readers.
    /// Global inputs retain their precise registry/tag checks; link plans have
    /// no sound page-local test and deliberately invalidate on every edit.
    pub(crate) fn touches_edit(
        &self,
        graph: &ReadSnapshot,
        entry: &PageEntry,
        before: &Document,
        after: &Document,
        old_facts: &PageFacts,
        new_facts: &PageFacts,
        config: &ParseConfig,
    ) -> bool {
        // Both before/after tests use the current instant. Neither can prove
        // that a row matched when a mounted answer was computed earlier. The
        // memo never retains these answers; readers must likewise invalidate
        // on every publication rather than trust current-time rejection.
        self.reads_clock()
            || self.reads_links()
            || self.registry().is_some() && old_facts.registry_rows_differ(new_facts)
            || self.reads_tag_targets() && old_facts.tags() != new_facts.tags()
            || self.touches(graph, entry, before, old_facts, config)
            || self.touches(graph, entry, after, new_facts, config)
    }

    pub(super) fn estimated_bytes(&self) -> usize {
        super::memo::retained::serialized_bytes(&self.filter)
            .saturating_add(self.compiled.estimated_bytes())
            .saturating_add(self.registry.as_ref().map_or(0, |registry| {
                super::memo::retained::serialized_bytes(registry.rows())
                    .saturating_add(super::memo::retained::parse_config_bytes(registry.config()))
            }))
            // The graph-wide tag-target set is owned by this plan (built once
            // per plan, not shared across memo entries), so every retained
            // entry holds its own copy of up to one key per tagged page.
            .saturating_add(self.tag_targets.as_ref().map_or(0, |targets| {
                super::memo::retained::serialized_bytes(&**targets)
            }))
            .saturating_add(
                self.ref_classes
                    .get()
                    .map_or(0, |classes| classes.estimated_bytes()),
            )
            .saturating_add(std::mem::size_of::<Self>())
    }

    /// The reference classes of this plan in `graph`'s generation, built on
    /// first use. `graph` must hold the same alias relation and page names as
    /// the generation the plan answers for: every caller passes the snapshot
    /// the plan runs on or is carried from (a carry happens only when neither
    /// moved).
    pub(crate) fn ref_classes(&self, graph: &ReadSnapshot) -> &RefClasses {
        self.ref_classes
            .get_or_init(|| Arc::new(RefClasses::build(graph, &self.filter, false)))
    }

    fn known_ref_classes(&self) -> &RefClasses {
        self.ref_classes
            .get()
            .map_or(RefClasses::none(), |classes| classes.as_ref())
    }

    /// Whether an answer depends on the wall-clock instant rather than the
    /// day: a date bound spelled `now` resolves to the evaluation's
    /// milliseconds (`resolve_timestamp_token`); every other date token is
    /// anchored at the day's midnight. The memo files answers per day, so a
    /// clock-reading answer must not be retained (checkpoint-5 L02 B3).
    pub(crate) fn reads_clock(&self) -> bool {
        fn is_now(value: &tine_query::ir::Value) -> bool {
            use tine_query::ir::Value;
            match value {
                Value::Date { literal } => literal.trim().eq_ignore_ascii_case("now"),
                Value::List { items } => items.iter().any(is_now),
                _ => false,
            }
        }
        self.filter.any_leaf(&mut |leaf| match leaf {
            Leaf::Attr { value, .. } => is_now(value),
            Leaf::Rel { .. } | Leaf::Near { .. } | Leaf::Exists { .. } => false,
        })
    }

    /// `block_rows` evaluates a `@page` query block-anchored (page attributes
    /// read through `block.page`), which is the legacy block-group bridge's
    /// semantics (master `block_anchored_filter`).
    pub(crate) fn new(
        query: &Query,
        today: JournalDate,
        block_rows: bool,
        top_level_only: bool,
        remove_accents: bool,
        registry: impl FnOnce() -> Arc<Registry>,
        tag_targets: impl FnOnce() -> Arc<HashSet<String>>,
    ) -> Plan {
        let evaluable = query.evaluable_filter();
        let (anchor, filter) = match query.anchor {
            Anchor::Page if block_rows => (Anchor::Block, rebase_to_block(&evaluable)),
            anchor => (anchor, evaluable),
        };
        let filter = cheapest_first(filter);
        let registry = filter.has_props_leaf().then(registry);
        let tag_targets = filter
            .any_leaf(&mut |leaf| {
                matches!(
                    leaf,
                    Leaf::Attr {
                        attr: Attr::UsedAsTag,
                        ..
                    }
                )
            })
            .then(tag_targets);
        Plan {
            anchor,
            page_property_rows: query.shows_header_rows(),
            top_level_only,
            compiled: CompiledLeaves::for_query(&filter),
            track: eval::uses_path_refs(&filter),
            filter,
            today,
            remove_accents,
            registry,
            tag_targets,
            ref_classes: std::sync::OnceLock::new(),
        }
    }

    /// The plan's data in launch-checkpoint form (ADR 0070): everything but
    /// the compiled patterns, which are a function of the filter and policy.
    /// The tag-target set is carried as captured: the memo entry holding this
    /// plan is dropped by any later edit that moves a page's `tags::`
    /// ([`Self::reads_tag_targets`]), so while the entry lives the set equals
    /// what [`Self::new`] would build from the generation it belongs to.
    pub(crate) fn checkpoint_parts(&self) -> PlanCheckpointParts<'_> {
        let Plan {
            anchor,
            page_property_rows,
            top_level_only,
            filter,
            compiled: _,
            ref_classes: _,
            track,
            today,
            remove_accents,
            registry,
            tag_targets,
        } = self;
        PlanCheckpointParts {
            anchor: *anchor,
            page_property_rows: *page_property_rows,
            top_level_only: *top_level_only,
            filter,
            track: *track,
            today: *today,
            remove_accents: *remove_accents,
            registry: registry.as_ref(),
            tag_targets: tag_targets.as_ref(),
        }
    }

    /// A plan restored from [`Self::checkpoint_parts`], its patterns compiled
    /// exactly as [`Self::new`] compiles them.
    pub(crate) fn from_checkpoint_parts(parts: PlanCheckpointParts<'_>) -> Plan {
        let PlanCheckpointParts {
            anchor,
            page_property_rows,
            top_level_only,
            filter,
            track,
            today,
            remove_accents,
            registry,
            tag_targets,
        } = parts;
        Plan {
            anchor,
            page_property_rows,
            top_level_only,
            compiled: CompiledLeaves::for_query(filter),
            track,
            filter: filter.clone(),
            today,
            remove_accents,
            registry: registry.cloned(),
            tag_targets: tag_targets.cloned(),
            ref_classes: std::sync::OnceLock::new(),
        }
    }

    /// Whether the answer depends on every page's `tags::` rather than only the
    /// evaluated page's own text, so an edit that moves any page's tags can
    /// change a page it never touched (the memo's page-local rule does not
    /// hold for it).
    pub(crate) fn reads_tag_targets(&self) -> bool {
        self.tag_targets.is_some()
    }

    /// Whether the answer reads the link table (`links`, `linked_by`,
    /// `near`): it then depends on every page's references, so ANY edit can
    /// change a page it never touched, and the memo drops it on every edit.
    pub(crate) fn reads_links(&self) -> bool {
        self.filter.reads_links()
    }

    pub(crate) fn registry(&self) -> Option<&Arc<Registry>> {
        self.registry.as_ref()
    }

    /// Whether a page whose name spells a journal day (`day_keys`, page keys)
    /// appearing or leaving can reshape this plan's reference classes
    /// ([`Self::ref_classes`], read in `graph`, the generation the plan
    /// answers for): only then must a mounted reader renew the plan.
    pub(crate) fn reference_classes_reshaped_by(
        &self,
        graph: &ReadSnapshot,
        day_keys: &[String],
    ) -> bool {
        super::eval::ref_classes::has_reference_operands(&self.filter)
            && self.ref_classes(graph).reshaped_by(day_keys)
    }

    fn ctx<'a>(
        &'a self,
        entry: &'a PageEntry,
        doc: &'a Document,
        facts: &'a PageFacts,
        config: &'a ParseConfig,
        atoms: &'a EvalCache,
        links: &'a LinkAnswers,
    ) -> EvalCtx<'a> {
        EvalCtx::new(
            &entry.name,
            entry.kind,
            entry.date_key,
            facts.properties(),
            &doc.roots,
            atom_format(entry),
            self.today,
            &self.compiled,
            config,
            self.registry.as_deref().unwrap_or(Registry::none()),
            self.tag_targets.as_deref().unwrap_or(empty_tag_targets()),
            links,
            atoms,
            atoms
                .ref_classes()
                .unwrap_or_else(|| self.known_ref_classes()),
        )
    }

    /// The row of a linked-to page without a file (contract: name, journal
    /// day when the name is a date, no properties, no blocks).
    fn virtual_ctx<'a>(
        &'a self,
        node: &'a VirtualNode,
        config: &'a ParseConfig,
        atoms: &'a EvalCache,
        links: &'a LinkAnswers,
    ) -> EvalCtx<'a> {
        EvalCtx::new(
            &node.name,
            if node.journal_day.is_some() {
                PageKind::Journal
            } else {
                PageKind::Page
            },
            node.journal_day,
            &[],
            &[],
            tine_core::query::atom::AtomFormat::Markdown,
            self.today,
            &self.compiled,
            config,
            self.registry.as_deref().unwrap_or(Registry::none()),
            self.tag_targets.as_deref().unwrap_or(empty_tag_targets()),
            links,
            atoms,
            atoms
                .ref_classes()
                .unwrap_or_else(|| self.known_ref_classes()),
        )
    }

    /// One bit per link-table node: whether `pred` holds of that page. A
    /// physical node holds when any file of its name does. `None` once
    /// `cancelled` reports true (checked once per page).
    #[allow(clippy::too_many_arguments)]
    fn node_set(
        &self,
        pred: &Filter,
        table: &LinkGraph,
        candidates: &candidates::Candidates<'_>,
        config: &ParseConfig,
        atoms: &EvalCache,
        links: &LinkAnswers,
        cancelled: &dyn Fn() -> bool,
    ) -> Option<Vec<bool>> {
        let mut set = vec![false; table.node_count()];
        for (entry, doc) in candidates.all_pages() {
            if cancelled() {
                return None;
            }
            let Some(node) = table.node(
                &refs::normalize(&entry.name),
                entry.kind == PageKind::Journal,
            ) else {
                continue;
            };
            if set[node as usize] {
                continue;
            }
            let facts = candidates.facts(entry, doc);
            set[node as usize] = eval::eval_page(
                pred,
                &self
                    .ctx(entry, doc, &facts, config, atoms, links)
                    .with_link_node(node),
            );
        }
        for (at, node) in table.virtuals().iter().enumerate() {
            if at.is_multiple_of(super::link_graph::CHECK_EVERY) && cancelled() {
                return None;
            }
            let id = (table.physical() + at) as u32;
            set[id as usize] = eval::eval_page(
                pred,
                &self
                    .virtual_ctx(node, config, atoms, links)
                    .with_link_node(id),
            );
        }
        Some(set)
    }

    /// Every link leaf's answer, innermost first (an element or seed condition
    /// may itself read links). Empty, and free, for a plan that reads none.
    /// `None` once `cancelled` reports true: the table build, every element
    /// and seed condition and every `near` search check it cooperatively.
    fn link_answers(
        &self,
        graph: &ReadSnapshot,
        candidates: &candidates::Candidates<'_>,
        config: &ParseConfig,
        atoms: &EvalCache,
        cancelled: &dyn Fn() -> bool,
    ) -> Option<LinkAnswers> {
        if !self.reads_links() {
            return Some(LinkAnswers::default());
        }
        fn post_order<'f>(filter: &'f Filter, out: &mut Vec<&'f Leaf>) {
            match filter {
                Filter::And { items } | Filter::Or { items } => {
                    items.iter().for_each(|item| post_order(item, out))
                }
                Filter::Not { inner } | Filter::Off { inner } => post_order(inner, out),
                Filter::Leaf { leaf } => match leaf {
                    Leaf::Rel { rel, pred, .. } => {
                        post_order(pred, out);
                        if matches!(rel, Rel::Links | Rel::LinkedBy) {
                            out.push(leaf);
                        }
                    }
                    Leaf::Near { seeds, .. } => {
                        post_order(seeds, out);
                        out.push(leaf);
                    }
                    Leaf::Exists { .. } => out.push(leaf),
                    Leaf::Attr { .. } => {}
                },
                Filter::True | Filter::False | Filter::Raw { .. } => {}
            }
        }
        let mut leaves = Vec::new();
        post_order(&self.filter, &mut leaves);
        let table = if leaves
            .iter()
            .any(|leaf| !matches!(leaf, Leaf::Exists { .. }))
        {
            Some(graph.link_graph(cancelled)?)
        } else {
            None
        };
        let mut answers = LinkAnswers::new(table.clone());
        for leaf in leaves {
            let table = table.as_deref();
            let nodes = |filter: &Filter| {
                self.node_set(
                    filter, table?, candidates, config, atoms, &answers, cancelled,
                )
            };
            let set = match leaf {
                Leaf::Rel { pred, .. } => nodes(pred)?,
                Leaf::Near { seeds, k, dir } => table?.ball(&nodes(seeds)?, *k, *dir, cancelled)?,
                Leaf::Exists { anchor, pred } => {
                    let query = Query::new(*anchor, (**pred).clone(), Source::Builder);
                    let witness = plan(graph, &query, self.today, false, true);
                    #[cfg(test)]
                    scope_tests::EXISTS_RUNS.with(|runs| runs.set(runs.get() + 1));
                    answers.insert_exists(leaf, count::<true>(graph, &witness, cancelled)? != 0);
                    continue;
                }
                Leaf::Attr { .. } => continue,
            };
            answers.insert(leaf, set);
        }
        Some(answers)
    }

    /// The block rows of one page: every matching block whose immediate parent
    /// did not match (OG `tree/filter-top-level-blocks`; every matching block
    /// when the query sets `:remove-block-children? false`), in document order.
    /// The header page-property block comes first: OG stores it as the page's
    /// first block (`:block/pre-block? true`, `:block/properties` of the page
    /// header), so `property`, `page`, `between`, page-ref and full-text
    /// predicates match it like any block (query_dsl.cljs `build-property`;
    /// rules.cljc `:property`, `:page`, `:between`), and it never has a
    /// parent or children to suppress.
    fn block_hits<'a>(
        &self,
        ctx: &EvalCtx,
        doc: &'a Document,
        facts: &PageFacts,
        out: &mut Vec<Hit<'a>>,
        stop: impl Fn(usize) -> bool,
    ) {
        for (ordinal, block) in facts.pre_blocks().iter().enumerate() {
            if !self.page_property_rows && !block.uuid.text().starts_with("page-preamble:") {
                continue;
            }
            if eval::eval_block(&self.filter, block, &PathRefCounts::new(), ctx) {
                out.push(Hit::PreBlock(ordinal));
            }
            if stop(out.len()) {
                return;
            }
        }
        struct Roots<'a, 'o, 'c, 'data, F> {
            top_level_only: bool,
            filter: &'c Filter,
            ctx: &'c EvalCtx<'data>,
            matched: Vec<bool>,
            out: &'o mut Vec<Hit<'a>>,
            stop: F,
        }
        impl<'a, F: Fn(usize) -> bool> PathRefVisitor<'a, DocBlock> for Roots<'a, '_, '_, '_, F> {
            fn enter(&mut self, block: &'a DocBlock, ancestors: &PathRefCounts) {
                let hit = eval::eval_block(self.filter, block, ancestors, self.ctx);
                if hit && !(self.top_level_only && self.matched.last().copied().unwrap_or(false)) {
                    self.out.push(Hit::Block(block));
                }
                self.matched.push(hit);
            }
            fn leave(&mut self, _block: &'a DocBlock) {
                self.matched.pop();
            }
            fn done(&self) -> bool {
                (self.stop)(self.out.len())
            }
        }
        let mut visitor = Roots {
            top_level_only: self.top_level_only,
            filter: &self.filter,
            ctx,
            matched: vec![false],
            out,
            stop,
        };
        eval::walk_path_refs(&doc.roots, self.track, &mut visitor);
    }

    /// Whether page `doc` contributes any row to this plan's answer — the
    /// memo's per-page invalidation test, evaluated with the result's own
    /// registry snapshot.
    pub(crate) fn touches(
        &self,
        graph: &ReadSnapshot,
        entry: &PageEntry,
        doc: &Document,
        facts: &PageFacts,
        config: &ParseConfig,
    ) -> bool {
        self.ref_classes(graph);
        let atoms = EvalCache::default();
        atoms.prepare_bounds(&self.filter, self.today, config);
        if self.skips(entry, facts, config, &atoms) {
            return false;
        }
        #[cfg(feature = "test-faults")]
        {
            fn count(blocks: &[DocBlock]) {
                for block in blocks {
                    tine_base::cost_counters::query_carry_block_probe();
                    count(&block.children);
                }
            }
            count(&doc.roots);
        }
        let ctx = self.ctx(entry, doc, facts, config, &atoms, LinkAnswers::none());
        match self.anchor {
            Anchor::Page => eval::eval_page(&self.filter, &ctx),
            Anchor::Block => {
                let mut hits = Vec::new();
                self.block_hits(&ctx, doc, facts, &mut hits, |_| false);
                !hits.is_empty()
            }
        }
    }

    /// Candidate narrowing: a block-anchored filter that REQUIRES one of a set
    /// of page refs can skip every page that references none of them, and one
    /// that requires a block's own reference to a journal day in a window
    /// (`any(direct_refs, day > today)`, card BhkrU) can skip every page none
    /// of whose references denotes such a day. Both read only the page's
    /// reference set ([`PageFacts::refs`]); the day test parses only
    /// digit-bearing names, once per name per execution (`cache`).
    fn skips(
        &self,
        entry: &PageEntry,
        facts: &PageFacts,
        config: &ParseConfig,
        cache: &EvalCache,
    ) -> bool {
        self.anchor == Anchor::Block
            && (required_refs(&self.filter).is_some_and(|operands| {
                let classes = cache
                    .ref_classes()
                    .unwrap_or_else(|| self.known_ref_classes());
                !operands.iter().any(|operand| match classes.class(operand) {
                    None => facts.may_reference(entry, &[refs::normalize(operand)]),
                    Some(class) => {
                        facts.may_reference(entry, class.key_list())
                            || class.has_days()
                                && std::iter::once(&refs::normalize(&entry.name))
                                    .chain(facts.refs())
                                    .any(|name| {
                                        class.holds(name, |key| cache.reference_day(key, config))
                                    })
                    }
                })
            }) || required_reference_days(&self.filter).is_some_and(|preds| {
                !facts.refs().iter().any(|name| {
                    let day = cache.reference_day(name, config);
                    day.is_some()
                        && preds.iter().any(|pred| {
                            eval::reference_date_pred(pred, day, Some((cache, self.today, config)))
                                == Some(true)
                        })
                })
            }))
    }
}

fn empty_tag_targets() -> &'static HashSet<String> {
    static EMPTY: std::sync::OnceLock<HashSet<String>> = std::sync::OnceLock::new();
    EMPTY.get_or_init(HashSet::new)
}

/// One block row of a page: an outline block or an indexed pre-block.
#[derive(Clone, Copy)]
enum Hit<'a> {
    PreBlock(usize),
    Block(&'a DocBlock),
}

impl<'a> Hit<'a> {
    /// `facts` must be those of the page that produced the hit.
    fn block<'f>(&self, facts: &'f PageFacts) -> &'f DocBlock
    where
        'a: 'f,
    {
        match self {
            Hit::Block(block) => block,
            Hit::PreBlock(ordinal) => &facts.pre_blocks()[*ordinal],
        }
    }
}

/// The wire row for one hit; the header property block is a read-only
/// synthetic row (`BlockDto::page_property`), exactly as in backlinks.
fn row_dto(facts: &PageFacts, block: &DocBlock) -> BlockDto {
    let mut dto = result_dto(block);
    if facts
        .pre_blocks()
        .iter()
        .any(|pre| std::ptr::eq(pre, block))
    {
        super::mark_pre_block_dto(&mut dto, block);
    }
    dto
}

/// Reference operands one of which every matching block's path-refs closure
/// must hold a name of (the operand's class, [`RefClasses`]: the same names
/// [`eval::eval_refs`] matches, so narrowing never drops a row); `None` when
/// the filter does not require any.
fn required_refs(filter: &Filter) -> Option<Vec<&str>> {
    match filter {
        Filter::Leaf {
            leaf:
                Leaf::Rel {
                    rel: Rel::Refs,
                    quant: Quant::Any | Quant::Every,
                    pred,
                },
        } => eval::single_ref_name(pred).map(|name| vec![name]),
        Filter::And { items } => items.iter().find_map(required_refs),
        Filter::Or { items } if !items.is_empty() => items
            .iter()
            .map(required_refs)
            .collect::<Option<Vec<_>>>()
            .map(|sets| sets.concat()),
        _ => None,
    }
}

/// Day conditions one of which some reference AUTHORED ON every matching block
/// must satisfy: `any(direct_refs, P)` where `P` reads only `journal` / `day`
/// and is false for a reference that is no journal day. Such a reference's
/// name has a digit ([`eval::reference_day`]), so it is in the page's
/// reference set; markers and priorities, which the walk adds to
/// `direct_refs`, never are. `None` when the filter requires no such day.
fn required_reference_days(filter: &Filter) -> Option<Vec<&Filter>> {
    match filter {
        Filter::Leaf {
            leaf:
                Leaf::Rel {
                    rel: Rel::DirectRefs,
                    quant: Quant::Any,
                    pred,
                },
            // A reference that is no day answers the same on every day.
        } => (eval::reference_date_pred(pred, None, None) == Some(false))
            .then(|| vec![pred.as_ref()]),
        Filter::And { items } => items.iter().find_map(required_reference_days),
        Filter::Or { items } if !items.is_empty() => items
            .iter()
            .map(required_reference_days)
            .collect::<Option<Vec<_>>>()
            .map(|sets| sets.concat()),
        _ => None,
    }
}

/// Reorder every `and` so its cheapest conjuncts run first. Evaluation is pure
/// and short-circuiting, so this changes cost, never truth.
fn cheapest_first(filter: Filter) -> Filter {
    match filter {
        Filter::And { items } => {
            let mut items: Vec<Filter> = items.into_iter().map(cheapest_first).collect();
            items.sort_by_key(cost);
            Filter::And { items }
        }
        Filter::Or { items } => Filter::Or {
            items: items.into_iter().map(cheapest_first).collect(),
        },
        Filter::Not { inner } => Filter::Not {
            inner: Box::new(cheapest_first(*inner)),
        },
        other => other,
    }
}

fn cost(filter: &Filter) -> u8 {
    match filter {
        Filter::And { items } | Filter::Or { items } => items.iter().map(cost).max().unwrap_or(0),
        Filter::Not { inner } => cost(inner),
        Filter::Leaf { leaf } => match leaf {
            Leaf::Attr {
                attr: Attr::Content,
                op: CmpOp::Match | CmpOp::Regex,
                ..
            } => 5,
            Leaf::Attr {
                attr: Attr::Content,
                ..
            } => 4,
            Leaf::Attr { .. } | Leaf::Exists { .. } => 0,
            // Read from the precomputed table: O(own links) per row.
            Leaf::Near { .. } => 1,
            Leaf::Rel { rel, .. } => match rel {
                Rel::Links | Rel::LinkedBy => 2,
                Rel::Refs | Rel::DirectRefs | Rel::Tags => 1,
                Rel::Page => 2,
                Rel::Props => 3,
                Rel::Children | Rel::Parent | Rel::Ancestors | Rel::Descendants | Rel::Blocks => 6,
            },
        },
        _ => 0,
    }
}

/// Execute one plan over the graph's current generation. `Ok(None)`
/// carries no partial result. The row scan checks it once per candidate page,
/// and the link work (`links`, `linked_by`, `near`: table build, element and
/// seed conditions, searches) at least once per page and per 1024 references
/// or nodes.
fn execute_cancellable(
    graph: &ReadSnapshot,
    plan: &Plan,
    resolved: &ResolvedQuery,
    view: &ViewSettings,
    bounds: Bounds,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<QueryResult>, StatisticsResourceLimit> {
    let query = resolved.query();
    let mut result = QueryResult {
        rows: match plan.anchor {
            Anchor::Block => QueryRows::Block { groups: Vec::new() },
            Anchor::Page => QueryRows::Page { pages: Vec::new() },
        },
        diagnostics: query.diagnostics.clone(),
        report: tine_query::ir::QueryReport {
            ran: Vec::new(),
            ignored: Vec::new(),
            supported: true,
        },
        total: 0,
        matched_total: (plan.anchor == Anchor::Page).then_some(0),
        statistics: None,
        exceeded: false,
        as_of_day: None,
    };
    // §3.5: an invalid query returns nothing plus its diagnostics. A filter
    // that is constantly false (OG's nil query: `{{query }}`, or one whose
    // every clause is a dropped bare `(task)` / `(priority)`, D-18) can match
    // nothing either, so it answers without visiting a page.
    if query.is_invalid() || plan.filter == Filter::False {
        return Ok(Some(result));
    }
    let wants_recency = view
        .sort
        .iter()
        .any(|(field, _)| is_recency_field(field.as_str()));
    let mtimes = wants_recency.then(|| graph.observed_page_mtimes());
    let recency_of =
        |entry: &PageEntry| mtimes.as_deref().map_or(0, |mtimes| recency(entry, mtimes));
    let ascending: Vec<bool> = view
        .sort
        .iter()
        .map(|(_, dir)| *dir == SortDir::Asc)
        .collect();
    // Keep authored transform semantics separate from Display's normal text
    // folding and missing-last sentinels. A Display sort override still wins.
    let transform_sort = resolved
        .advanced_sort()
        .filter(|sort| sort.view_sort() == view.sort);
    let sample = view.sample.map(|n| n as usize);
    let mut fold = StatisticsFold::new(view, bounds.max_bytes)?;
    let mut stopped = false;
    graph.with_pages(|pages| -> Result<(), StatisticsResourceLimit> {
        let candidates = candidates::Candidates::new(graph, pages, plan);
        let config = candidates.config();
        let atoms = EvalCache::default();
        atoms.spell_ref_classes(graph, &plan.filter);
        atoms.prepare_bounds(&plan.filter, plan.today, config);
        let Some(links) = plan.link_answers(graph, &candidates, config, &atoms, cancelled) else {
            stopped = true;
            return Ok(());
        };
        match plan.anchor {
            Anchor::Block => {
                let mut groups: Vec<(&PageEntry, Arc<PageFacts>, Vec<Hit>)> = Vec::new();
                for (entry, doc) in candidates.pages() {
                    if cancelled() {
                        stopped = true;
                        return Ok(());
                    }
                    let facts = candidates.facts(entry, doc);
                    if plan.skips(entry, &facts, config, &atoms) {
                        continue;
                    }
                    let mut hits = Vec::new();
                    plan.block_hits(
                        &plan.ctx(entry, doc, &facts, config, &atoms, &links),
                        doc,
                        &facts,
                        &mut hits,
                        |_| false,
                    );
                    if !hits.is_empty() {
                        groups.push((entry, facts, hits));
                    }
                }
                groups.sort_by(|a, b| base_order(a.0, b.0));
                let mut rows: Vec<(usize, &DocBlock)> = groups
                    .iter()
                    .enumerate()
                    .flat_map(|(at, (_, facts, hits))| {
                        hits.iter().map(move |hit| (at, hit.block(facts)))
                    })
                    .collect();
                result.matched_total = Some(rows.len());
                // OG `query` (`query_dsl.cljs:583-589`): `sample` is a random
                // subset of the FILTERED result, taken before `sort-by`.
                if let Some(sample) = sample {
                    take_random_subset(&mut rows, sample);
                }
                let sorted = !view.sort.is_empty();
                if sorted {
                    let mut page_recency: Vec<Option<i64>> = vec![None; groups.len()];
                    let mut decorated: Vec<(Vec<SortDecor>, usize, (usize, &DocBlock))> = rows
                        .into_iter()
                        .enumerate()
                        .map(|(base, (at, block))| {
                            let entry = groups[at].0;
                            let keys = if let Some(sort) = &transform_sort {
                                sort.decorate(&order::advanced_sort_row(Some(block)))
                            } else {
                                view.sort
                                    .iter()
                                    .map(|(field, _)| {
                                        block_sort_decor(field.as_str(), entry, block, || {
                                            *page_recency[at]
                                                .get_or_insert_with(|| recency_of(entry))
                                        })
                                    })
                                    .collect()
                            };
                            (keys, base, (at, block))
                        })
                        .collect();
                    decorated.sort_by(|a, b| {
                        compare_sort_decorations(&a.0, &b.0, &ascending).then_with(|| a.1.cmp(&b.1))
                    });
                    rows = decorated.into_iter().map(|(_, _, row)| row).collect();
                }
                if let Some(fold) = fold.as_mut() {
                    for (at, block) in &rows {
                        let (entry, _, _) = &groups[*at];
                        let projection = block.projection();
                        let values = statistics_values(fold, &projection.properties());
                        let keys = statistics_keys(
                            fold,
                            |field| match field {
                                "tags" => {
                                    Some(projection.tags().iter().cloned().map(Some).collect())
                                }
                                "page" | "name" => Some(vec![Some(entry.name.clone())]),
                                "state" => Some(vec![block.marker().map(str::to_owned)]),
                                "priority" => Some(vec![block.priority().map(str::to_owned)]),
                                "scheduled" => {
                                    Some(vec![projection.scheduled().map(str::to_owned)])
                                }
                                "deadline" => Some(vec![projection.deadline().map(str::to_owned)]),
                                _ => None,
                            },
                            &projection.properties(),
                        );
                        fold.add(&values, keys)?;
                    }
                }
                let mut budget = ConstructionBudget::new(bounds.max_rows, bounds.max_bytes);
                let mut out: Vec<RefGroup> = Vec::new();
                let mut last: Option<usize> = None;
                for (at, block) in rows {
                    let entry = groups[at].0;
                    let facts = &groups[at].1;
                    if !budget.admit_estimated(&entry.name, shallow_dto_estimated_bytes(block, &[]))
                    {
                        continue;
                    }
                    let same = match (last, out.last()) {
                        (Some(previous), Some(group)) if sorted => {
                            group.page == entry.name && group.kind == entry.kind || previous == at
                        }
                        (Some(previous), Some(_)) => previous == at,
                        _ => false,
                    };
                    if same {
                        out.last_mut()
                            .expect("group")
                            .blocks
                            .push(row_dto(facts, block));
                    } else {
                        out.push(RefGroup {
                            page: entry.name.clone(),
                            kind: entry.kind,
                            format: entry.source_format(),
                            blocks: vec![row_dto(facts, block)],
                            evidence: Vec::new(),
                        });
                    }
                    last = Some(at);
                }
                result.total = budget.total;
                result.exceeded = budget.exceeded;
                result.rows = QueryRows::Block { groups: out };
            }
            Anchor::Page => {
                let mut matches: Vec<(&PageEntry, Arc<PageFacts>)> = Vec::new();
                for (entry, doc) in candidates.pages().chain(candidates.reference_only()) {
                    if cancelled() {
                        stopped = true;
                        return Ok(());
                    }
                    let facts = candidates.facts(entry, doc);
                    if eval::eval_page(
                        &plan.filter,
                        &plan.ctx(entry, doc, &facts, config, &atoms, &links),
                    ) {
                        matches.push((entry, facts));
                    }
                }
                // Files in path order, then the fileless rows in key order
                // (the stable sort keeps `reference_only`'s order).
                matches.sort_by(|a, b| {
                    (a.0.rel_path.is_none(), a.0.rel_path_str().as_bytes())
                        .cmp(&(b.0.rel_path.is_none(), b.0.rel_path_str().as_bytes()))
                });
                let matched = matches.len();
                if let Some(sample) = sample {
                    take_random_subset(&mut matches, sample);
                }
                if !view.sort.is_empty() {
                    let mut decorated: Vec<(Vec<SortDecor>, usize, (&PageEntry, Arc<PageFacts>))> =
                        matches
                            .into_iter()
                            .enumerate()
                            .map(|(base, (entry, facts))| {
                                let page_recency = recency_of(entry);
                                let keys = if let Some(sort) = &transform_sort {
                                    sort.decorate(&order::advanced_sort_row(None))
                                } else {
                                    view.sort
                                        .iter()
                                        .map(|(field, _)| {
                                            page_sort_decor(
                                                field.as_str(),
                                                entry,
                                                facts.properties(),
                                                page_recency,
                                            )
                                        })
                                        .collect()
                                };
                                (keys, base, (entry, facts))
                            })
                            .collect();
                    // Ties keep physical path order, which is the base order.
                    decorated.sort_by(|a, b| {
                        compare_sort_decorations(&a.0, &b.0, &ascending).then_with(|| a.1.cmp(&b.1))
                    });
                    matches = decorated.into_iter().map(|(_, _, row)| row).collect();
                }
                if let Some(fold) = fold.as_mut() {
                    for (entry, facts) in matches.iter() {
                        let values = statistics_values(fold, facts.properties());
                        let keys = statistics_keys(
                            fold,
                            |field| match field {
                                "tags" => Some(facts.tags().iter().cloned().map(Some).collect()),
                                "page" | "name" => Some(vec![Some(entry.name.clone())]),
                                "path" => Some(vec![Some(entry.rel_path_str().to_owned())]),
                                "kind" => Some(vec![Some(
                                    match entry.kind {
                                        PageKind::Journal => "journal",
                                        PageKind::Page => "page",
                                    }
                                    .to_owned(),
                                )]),
                                "day" | "journal-day" | "journal_day" => {
                                    Some(vec![entry.date_key.map(|day| day.to_string())])
                                }
                                _ => None,
                            },
                            facts.properties(),
                        );
                        fold.add(&values, keys)?;
                    }
                }
                // The sample was taken before the sort, so admission sees only
                // the returned rows: a sampled page query over the bound is
                // answered, as a sampled block query is (Reader B, og 14 Q2).
                let offered = matches.len();
                let mut budget = ConstructionBudget::new(bounds.max_rows, bounds.max_bytes);
                let mut rows = Vec::new();
                for (entry, facts) in matches {
                    let estimated = facts.properties().iter().fold(
                        96 + entry.name.len() + entry.rel_path_str().len(),
                        |bytes, (k, v)| bytes.saturating_add(k.len()).saturating_add(v.len()),
                    );
                    if !budget.admit_page_estimated(estimated) {
                        break;
                    }
                    rows.push(PageRow {
                        path: entry.rel_path_str().to_owned(),
                        name: entry.name.clone(),
                        kind: entry.kind,
                        journal_day: entry.date_key,
                        properties: facts.properties().to_vec(),
                    });
                }
                result.total = rows.len();
                result.exceeded = budget.exceeded || offered > result.total;
                result.matched_total = Some(matched);
                result.rows = QueryRows::Page { pages: rows };
            }
        }
        Ok(())
    })?;
    if stopped {
        return Ok(None);
    }
    result.statistics = fold.map(StatisticsFold::finish);
    Ok(Some(result))
}

/// Count matches for explain-empty, or stop at the first witness for `Exists`.
fn count<const FIRST: bool>(
    graph: &ReadSnapshot,
    plan: &Plan,
    cancelled: &dyn Fn() -> bool,
) -> Option<usize> {
    graph.with_pages(|pages| {
        let candidates = candidates::Candidates::new(graph, pages, plan);
        let config = candidates.config();
        let atoms = EvalCache::default();
        atoms.spell_ref_classes(graph, &plan.filter);
        atoms.prepare_bounds(&plan.filter, plan.today, config);
        let links = plan.link_answers(graph, &candidates, config, &atoms, cancelled)?;
        let mut count = 0usize;
        let mut hits = Vec::new();
        for (entry, doc) in candidates.pages().chain(candidates.reference_only()) {
            if cancelled() {
                return None;
            }
            let facts = candidates.facts(entry, doc);
            if plan.skips(entry, &facts, config, &atoms) {
                continue;
            }
            let ctx = plan.ctx(entry, doc, &facts, config, &atoms, &links);
            match plan.anchor {
                Anchor::Page => count += usize::from(eval::eval_page(&plan.filter, &ctx)),
                Anchor::Block => {
                    hits.clear();
                    plan.block_hits(&ctx, doc, &facts, &mut hits, |hits| {
                        FIRST && (hits != 0 || cancelled())
                    });
                    if FIRST && cancelled() {
                        return None;
                    }
                    count += hits.len();
                }
            }
            if FIRST && count != 0 {
                break;
            }
        }
        Some(count)
    })
}

/// The plan for `query` over this generation, reading the registry only when a
/// `props` leaf needs it.
pub(crate) fn plan(
    graph: &ReadSnapshot,
    query: &Query,
    today: JournalDate,
    block_rows: bool,
    top_level_only: bool,
) -> Plan {
    let plan = Plan::new(
        query,
        today,
        block_rows,
        top_level_only,
        graph.config().enable_search_remove_accents,
        || graph.with_pages(|pages| graph.query_index().registry(pages)),
        || graph.with_pages(|pages| Arc::new(graph.query_index().tag_targets(pages))),
    );
    plan
}

/// [`crate::WholeGraph::query_ir`]'s body: the one IR front door over a
/// snapshot, stopping cooperatively once `cancelled` reports true (`Ok(None)`:
/// no partial answer, nothing served from or stored into the memo).
pub(crate) fn query_ir(
    graph: &crate::model::ReadSnapshot,
    request: crate::IrRequest<'_>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<crate::IrAnswer>, StatisticsResourceLimit> {
    let began = (matches!(&request, crate::IrRequest::Run { .. })
        && tine_base::bench_events::enabled())
    .then(tine_base::clock::Instant::now);
    let answer = query_ir_on_day_cancellable(
        graph,
        request,
        tine_config::date::JournalDate::today(),
        cancelled,
    );
    if let Some(began) = began {
        tine_base::bench_events::mark(
            "query_run_us",
            began.elapsed().as_micros().try_into().unwrap_or(u64::MAX),
        );
    }
    answer
}

/// Same production entry body, with the sampled day explicit for conformance.
#[cfg(test)]
pub(crate) fn query_ir_on_day(
    graph: &crate::model::ReadSnapshot,
    request: crate::IrRequest<'_>,
    today: tine_config::date::JournalDate,
) -> Result<crate::IrAnswer, StatisticsResourceLimit> {
    query_ir_on_day_cancellable(graph, request, today, &|| false)
        .map(|answer| answer.expect("never cancelled"))
}

fn query_ir_on_day_cancellable(
    graph: &crate::model::ReadSnapshot,
    request: crate::IrRequest<'_>,
    today: tine_config::date::JournalDate,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<crate::IrAnswer>, StatisticsResourceLimit> {
    use crate::query::memo::Answer;
    let tagged_pages;
    let default_view = ViewSettings::default();
    let no_context = tine_query::ir::ExecutionContext::none();
    let (query, view, context) = match request {
        crate::IrRequest::TagTableAvailable { name } => {
            if cancelled() {
                return Ok(None);
            }
            let available = graph.tag_table_available(name);
            return Ok((!cancelled()).then_some(crate::IrAnswer::Available(available)));
        }
        crate::IrRequest::TaggedPages { name } => {
            tagged_pages = crate::query::tagged_pages_query(graph, name);
            (&tagged_pages, &default_view, &no_context)
        }
        crate::IrRequest::Registry => {
            let index = graph.query_index();
            let registry = graph.with_pages(|pages| index.registry(pages));
            return Ok(Some(crate::IrAnswer::Registry(registry)));
        }
        crate::IrRequest::ExplainEmpty { query, context } => {
            let resolved =
                tine_query::resolve_for_execution(query, context, today, graph.journal_format());
            return Ok(
                explain_empty(graph, &resolved, cancelled).map(crate::IrAnswer::ExplainEmpty)
            );
        }
        crate::IrRequest::Run {
            query,
            view,
            context,
        } => (query, view, context),
    };
    let resolved = tine_query::resolve_for_execution(query, context, today, graph.journal_format());
    let key = format!(
        "R\0{}\0{}",
        serde_json::to_string(&(resolved.query(), resolved.report())).unwrap_or_default(),
        serde_json::to_string(view).unwrap_or_default(),
    );
    let Some(answer) = graph.query_answer_cancellable(key, resolved.today(), cancelled, || {
        let bounds = tine_query::ir::Bounds {
            max_rows: crate::store::RESULT_BRIDGE_MAX_ROWS,
            max_bytes: crate::store::RESULT_BRIDGE_MAX_BYTES,
        };
        let (result, plan) = run_resolved_cancellable(graph, &resolved, view, bounds, cancelled);
        let result = match result {
            Ok(None) => return None,
            Ok(Some(result)) => Ok(Arc::new(result)),
            Err(limit) => Err(limit),
        };
        Some((Answer::Result(result), Some(plan)))
    }) else {
        return Ok(None);
    };
    // The day stamp is per call, outside the memo: a memo entry is filed
    // under its own day already, and the checkpoint keeps no extra bytes.
    let as_of_day = resolved
        .reads_today()
        .then(|| resolved.today().ordinal_key());
    match answer {
        Answer::Result(result) => result.map(|result| {
            let mut result = result.as_ref().clone();
            result.as_of_day = as_of_day;
            Some(crate::IrAnswer::Result(Box::new(result)))
        }),
        _ => unreachable!("R keys hold IR results"),
    }
}

/// `query_run`'s evaluation (SPEC §7.1): the resolved tree under the
/// statistics-execution view, with the binding's report attached afterwards.
/// `None` inside the result once `cancelled` stopped it.
fn run_resolved_cancellable(
    graph: &ReadSnapshot,
    resolved: &ResolvedQuery,
    view: &ViewSettings,
    bounds: Bounds,
    cancelled: &dyn Fn() -> bool,
) -> (
    Result<Option<QueryResult>, StatisticsResourceLimit>,
    Arc<Plan>,
) {
    let view = statistics_execution_view(resolved.query(), view);
    let plan = Arc::new(plan(
        graph,
        resolved.query(),
        resolved.today(),
        false,
        !resolved.keeps_block_children(),
    ));
    let result =
        execute_cancellable(graph, &plan, resolved, &view, bounds, cancelled).map(|result| {
            result.map(|mut result| {
                result.report = resolved.report().clone();
                result
            })
        });
    (result, plan)
}

/// `query_explain_empty` (SPEC §7.1, N19): one count per probe of the plan.
pub(crate) fn explain_empty(
    graph: &ReadSnapshot,
    resolved: &ResolvedQuery,
    cancelled: &dyn Fn() -> bool,
) -> Option<ExplainEmptyResult> {
    let explain = explain_empty_plan(resolved);
    let counts: Vec<usize> = explain
        .probes
        .iter()
        .map(|probe| {
            let plan = plan(
                graph,
                probe,
                resolved.today(),
                false,
                !resolved.keeps_block_children(),
            );
            count::<false>(graph, &plan, cancelled)
        })
        .collect::<Option<_>>()?;
    Some(
        explain
            .answer(resolved, &counts)
            .expect("one count per probe, by construction"),
    )
}

/// The legacy block-group bridge for one resolved query (`run_query`, the
/// advanced bridge and Copy/Export): block rows even for a `@page` query.
pub(crate) fn run_block_groups(
    graph: &ReadSnapshot,
    resolved: &ResolvedQuery,
    view: &ViewSettings,
    max_rows: usize,
    max_bytes: usize,
) -> (BoundedGroups, Arc<Plan>) {
    let plan = Arc::new(plan(
        graph,
        resolved.query(),
        resolved.today(),
        true,
        !resolved.keeps_block_children(),
    ));
    let view = ViewSettings {
        aggregates: Vec::new(),
        group_by: None,
        ..view.clone()
    };
    let bounds = Bounds {
        max_rows,
        max_bytes,
    };
    let result = execute_cancellable(graph, &plan, resolved, &view, bounds, &|| false)
        .expect("no statistics were requested")
        .expect("not cancelled");
    let groups = BoundedGroups {
        groups: match result.rows {
            QueryRows::Block { groups } => groups,
            QueryRows::Page { .. } => Vec::new(),
        },
        total: result.total,
        exceeded: result.exceeded,
    };
    (groups, plan)
}

/// `{{query …}}` text (OG DSL) through the legacy bridge.
pub(crate) fn run_query_bounded(
    graph: &ReadSnapshot,
    source: &str,
    max_rows: usize,
    max_bytes: usize,
) -> (BoundedGroups, Arc<Plan>) {
    run_query_at(graph, source, max_rows, max_bytes, JournalDate::today())
}

/// [`run_query_bounded`] on a given execution day (relative dates resolve
/// against it).
pub(crate) fn run_query_at(
    graph: &ReadSnapshot,
    source: &str,
    max_rows: usize,
    max_bytes: usize,
    today: JournalDate,
) -> (BoundedGroups, Arc<Plan>) {
    run_dialect_query_at(graph, QueryDialect::Og, source, max_rows, max_bytes, today)
}

/// [`run_query_at`] for a source in either dialect (`{{query}}` is OG text,
/// `{{tine-query}}` is TQL); Copy/Export reads the macro name, not the text.
pub(crate) fn run_dialect_query_at(
    graph: &ReadSnapshot,
    dialect: QueryDialect,
    source: &str,
    max_rows: usize,
    max_bytes: usize,
    today: JournalDate,
) -> (BoundedGroups, Arc<Plan>) {
    let registry = graph.with_pages(|pages| graph.query_index().registry(pages));
    let (query, view) =
        tine_query::parse_query_text_with_registry(source, dialect, today, &*registry);
    let resolved = resolve_for_execution(
        &query,
        &ExecutionContext::none(),
        today,
        graph.journal_format(),
    );
    run_block_groups(graph, &resolved, &view, max_rows, max_bytes)
}

/// An advanced (datalog) source through the legacy bridge: the join-free
/// pattern subset (#542), with no current page bound (§4.4). The plan is
/// `None` for an unsupported query, whose answer reads no page.
pub(crate) fn run_advanced_query_bounded(
    graph: &ReadSnapshot,
    source: &str,
    max_rows: usize,
    max_bytes: usize,
) -> ((AdvancedResult, bool, usize), Option<Arc<Plan>>) {
    run_advanced_query_at(graph, source, max_rows, max_bytes, JournalDate::today())
}

/// [`run_advanced_query_bounded`] on a given execution day.
pub(crate) fn run_advanced_query_at(
    graph: &ReadSnapshot,
    source: &str,
    max_rows: usize,
    max_bytes: usize,
    today: JournalDate,
) -> ((AdvancedResult, bool, usize), Option<Arc<Plan>>) {
    // The view carries a recognised result transform's sort (Martin
    // 2026-10-11), so this bridge orders as the macro does.
    let (query, view) = parse_query_input(source, QueryInput::Advanced, today, Registry::none());
    let resolved = resolve_for_execution(
        &query,
        &ExecutionContext::none(),
        today,
        graph.journal_format(),
    );
    let report = resolved.report().clone();
    if !resolved.is_executable() {
        let result = AdvancedResult {
            groups: Vec::new(),
            ran: report.ran,
            ignored: report.ignored,
            supported: false,
        };
        return ((result, false, 0), None);
    }
    let (bounded, plan) = run_block_groups(graph, &resolved, &view, max_rows, max_bytes);
    let result = AdvancedResult {
        groups: bounded.groups,
        ran: report.ran,
        ignored: report.ignored,
        supported: true,
    };
    ((result, bounded.exceeded, bounded.total), Some(plan))
}

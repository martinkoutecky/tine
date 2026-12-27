//! The in-memory evaluation of a resolved query [`Filter`] (SPEC §3.2–§3.5),
//! promoted from master's walk evaluator (`tine-core/src/query/eval.rs`), which
//! master compiles only as the SQL lowering's test oracle. og has no projection
//! database, so this IS og's production evaluator (I-12: one answerer).
//!
//! **Two-valued leaves (Q5).** Every leaf is exactly true or false: an absent
//! optional attribute makes any comparison on it false, an atom that does not
//! coerce to the compared type fails the comparison, and `not`/`and`/`or` are
//! classical — so `(not (task DONE))` includes non-task blocks exactly as OG
//! does. `Any` over an empty relation is false and `Every` over an empty
//! relation is true (OData §5.1.1.13).
//!
//! **Property leaves quantify over the ATOMS of ONE key** (§3.3): every source
//! row of that key is flattened into one atom list by the shared atomizer
//! (§5.8), and each atom is compared by the key's **effective type** from the
//! registry (§6.3). Only master's production comparison mode (`Both`) exists
//! here; master's four counterfactual modes are an oracle-attribution device
//! with no product caller, so they were not ported.
//! Structural block relations share a page-local preorder fold: `parent` is
//! to-zero-or-one; `ancestors` and `descendants` are strict, unbounded block
//! sets. Related predicates see that block's own path refs. Each relation leaf
//! costs O(page blocks * predicate cost + page reference occurrences) via the
//! existing path-ref walk, and O(page blocks) temporary memory. No page or preamble
//! is an ancestor. See `eval/hierarchy.rs` for the cost guard (I-25).

use std::cell::{OnceCell, RefCell};

mod hierarchy;
pub(crate) mod ref_classes;
use ref_classes::RefClasses;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use tine_base::property_key::fold_property_key;
use tine_config::date::{JournalDate, JournalFormat};
use tine_config::ParseConfig;
use tine_names::{refs, PageKind};
use tine_query::atom::{atom_key, property_atoms, Atom, AtomDeduper, AtomFormat};
use tine_query::ir::format_number;
use tine_query::ir::{Attr, CmpOp, Filter, Leaf, ObservedType, Quant, Rel, Value};
use tine_query::path_refs::{
    closure_contains, closure_names, dfs_path_refs, PathRefCounts, RefExpander,
};
use tine_query::registry::Registry;
use tine_query::search_query::Matcher;
use tine_query::text::LikePattern;
use tine_text::{doc::DocBlock, property_refs::property_members};
use unicode_normalization::UnicodeNormalization;

pub(crate) use tine_query::search_query::REGEX_PROGRAM_MAX_BYTES;

/// Patterns that cost real work to build (`(search …)`'s friendly matcher, a
/// `(content-regex …)` regex) compiled ONCE per query rather than per block.
#[derive(Default)]
pub(crate) struct CompiledLeaves {
    matchers: HashMap<String, Matcher>,
    regexes: HashMap<String, Option<regex::Regex>>,
}

impl CompiledLeaves {
    pub(super) fn estimated_bytes(&self) -> usize {
        // regex::Regex exposes no allocation census. Reserve both compilation
        // and lazy DFA ceilings for each successful program, even a tiny one.
        let regexes = self
            .regexes
            .iter()
            .fold(0usize, |bytes, (source, program)| {
                bytes
                    .saturating_add(source.capacity() + 128)
                    .saturating_add(if program.is_some() {
                        2 * REGEX_PROGRAM_MAX_BYTES
                    } else {
                        0
                    })
            });
        self.matchers
            .iter()
            .fold(regexes, |bytes, (source, matcher)| {
                let retained = match matcher {
                    // Friendly and TQL regexes share the program/cache cap.
                    Matcher::Regex(_) => 2 * REGEX_PROGRAM_MAX_BYTES,
                    Matcher::InvalidRegex(error) => error.capacity(),
                    Matcher::Boolean(groups) => groups.iter().fold(
                        groups.capacity()
                            * std::mem::size_of::<Vec<tine_query::search_query::Term>>(),
                        |sum, group| {
                            group.iter().fold(
                                sum + group.capacity()
                                    * std::mem::size_of::<tine_query::search_query::Term>(),
                                |sum, term| sum + term.text.capacity(),
                            )
                        },
                    ),
                    Matcher::Empty => 0,
                };
                bytes
                    .saturating_add(source.capacity() + 128)
                    .saturating_add(retained)
            })
    }

    pub(crate) fn for_query(filter: &Filter) -> CompiledLeaves {
        let mut out = CompiledLeaves::default();
        for source in filter.match_sources() {
            out.matchers
                .entry(source.to_string())
                .or_insert_with(|| Matcher::parse_exact(source));
        }
        filter.any_leaf(&mut |leaf| {
            if let Leaf::Attr {
                attr: Attr::Content,
                op: CmpOp::Regex,
                value: Value::Text { text },
            } = leaf
            {
                out.regexes
                    .entry(text.clone())
                    .or_insert_with(|| compile_regex(text));
            }
            false
        });
        out
    }

    fn match_program(&self, source: &str) -> Option<&Matcher> {
        self.matchers.get(source)
    }

    /// `None` when the pattern did not compile (or exceeded
    /// [`REGEX_PROGRAM_MAX_BYTES`]) — a retained leaf that matches false.
    fn regex(&self, source: &str) -> Option<&regex::Regex> {
        self.regexes.get(source).and_then(Option::as_ref)
    }
}

pub(crate) fn compile_regex(pattern: &str) -> Option<regex::Regex> {
    tine_query::search_query::compile_regex(pattern).ok()
}

/// A SCHEDULED/DEADLINE projection text's day ordinal (`yyyymmdd`), accepting
/// the bracketless projection text and the `<…>` form. Calendar-validated, so a
/// malformed `<2026-13-45 …>` has presence and no day (master `date::planning_day`).
pub(crate) fn planning_day(text: &str) -> Option<i64> {
    let text = text.trim();
    let text = text.strip_prefix('<').unwrap_or(text);
    let date = &text[..text.find([' ', '>']).unwrap_or(text.len())];
    JournalDate::from_iso(date).map(|day| day.ordinal_key())
}

/// A block's planning timestamp: lsdoc's own-line one, else a `MARKER: <…>`
/// anywhere in the block — Martin's model since f5f514878 (`TODO SCHEDULED:
/// <…> text` on one line is an agenda item too), which master's walk lost.
///
/// The inline fallback asks the parser where it may look (I-12): a marker that
/// sits inside a block-level literal (a fenced or `#+BEGIN_` container) or ends
/// a longer word (`UNSCHEDULED:`) is documentation, not planning, and one on a
/// first line of dates alone is title text (`title_dates`). Inline code
/// stays eligible — that is the recorded og deviation. The parse runs only for
/// a block whose text contains the marker and lsdoc found no planning of its own.
fn planning_text<'a>(
    projected: Option<&'a str>,
    raw: &'a str,
    is_org: bool,
    marker: &str,
) -> Option<&'a str> {
    projected.or_else(|| {
        if !raw.contains(marker) {
            return None;
        }
        let regions = tine_text::block_regions::parse(raw, is_org);
        raw.match_indices(marker)
            .filter(|(at, _)| {
                let word_boundary = raw[..*at]
                    .chars()
                    .next_back()
                    .is_none_or(|prev| !(prev.is_alphanumeric() || prev == '_'));
                word_boundary
                    && !(regions.title_dates.iter()).any(|date| date.timestamp.contains(*at))
                    && !regions
                        .literal_blocks
                        .iter()
                        .any(|b| b.kind != "quote" && b.range.contains(*at))
            })
            .map(|(at, _)| raw[at + marker.len()..].trim_start())
            .find(|rest| rest.starts_with('<'))
    })
}

/// One execution's memo of the work a query repeats per block: atomizing a
/// property value (a graph repeats few distinct values across many blocks,
/// and atomizing runs the inline parser), compiling a `LIKE` pattern
/// (folded per call site, compiled once per distinct pattern), and the
/// pre-resolved query date/timestamp bounds (F6: resolved once before the row
/// loop). Dies with the execution; at most [`EvalCache::MAX_ENTRIES`] values
/// are retained (the rest are recomputed).
#[derive(Default)]
pub(crate) struct EvalCache {
    atoms: RefCell<AtomSlots>,
    likes: RefCell<HashMap<String, Rc<LikePattern>>>,
    /// The graph's date answerer ([`reference_day`]), compiled once per
    /// execution: the configuration is fixed for it.
    reference_format: OnceCell<tine_config::date::JournalFormat>,
    /// Reference name -> the journal day it denotes, for the digit-bearing
    /// names only (every other name is no day without a parse).
    reference_days: RefCell<HashMap<String, Option<i64>>>,
    /// Query `Value::Date` day bounds resolved once before the row loop (F6).
    bound_days: RefCell<HashMap<String, Option<i64>>>,
    /// Query `Value::Date` timestamp bounds resolved once before the row loop (F6).
    bound_timestamps: RefCell<HashMap<String, Option<i64>>>,
    /// Execution wall-clock instant (`now`), read once per execution.
    now_ms: OnceCell<i64>,
    /// This execution's reference classes with the snapshot's referenced
    /// spellings of each journal day ([`RefClasses::build`] `spelled`), so a
    /// reference compares by key, not by a date parse. Unset outside an
    /// execution (a memo carry or touch test reads the plan's own classes).
    ref_classes: OnceCell<RefClasses>,
}

/// Indexed by `format == Org`, then source key, then value; looked up by
/// `&str` so a hit allocates nothing.
type AtomSlots = ([HashMap<String, HashMap<String, Rc<[Atom]>>>; 2], usize);

impl EvalCache {
    const MAX_ENTRIES: usize = 65_536;

    /// Fix this execution's reference classes over `graph` (the snapshot it
    /// runs on). Called once, before any page is evaluated.
    pub(crate) fn spell_ref_classes(&self, graph: &crate::model::ReadSnapshot, filter: &Filter) {
        let _ = self.ref_classes.set(RefClasses::build(graph, filter, true));
    }

    /// This execution's reference classes, when [`Self::spell_ref_classes`]
    /// fixed them.
    pub(crate) fn ref_classes(&self) -> Option<&RefClasses> {
        self.ref_classes.get()
    }

    fn get(&self, key: &str, value: &str, format: AtomFormat, config: &ParseConfig) -> Rc<[Atom]> {
        let org = usize::from(format == AtomFormat::Org);
        if let Some(atoms) = self.atoms.borrow().0[org]
            .get(key)
            .and_then(|by| by.get(value))
        {
            return Rc::clone(atoms);
        }
        let atoms: Rc<[Atom]> = property_atoms(key, value, format, config, property_members).into();
        let mut cache = self.atoms.borrow_mut();
        if cache.1 < Self::MAX_ENTRIES {
            cache.1 += 1;
            cache.0[org]
                .entry(key.to_owned())
                .or_default()
                .insert(value.to_owned(), Rc::clone(&atoms));
        }
        atoms
    }

    pub(crate) fn format(&self, config: &ParseConfig) -> &JournalFormat {
        self.reference_format
            .get_or_init(|| config.journal_format())
    }

    pub(crate) fn now_ms(&self) -> i64 {
        *self.now_ms.get_or_init(clock_now_ms)
    }

    /// Resolve every `Value::Date` bound in `filter` once before the row loop
    /// so `compare_day` and `eval_timestamp` do zero allocations per row.
    pub(crate) fn prepare_bounds(&self, filter: &Filter, today: JournalDate, config: &ParseConfig) {
        let resolve = |value: &Value, ts: bool| {
            let one = |lit: &str| {
                if ts {
                    let _ = self.bound_timestamp(lit, today, self.now_ms(), config);
                } else {
                    let _ = self.bound_day(lit, today, config);
                }
            };
            match value {
                Value::Date { literal } => one(literal),
                Value::List { items } => items.iter().for_each(|v| {
                    if let Value::Date { literal } = v {
                        one(literal);
                    }
                }),
                _ => {}
            }
        };
        filter.any_leaf(&mut |leaf| {
            if let Leaf::Attr { attr, value, .. } = leaf {
                match attr {
                    Attr::CreatedAt | Attr::LastModifiedAt => resolve(value, true),
                    Attr::Day | Attr::Scheduled | Attr::Deadline | Attr::Value => {
                        resolve(value, false)
                    }
                    _ => {}
                }
            }
            false
        });
    }

    pub(crate) fn bound_day(
        &self,
        lit: &str,
        today: JournalDate,
        cfg: &ParseConfig,
    ) -> Option<i64> {
        if let Some(&day) = self.bound_days.borrow().get(lit) {
            return day;
        }
        let day = self
            .format(cfg)
            .resolve_token(lit, today)
            .map(|d| d.ordinal_key());
        self.bound_days.borrow_mut().insert(lit.to_owned(), day);
        day
    }

    pub(crate) fn bound_timestamp(
        &self,
        lit: &str,
        today: JournalDate,
        now_ms: i64,
        cfg: &ParseConfig,
    ) -> Option<i64> {
        if let Some(&ts) = self.bound_timestamps.borrow().get(lit) {
            return ts;
        }
        let ts = tine_query::resolve_timestamp_token(lit, today, now_ms, self.format(cfg));
        self.bound_timestamps
            .borrow_mut()
            .insert(lit.to_owned(), ts);
        ts
    }

    /// The journal day reference `name` denotes, read as [`reference_day`]
    /// reads it, each distinct digit-bearing name parsed once per execution
    /// (at most [`Self::MAX_ENTRIES`] retained; the rest are re-parsed).
    pub(crate) fn reference_day(&self, name: &str, config: &ParseConfig) -> Option<i64> {
        if !name.bytes().any(|byte| byte.is_ascii_digit()) {
            return None;
        }
        if let Some(day) = self.reference_days.borrow().get(name) {
            return *day;
        }
        let day = reference_day(name, self.format(config));
        let mut days = self.reference_days.borrow_mut();
        if days.len() < Self::MAX_ENTRIES {
            days.insert(name.to_owned(), day);
        }
        day
    }

    /// `haystack LIKE pattern` (both already folded), compiling each distinct
    /// pattern once per execution: O(pattern) to fold and look up, then
    /// [`LikePattern::matches`]' linear scan.
    fn like(&self, haystack: &str, pattern: &str) -> bool {
        let hit = self.likes.borrow().get(pattern).cloned();
        let compiled = hit.unwrap_or_else(|| {
            let compiled = Rc::new(LikePattern::compile(pattern));
            let mut likes = self.likes.borrow_mut();
            if likes.len() < Self::MAX_ENTRIES {
                likes.insert(pattern.to_owned(), Rc::clone(&compiled));
            }
            compiled
        });
        compiled.matches(haystack)
    }
}

/// Per-page evaluation context: the page row a block row belongs to, plus the
/// evaluation's one `today` (relative date literals stay unresolved in the IR).
pub(crate) struct EvalCtx<'a> {
    hierarchy: OnceCell<hierarchy::Hierarchy<'a>>,
    /// The page's journal-day ordinal (`yyyymmdd`), or `None` for named pages.
    pub(crate) journal: Option<i64>,
    pub(crate) is_journal: bool,
    pub(crate) page_name: &'a str,
    /// `refs::normalize(page_name)`, hoisted out of every `refs` leaf.
    pub(crate) page_key: String,
    pub(crate) page_props: &'a [(String, String)],
    /// Every ordinary block physically owned by this page; the preamble is
    /// represented by `page_props` and is never a block-row element.
    pub(crate) page_roots: &'a [DocBlock],
    pub(crate) today: JournalDate,
    /// The instant `now` names in a `created_at` / `last_modified_at` bound,
    /// epoch milliseconds, read once when this page row's context is built.
    pub(crate) now_ms: i64,
    pub(crate) compiled: &'a CompiledLeaves,
    /// The page's on-disk format: the atomizer parses a property value with the
    /// page's own inline grammar (§6.2 E4).
    pub(crate) format: AtomFormat,
    pub(crate) config: &'a ParseConfig,
    /// ONE coherent registry snapshot for the whole query (§6.2).
    pub(crate) registry: &'a Registry,
    /// Every page key some page's `tags::` names: the graph-wide answer behind
    /// `used_as_tag` (OG `(all-page-tags)`). Empty unless the plan reads it.
    pub(crate) tag_targets: &'a HashSet<String>,
    /// This execution's `links` / `linked_by` / `near` answers (graph-wide,
    /// computed before any row; empty unless the plan reads links).
    pub(crate) links: &'a super::link_graph::LinkAnswers,
    /// This row's link-table node when the caller already knows it (every
    /// row evaluated while building a link answer).
    /// `None`: look the node up by `(is_journal, page_key)`.
    pub(crate) link_node: Option<u32>,
    pub(crate) cache: &'a EvalCache,
    /// What each reference operand of the plan names (its alias class and
    /// journal days, D-20261019-Q8); [`RefClasses::none`] compares literally.
    pub(crate) ref_classes: &'a RefClasses,
}

impl<'a> EvalCtx<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        name: &'a str,
        kind: PageKind,
        journal: Option<i64>,
        page_props: &'a [(String, String)],
        page_roots: &'a [DocBlock],
        format: AtomFormat,
        today: JournalDate,
        compiled: &'a CompiledLeaves,
        config: &'a ParseConfig,
        registry: &'a Registry,
        tag_targets: &'a HashSet<String>,
        links: &'a super::link_graph::LinkAnswers,
        cache: &'a EvalCache,
        ref_classes: &'a RefClasses,
    ) -> Self {
        EvalCtx {
            hierarchy: OnceCell::new(),
            journal,
            is_journal: kind == PageKind::Journal,
            page_name: name,
            page_key: refs::normalize(name),
            page_props,
            page_roots,
            today,
            now_ms: cache.now_ms(),
            compiled,
            format,
            config,
            registry,
            tag_targets,
            links,
            link_node: None,
            cache,
            ref_classes,
        }
    }

    /// The same row, known to be link-table node `node`.
    pub(crate) fn with_link_node(mut self, node: u32) -> Self {
        self.link_node = Some(node);
        self
    }

    fn bound_ctx(&self) -> (&EvalCache, JournalDate, &ParseConfig) {
        (self.cache, self.today, self.config)
    }
}

/// Whether this query reads `:block/path-refs`, i.e. whether the walk has to
/// maintain the ancestor-ref counters at all.
pub(crate) fn uses_path_refs(filter: &Filter) -> bool {
    filter.any_leaf(&mut |leaf| matches!(leaf, Leaf::Rel { rel: Rel::Refs, .. }))
}

fn doc_children(block: &DocBlock) -> &[DocBlock] {
    &block.children
}

fn doc_refs(block: &DocBlock) -> &[String] {
    &block.projection().refs_norm()
}

pub(crate) struct Ns;

impl RefExpander for Ns {
    fn expand<'a>(&self, name: &'a str) -> impl Iterator<Item = &'a str> {
        refs::namespace_refs(name)
    }
}

/// The ONE path-refs traversal over a document forest (`tine_query::path_refs::dfs_path_refs`),
/// with the ancestor multiset in hand per block.
pub(crate) fn walk_path_refs<'a, V>(blocks: &'a [DocBlock], track: bool, visitor: &mut V)
where
    V: tine_query::path_refs::PathRefVisitor<'a, DocBlock>,
{
    let mut counts = PathRefCounts::new();
    dfs_path_refs(
        blocks,
        &doc_children,
        &doc_refs,
        &Ns,
        &mut counts,
        track,
        visitor,
    );
}

/// Evaluate a filter against one BLOCK row.
pub(crate) fn eval_block(
    filter: &Filter,
    block: &DocBlock,
    ancestor_refs: &PathRefCounts,
    ctx: &EvalCtx,
) -> bool {
    match filter {
        Filter::And { items } => items
            .iter()
            .all(|item| eval_block(item, block, ancestor_refs, ctx)),
        Filter::Or { items } => items
            .iter()
            .any(|item| eval_block(item, block, ancestor_refs, ctx)),
        Filter::Not { inner } => !eval_block(inner, block, ancestor_refs, ctx),
        Filter::True => true,
        // A `Raw` span is never satisfiable: the query carrying it is invalid and
        // returns nothing, and this keeps `not(<raw>)` from inventing matches.
        Filter::False | Filter::Raw { .. } => false,
        // `Off` is removed by `Query::evaluable_filter()` before evaluation.
        Filter::Off { .. } => true,
        Filter::Leaf { leaf } => eval_block_leaf(leaf, block, ancestor_refs, ctx),
    }
}

fn eval_block_leaf(
    leaf: &Leaf,
    block: &DocBlock,
    ancestor_refs: &PathRefCounts,
    ctx: &EvalCtx,
) -> bool {
    match leaf {
        Leaf::Attr { attr, op, value } => match attr {
            Attr::Content => eval_content(*op, value, block, ctx),
            Attr::Task => eval_optional_text(*op, value, block.marker(), ctx),
            Attr::Priority => eval_optional_text(*op, value, block.priority(), ctx),
            Attr::Scheduled => eval_planning(
                *op,
                value,
                planning_text(
                    block.projection().scheduled().as_deref(),
                    block.raw(),
                    block.is_org(),
                    "SCHEDULED:",
                ),
                ctx,
            ),
            Attr::Deadline => eval_planning(
                *op,
                value,
                planning_text(
                    block.projection().deadline().as_deref(),
                    block.raw(),
                    block.is_org(),
                    "DEADLINE:",
                ),
                ctx,
            ),
            Attr::CreatedAt => eval_timestamp(
                *op,
                value,
                block.projection().properties(),
                CREATED_KEYS,
                ctx,
            ),
            Attr::LastModifiedAt => eval_timestamp(
                *op,
                value,
                block.projection().properties(),
                MODIFIED_KEYS,
                ctx,
            ),
            // Page attributes only ever appear under a `page` relation, and the
            // property-element attributes only under `props`.
            _ => false,
        },
        Leaf::Rel { rel, quant, pred } => match rel {
            Rel::Refs => eval_refs(*quant, pred, block, ancestor_refs, ctx),
            Rel::DirectRefs => {
                // OG graph-parser/block.cljs::with-page-refs also adds the
                // marker, priority and namespace prefixes to direct refs.
                let names = block
                    .projection()
                    .refs_norm()
                    .iter()
                    .map(String::as_str)
                    .chain(block.marker())
                    .chain(block.priority())
                    .flat_map(refs::namespace_refs);
                quantify(*quant, names, |name| eval_direct_ref(pred, name, ctx))
            }
            Rel::Tags => quantify(*quant, block.projection().tags().iter(), |tag| {
                eval_name_element(pred, tag)
            }),
            Rel::Props => eval_props(*quant, pred, &block.projection().properties(), ctx),
            Rel::Children | Rel::Parent | Rel::Ancestors | Rel::Descendants => ctx
                .hierarchy
                .get_or_init(|| hierarchy::Hierarchy::new(ctx.page_roots))
                .evaluate(*rel, *quant, pred, block, ctx),
            // To-one: the page row is exactly one element.
            Rel::Page => {
                let hit = eval_page(pred, ctx);
                match quant {
                    Quant::Any | Quant::Every => hit,
                    Quant::None => !hit,
                }
            }
            // Page-row relations; a block-anchored walk never sees them.
            Rel::Blocks | Rel::Links | Rel::LinkedBy => false,
        },
        // A page condition: reached from a block row only through `page(…)`.
        Leaf::Near { .. } => false,
        Leaf::Exists { .. } => ctx.links.exists(leaf),
    }
}

/// Evaluate a filter against one PAGE row.
pub(crate) fn eval_page(filter: &Filter, ctx: &EvalCtx) -> bool {
    match filter {
        Filter::And { items } => items.iter().all(|item| eval_page(item, ctx)),
        Filter::Or { items } => items.iter().any(|item| eval_page(item, ctx)),
        Filter::Not { inner } => !eval_page(inner, ctx),
        Filter::True => true,
        Filter::False | Filter::Raw { .. } => false,
        Filter::Off { .. } => true,
        Filter::Leaf { leaf } => match leaf {
            Leaf::Attr { attr, op, value } => match attr {
                Attr::Name => eval_page_name(*op, value, ctx.page_name, ctx),
                Attr::Journal => {
                    let wanted = value.as_bool();
                    match op {
                        CmpOp::Eq => wanted.is_some_and(|wanted| ctx.is_journal == wanted),
                        CmpOp::NotEq => wanted.is_some_and(|wanted| ctx.is_journal != wanted),
                        _ => false,
                    }
                }
                Attr::Day => eval_day(*op, value, ctx.journal, Some(ctx.bound_ctx())),
                Attr::UsedAsTag => {
                    let used = ctx.tag_targets.contains(&ctx.page_key);
                    match (op, value.as_bool()) {
                        (CmpOp::Eq, Some(wanted)) => used == wanted,
                        (CmpOp::NotEq, Some(wanted)) => used != wanted,
                        _ => false,
                    }
                }
                Attr::Namespace => {
                    // The immediate parent segment (Tine-only, M20). Declared
                    // different question (I-12, census Q10): "which page is my
                    // direct parent", not namespace closure
                    // (`refs::namespace_refs`, which every reference leaf
                    // walks); the advanced `namespace` rule matches every
                    // depth on purpose.
                    let parent = ctx
                        .page_key
                        .rsplit_once('/')
                        .map(|(head, _)| head.to_string());
                    // The parent is a normalized page key, so an equality
                    // operand is normalized the same way (case, NFC): `Ünï`
                    // must find `ünï/child` as every other page-name compare.
                    match (op, value.as_text(), parent.as_deref()) {
                        (CmpOp::Eq, Some(text), actual) => actual
                            .is_some_and(|actual| actual == tine_names::page_key(text).as_str()),
                        (CmpOp::NotEq, Some(text), actual) => actual
                            .is_some_and(|actual| actual != tine_names::page_key(text).as_str()),
                        _ => eval_optional_text(*op, value, parent.as_deref(), ctx),
                    }
                }
                _ => false,
            },
            Leaf::Near { .. } => ctx
                .links
                .near(leaf, ctx.link_node, &ctx.page_key, ctx.is_journal),
            Leaf::Exists { .. } => ctx.links.exists(leaf),
            Leaf::Rel { rel, quant, pred } => match rel {
                Rel::Props => eval_props(*quant, pred, ctx.page_props, ctx),
                Rel::Blocks => eval_page_blocks(*quant, pred, ctx),
                Rel::Links | Rel::LinkedBy => ctx.links.related(
                    leaf,
                    *rel,
                    *quant,
                    ctx.link_node,
                    &ctx.page_key,
                    ctx.is_journal,
                ),
                // A `page` hop from a page row is the row itself (og.rs
                // `rebase_to_page`; the TQL printer collapses it the same way).
                // The builder's page conditions carry it at `@page` (GH #619 c6).
                Rel::Page => {
                    let hit = eval_page(pred, ctx);
                    match quant {
                        Quant::Any | Quant::Every => hit,
                        Quant::None => !hit,
                    }
                }
                // No accepted page-row syntax reads a page's own refs or tags.
                _ => false,
            },
        },
    }
}

/// Quantify over every ordinary block physically owned by this page. Each block
/// is a fresh anchor for its `refs` closure; result-parent suppression does not
/// participate.
fn eval_page_blocks(quant: Quant, pred: &Filter, ctx: &EvalCtx) -> bool {
    let mut answer = !matches!(quant, Quant::Any);
    let mut visit = |block: &DocBlock, ancestors: &PathRefCounts| {
        let hit = eval_block(pred, block, ancestors, ctx);
        match quant {
            Quant::Any => answer |= hit,
            Quant::Every => answer &= hit,
            Quant::None => answer &= !hit,
        }
    };
    walk_path_refs(ctx.page_roots, uses_path_refs(pred), &mut visit);
    answer
}

/// `Any` false / `Every` true on an empty collection (OData §5.1.1.13, Q5).
fn quantify<T>(
    quant: Quant,
    mut items: impl Iterator<Item = T>,
    mut test: impl FnMut(T) -> bool,
) -> bool {
    match quant {
        Quant::Any => items.any(&mut test),
        Quant::None => !items.any(&mut test),
        Quant::Every => items.all(&mut test),
    }
}

/// The journal day a referenced page NAME denotes: OG graph-parser
/// `block.cljs::page-name->map` gives a referenced journal its day even before
/// a journal file exists. `format` is the graph's one date answerer
/// (`Config::journal_format`, the native list incl. the configured file-name
/// format: D-20261102-JDL, a deliberate deviation from OG's title-only list),
/// so the query `journal`/`day` facts agree with what the link opens.
///
/// Every accepted spelling has a numeric year and day (`Format::parse` reads
/// both as ASCII digits), so a name without a digit is never a day. That is
/// what lets a page with no digit-bearing reference be skipped unparsed
/// (`Plan::skips`), task markers and priorities included.
pub(crate) fn reference_day(name: &str, format: &JournalFormat) -> Option<i64> {
    format.parse_written(name).map(|date| date.ordinal_key())
}

/// One `journal` / `day` comparison of a reference element whose name denotes
/// `day` (`None`: not a journal day). The one answer for a reference's date
/// facts, shared by the walk and the page narrowing.
fn reference_date_leaf(
    attr: Attr,
    op: CmpOp,
    value: &Value,
    day: Option<i64>,
    bounds: Option<(&EvalCache, JournalDate, &ParseConfig)>,
) -> bool {
    match attr {
        Attr::Journal => match value {
            Value::Bool { value } => match op {
                CmpOp::Eq => day.is_some() == *value,
                CmpOp::NotEq => day.is_some() != *value,
                _ => false,
            },
            _ => false,
        },
        _ => eval_day(op, value, day, bounds),
    }
}

/// `pred` over a reference known only by the day its name denotes: `Some`
/// when every leaf of `pred` is a `journal` / `day` comparison (the answer
/// then cannot depend on anything else), `None` when some leaf reads the name.
pub(crate) fn reference_date_pred(
    pred: &Filter,
    day: Option<i64>,
    bounds: Option<(&EvalCache, JournalDate, &ParseConfig)>,
) -> Option<bool> {
    match pred {
        Filter::True => Some(true),
        Filter::False => Some(false),
        Filter::And { items } => items.iter().try_fold(true, |all, item| {
            Some(reference_date_pred(item, day, bounds)? && all)
        }),
        Filter::Or { items } => items.iter().try_fold(false, |any, item| {
            Some(reference_date_pred(item, day, bounds)? || any)
        }),
        Filter::Not { inner } => reference_date_pred(inner, day, bounds).map(|hit| !hit),
        Filter::Leaf {
            leaf:
                Leaf::Attr {
                    attr: attr @ (Attr::Journal | Attr::Day),
                    op,
                    value,
                },
        } => Some(reference_date_leaf(*attr, *op, value, day, bounds)),
        _ => None,
    }
}

/// Direct page references also expose OG's derived journal metadata. Reads
/// the existing direct-ref projection; never scans the graph per block.
fn eval_direct_ref(pred: &Filter, name: &str, ctx: &EvalCtx) -> bool {
    match pred {
        Filter::And { items } => items.iter().all(|item| eval_direct_ref(item, name, ctx)),
        Filter::Or { items } => items.iter().any(|item| eval_direct_ref(item, name, ctx)),
        Filter::Not { inner } => !eval_direct_ref(inner, name, ctx),
        Filter::Leaf {
            leaf:
                Leaf::Attr {
                    attr: attr @ (Attr::Journal | Attr::Day),
                    op,
                    value,
                },
        } => reference_date_leaf(
            *attr,
            *op,
            value,
            ctx.cache.reference_day(name, ctx.config),
            Some(ctx.bound_ctx()),
        ),
        _ => eval_ref_element(pred, name, ctx),
    }
}

/// A reference element (`refs`, `direct_refs`) exposes its name; `name = A`
/// holds for every name of A's alias group and every spelling of a journal
/// day in it (D-20261019-Q8, S10/S12; [`RefClasses`]).
/// `direct_refs` (TQL `direct_ref`, advanced `:block/refs`) expands the same
/// way: "references A through the block's own refs" is still a reference
/// to A (QL-3, ruled 2026-11-03).
fn eval_ref_element(pred: &Filter, name: &str, ctx: &EvalCtx) -> bool {
    match pred {
        Filter::And { items } => items.iter().all(|item| eval_ref_element(item, name, ctx)),
        Filter::Or { items } => items.iter().any(|item| eval_ref_element(item, name, ctx)),
        Filter::Not { inner } => !eval_ref_element(inner, name, ctx),
        Filter::Leaf {
            leaf:
                Leaf::Attr {
                    attr: Attr::Name,
                    op: CmpOp::Eq,
                    value: Value::Text { text },
                },
        } => match ctx.ref_classes.class(text) {
            Some(class) => class.holds(tine_names::page_key(name).as_str(), |key| {
                ctx.cache.reference_day(key, ctx.config)
            }),
            None => tine_names::page_key(name) == tine_names::page_key(text),
        },
        _ => eval_name_element(pred, name),
    }
}

/// Whether the path-refs closure of a block (its own references with their
/// namespace prefixes, its ancestors', and its page) holds a name of the
/// operand's class: the `[[A]]` fast path of [`eval_refs`].
fn closure_holds(
    operand: &str,
    page_key: &str,
    own: &[String],
    ancestors: &PathRefCounts,
    ctx: &EvalCtx,
) -> bool {
    let Some(class) = ctx.ref_classes.class(operand) else {
        return closure_contains(page_key, own, ancestors, &Ns, &refs::normalize(operand));
    };
    if class
        .keys()
        .any(|key| closure_contains(page_key, own, ancestors, &Ns, key))
    {
        return true;
    }
    class.has_days()
        && own
            .iter()
            .flat_map(|name| refs::namespace_refs(name))
            .chain(ancestors.keys().map(String::as_str))
            .chain(std::iter::once(page_key))
            .any(|name| class.holds(name, |key| ctx.cache.reference_day(key, ctx.config)))
}

/// Tag elements expose only their name, compared literally: block
/// `tag("x")` is a declared different question from `refs` (I-12), like
/// `(page-tags x)` (KI2).
fn eval_name_element(pred: &Filter, name: &str) -> bool {
    match pred {
        Filter::True => true,
        Filter::False => false,
        Filter::And { items } => items.iter().all(|item| eval_name_element(item, name)),
        Filter::Or { items } => items.iter().any(|item| eval_name_element(item, name)),
        Filter::Not { inner } => !eval_name_element(inner, name),
        Filter::Leaf {
            leaf:
                Leaf::Attr {
                    attr: Attr::Name,
                    op: CmpOp::Eq,
                    value: Value::Text { text },
                },
        } => tine_names::page_key(name) == tine_names::page_key(text),
        _ => false,
    }
}

/// `refs` is OG's `:block/path-refs`: this block's refs, every ancestor's, and
/// the page it lives on. The `name = 'x'` predicate is answered by membership.
fn eval_refs(
    quant: Quant,
    pred: &Filter,
    block: &DocBlock,
    ancestor_refs: &PathRefCounts,
    ctx: &EvalCtx,
) -> bool {
    let own = &block.projection().refs_norm();
    if let Some(name) = single_ref_name(pred) {
        let hit = closure_holds(name, &ctx.page_key, own, ancestor_refs, ctx);
        return match quant {
            Quant::Any | Quant::Every => hit,
            Quant::None => !hit,
        };
    }
    let names = closure_names(&ctx.page_key, own, ancestor_refs, &Ns);
    quantify(quant, names.iter(), |name| {
        eval_ref_element(pred, name, ctx)
    })
}

/// The `name = 'x'` shape both `[[x]]` and `#x` produce.
pub(crate) fn single_ref_name(pred: &Filter) -> Option<&str> {
    match pred {
        Filter::Leaf {
            leaf:
                Leaf::Attr {
                    attr: Attr::Name,
                    op: CmpOp::Eq,
                    value: Value::Text { text },
                },
        } => Some(text),
        _ => None,
    }
}

/// The five forms of §3.3, evaluated over the owner's property rows. The
/// quantifier ranges over the atoms of one key, never over `(key, value)` pairs.
fn eval_props(quant: Quant, pred: &Filter, properties: &[(String, String)], ctx: &EvalCtx) -> bool {
    // An owner with no property rows has no atoms under any key: only `none`
    // holds (bare presence, atom tests and atom counts are all scoped by
    // presence). Most blocks take this exit, before any allocation.
    if properties.is_empty() {
        return matches!(quant, Quant::None) && pred.props_key().is_some();
    }
    let Some(key) = pred.props_key() else {
        return false;
    };
    let key_norm = fold_property_key(&key);
    let mut rows: Vec<&str> = Vec::new();
    let mut source_key: &str = key.as_str();
    for (name, value) in properties {
        if tine_base::property_key::normalized_property_key_eq(name, &key_norm) {
            source_key = name.as_str();
            rows.push(value.as_str());
        }
    }
    let present = !rows.is_empty();
    let Some(test) = pred.props_atom_test() else {
        return match quant {
            Quant::Any | Quant::Every => present,
            Quant::None => !present,
        };
    };
    let atoms = flatten_atoms(source_key, &rows, ctx);
    if let Some(hit) = eval_atom_count_test(&test, present, atoms.len()) {
        return match quant {
            Quant::Any | Quant::Every => hit,
            Quant::None => !hit,
        };
    }
    // OG compares `tags`/`alias`/`aliases` values by lower-cased page identity;
    // the production comparison already folds case for every text atom, so
    // master's per-key case switch is the identity here.
    let effective = ctx
        .registry
        .effective_type(&key_norm)
        .unwrap_or(ObservedType::Text);
    let matches = |atom: &Atom| eval_atom_test(&test, atom, effective, ctx);
    match quant {
        Quant::Any => atoms.iter().any(matches),
        Quant::None => !atoms.iter().any(matches),
        // Present, and no atom violates; an uncoercible atom IS a violator.
        Quant::Every => present && atoms.iter().all(matches),
    }
}

/// §5.8's flattening: atomize each source row of the key in source order,
/// concatenate, de-duplicate by atom key with first occurrence winning.
fn flatten_atoms(source_key: &str, rows: &[&str], ctx: &EvalCtx) -> Vec<Atom> {
    let mut out: Vec<Atom> = Vec::new();
    let mut seen = AtomDeduper::default();
    for value in rows {
        for atom in ctx
            .cache
            .get(source_key, value, ctx.format, ctx.config)
            .iter()
        {
            if !seen.admit(&atom.key) {
                continue;
            }
            let ordinal = out.len() as u32;
            out.push(Atom {
                ordinal,
                ..atom.clone()
            });
        }
    }
    out
}

/// `Some(truth)` when the test reads only `atom_count`.
fn eval_atom_count_test(test: &Filter, present: bool, count: usize) -> Option<bool> {
    let Filter::Leaf {
        leaf:
            Leaf::Attr {
                attr: Attr::AtomCount,
                op,
                value: Value::Number { number },
            },
    } = test
    else {
        return None;
    };
    let count = count as f64;
    let hit = match op {
        CmpOp::Eq => count == *number,
        CmpOp::NotEq => count != *number,
        CmpOp::Gt => count > *number,
        CmpOp::Ge => count >= *number,
        CmpOp::Lt => count < *number,
        CmpOp::Le => count <= *number,
        _ => return None,
    };
    // Cardinality is scoped by presence: an absent key has no blank value.
    Some(present && hit)
}

fn eval_atom_test(test: &Filter, atom: &Atom, effective: ObservedType, ctx: &EvalCtx) -> bool {
    match test {
        Filter::True | Filter::Off { .. } => true,
        Filter::False | Filter::Raw { .. } => false,
        Filter::And { items } => items
            .iter()
            .all(|item| eval_atom_test(item, atom, effective, ctx)),
        Filter::Or { items } => items
            .iter()
            .any(|item| eval_atom_test(item, atom, effective, ctx)),
        Filter::Not { inner } => !eval_atom_test(inner, atom, effective, ctx),
        Filter::Leaf {
            leaf: Leaf::Attr { attr, op, value },
        } => match attr {
            Attr::Value => eval_atom_value(*op, value, atom, effective, ctx),
            // The leaf's own key-scoping conjunct, already applied by `eval_props`.
            Attr::Key => true,
            _ => false,
        },
        Filter::Leaf { .. } => false,
    }
}

/// One `atom op value` comparison, coerced by the key's effective type (§6.3).
/// An atom whose typed value is absent fails EVERY comparison, including `!=`.
fn eval_atom_value(
    op: CmpOp,
    value: &Value,
    atom: &Atom,
    effective: ObservedType,
    ctx: &EvalCtx,
) -> bool {
    if op == CmpOp::IsSet {
        return true;
    }
    let typed = match effective {
        ObservedType::Number => atom.num.is_some_and(|num| compare_number(op, value, num)),
        ObservedType::Date => atom
            .day
            .is_some_and(|day| compare_day(op, value, day, ctx.cache, ctx.today, ctx.config)),
        _ => return compare_atom_text(op, value, &atom.key, ctx),
    };
    // An OG `(property key value)` literal is text, and OG compares it as a
    // string: a date- or number-typed key still equals its exact text (og
    // parity; master's typed-only comparison missed `done_at:: 2026-07-19`).
    typed
        || (op == CmpOp::Eq
            && matches!(value, Value::Text { .. })
            && compare_atom_text(op, value, &atom.key, ctx))
}

fn compare_number(op: CmpOp, value: &Value, num: f64) -> bool {
    let operand = |value: &Value| match value {
        Value::Number { number } => Some(*number),
        Value::Text { text } => text.trim().parse::<f64>().ok().filter(|n| n.is_finite()),
        Value::Date { literal } => literal.trim().parse::<f64>().ok().filter(|n| n.is_finite()),
        _ => None,
    };
    let listed = |items: &[Value]| items.iter().any(|item| operand(item) == Some(num));
    match op {
        CmpOp::Between => match value {
            Value::List { items } if items.len() == 2 => {
                match (operand(&items[0]), operand(&items[1])) {
                    (Some(low), Some(high)) => {
                        let (low, high) = if low > high { (high, low) } else { (low, high) };
                        num >= low && num <= high
                    }
                    _ => false,
                }
            }
            _ => false,
        },
        CmpOp::In => value.as_list().is_some_and(listed),
        CmpOp::NotIn => value.as_list().is_some_and(|items| !listed(items)),
        CmpOp::Eq => operand(value).is_some_and(|bound| num == bound),
        CmpOp::NotEq => operand(value).is_some_and(|bound| num != bound),
        CmpOp::Lt => operand(value).is_some_and(|bound| num < bound),
        CmpOp::Le => operand(value).is_some_and(|bound| num <= bound),
        CmpOp::Gt => operand(value).is_some_and(|bound| num > bound),
        CmpOp::Ge => operand(value).is_some_and(|bound| num >= bound),
        _ => false,
    }
}

fn compare_atom_text(op: CmpOp, value: &Value, key: &str, ctx: &EvalCtx) -> bool {
    let operand = |value: &Value| match value {
        Value::Text { text } => Some(atom_key(text)),
        Value::Number { number } => Some(atom_key(&format_number(*number))),
        Value::Date { literal } => Some(atom_key(literal)),
        Value::Bool { value } => Some(value.to_string()),
        _ => None,
    };
    let listed = |items: &[Value]| {
        items
            .iter()
            .any(|item| operand(item).is_some_and(|item| item == key))
    };
    match op {
        CmpOp::In => value.as_list().is_some_and(listed),
        CmpOp::NotIn => value.as_list().is_some_and(|items| !listed(items)),
        CmpOp::Like => operand(value).is_some_and(|pattern| ctx.cache.like(key, &pattern)),
        CmpOp::StartsWith => operand(value).is_some_and(|prefix| key.starts_with(&prefix)),
        CmpOp::Eq => operand(value).is_some_and(|operand| key == operand),
        // K3: `!=` is "coercible AND unequal"; a text atom always coerces.
        CmpOp::NotEq => operand(value).is_some_and(|operand| key != operand),
        _ => false,
    }
}

fn eval_content(op: CmpOp, value: &Value, block: &DocBlock, ctx: &EvalCtx) -> bool {
    // OG query_dsl/build-block-content → rules.cljc block-content uses
    // includes? on raw :block/content. D4 keeps deliberate queries exact;
    // search and find keep their own folding policy.
    // Only canonical composition is normalized (NFC): precomposed and
    // decomposed `é` are the same text; case and accents stay significant.
    use tine_base::search_fold::exact_text;
    let raw = block.raw();
    let body = &*exact_text(raw);
    let text = || value.as_text().map(exact_text);
    let listed = |items: &[Value]| {
        items
            .iter()
            .any(|item| item.as_text().map(exact_text).as_deref() == Some(body))
    };
    match op {
        CmpOp::Like => text().is_some_and(|pattern| ctx.cache.like(body, &pattern)),
        CmpOp::StartsWith => text().is_some_and(|prefix| body.starts_with(&*prefix)),
        CmpOp::Eq => text().is_some_and(|text| body == text),
        CmpOp::NotEq => text().is_some_and(|text| body != text),
        CmpOp::In => value.as_list().is_some_and(listed),
        CmpOp::NotIn => value.as_list().is_some_and(|items| !listed(items)),
        // §5.10: an empty or invalid Match is a FALSE leaf.
        CmpOp::Match => value.as_text().is_some_and(|text| {
            ctx.compiled
                .match_program(text)
                .is_some_and(|m| m.matches(body, raw))
        }),
        // An invalid (or over-limit) regex is retained but matches nothing.
        CmpOp::Regex => value
            .as_text()
            .is_some_and(|text| ctx.compiled.regex(text).is_some_and(|r| r.is_match(raw))),
        _ => false,
    }
}

/// A comparison on an OPTIONAL text attribute (`task`, `priority`, page
/// `namespace`). Absent makes every comparison false (§3.4).
fn eval_optional_text(op: CmpOp, value: &Value, actual: Option<&str>, ctx: &EvalCtx) -> bool {
    let text = value.as_text();
    let listed = |actual: &str| {
        value.as_list().map(|items| {
            items.iter().any(|item| {
                item.as_text()
                    .is_some_and(|text| actual.eq_ignore_ascii_case(text))
            })
        })
    };
    match op {
        CmpOp::IsSet => actual.is_some(),
        CmpOp::IsNotSet => actual.is_none(),
        CmpOp::Eq => actual
            .zip(text)
            .is_some_and(|(actual, text)| actual.eq_ignore_ascii_case(text)),
        CmpOp::NotEq => actual
            .zip(text)
            .is_some_and(|(actual, text)| !actual.eq_ignore_ascii_case(text)),
        CmpOp::In => actual.and_then(listed).unwrap_or(false),
        CmpOp::NotIn => actual.and_then(listed).is_some_and(|hit| !hit),
        CmpOp::Like => actual.zip(text).is_some_and(|(actual, text)| {
            ctx.cache
                .like(&actual.to_ascii_lowercase(), &text.to_ascii_lowercase())
        }),
        CmpOp::StartsWith => actual.zip(text).is_some_and(|(actual, text)| {
            actual
                .to_ascii_lowercase()
                .starts_with(&text.to_ascii_lowercase())
        }),
        _ => false,
    }
}

/// `name` / `page` compare the literal name (no alias expansion,
/// D-20261019-Q8) through the page key, which folds a date spelling onto its
/// journal (S12): `(page "2026-10-26")` names the Oct 26th, 2026 journal,
/// read by the graph's one date answerer ([`reference_day`]). An ordinary
/// page named like a date keeps its own name (P2).
fn eval_page_name(op: CmpOp, value: &Value, page_name: &str, ctx: &EvalCtx) -> bool {
    let key = tine_names::page_key(page_name);
    let text = value.as_text();
    let names = |text: &str| {
        let requested = tine_names::page_key(text);
        if ctx.ref_classes.ordinary_claim(requested.as_str()) {
            return !ctx.is_journal && key == requested;
        }
        key == requested
            || (ctx.is_journal
                && ctx.journal.is_some()
                && ctx.cache.reference_day(text, ctx.config) == ctx.journal)
    };
    let listed = || {
        value
            .as_list()
            .map(|items| items.iter().any(|item| item.as_text().is_some_and(names)))
    };
    match op {
        CmpOp::Eq => text.is_some_and(names),
        CmpOp::NotEq => text.is_some_and(|text| !names(text)),
        CmpOp::StartsWith => {
            text.is_some_and(|text| key.as_str().starts_with(&page_prefix_key(text)))
        }
        // A LIKE pattern keeps its boundary slashes: they are pattern text.
        // Declared different question (I-12, census Q1): this folds a PATTERN
        // to match against the page_key, it does not name a page, so it keeps
        // edge whitespace and slashes that page_key would strip.
        CmpOp::Like => text.is_some_and(|text| {
            ctx.cache
                .like(key.as_str(), &text.to_lowercase().nfc().collect::<String>())
        }),
        CmpOp::In => listed().unwrap_or(false),
        CmpOp::NotIn => listed().is_some_and(|hit| !hit),
        _ => false,
    }
}

/// The page-identity fold applied to a PREFIX: a trailing `/` is the namespace
/// boundary and survives the fold, so `(namespace Proj)` does not match `Proj`.
fn page_prefix_key(text: &str) -> String {
    match text.strip_suffix('/') {
        Some(head) => format!("{}/", tine_names::page_key(head)),
        None => tine_names::page_key(text).into_string(),
    }
}

fn eval_day(
    op: CmpOp,
    value: &Value,
    day: Option<i64>,
    bounds: Option<(&EvalCache, JournalDate, &ParseConfig)>,
) -> bool {
    match op {
        CmpOp::IsSet => day.is_some(),
        CmpOp::IsNotSet => day.is_none(),
        _ => day.is_some_and(|day| {
            let (cache, today, config) = bounds.expect("bounds required when day is Some");
            compare_day(op, value, day, cache, today, config)
        }),
    }
}

/// A planning-date comparison. Presence IS a projected timestamp (G2); a
/// malformed timestamp has presence but no day (E1).
fn eval_planning(op: CmpOp, value: &Value, text: Option<&str>, ctx: &EvalCtx) -> bool {
    match op {
        CmpOp::IsSet => text.is_some(),
        CmpOp::IsNotSet => text.is_none(),
        _ => text
            .and_then(planning_day)
            .is_some_and(|day| compare_day(op, value, day, ctx.cache, ctx.today, ctx.config)),
    }
}

/// The property spellings of a block's creation / modification instant, in the
/// normal form (`-`, lowercase). OG writes `created-at` / `last-modified-at`;
/// `created_at` / `last_modified_at` is the underscore spelling its `between`
/// keys use. Both read (Tine superset).
const CREATED_KEYS: &[&str] = &["created-at", "created_at"];
const MODIFIED_KEYS: &[&str] = &["last-modified-at", "last_modified_at"];

/// The wall clock in epoch milliseconds (OG `util/time-ms`).
fn clock_now_ms() -> i64 {
    tine_base::clock::system_now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// A timestamp-property comparison. Presence is the property's presence; a
/// value that is not a whole number of milliseconds has presence but no
/// instant, so it fails every comparison. `between` is OG's half-open range:
/// the lower bound inclusive, the upper exclusive, the two bounds sorted
/// (`build-between-three-arg`); both bounds must resolve.
fn eval_timestamp(
    op: CmpOp,
    value: &Value,
    properties: &[(String, String)],
    keys: &[&str],
    ctx: &EvalCtx,
) -> bool {
    let raw = properties
        .iter()
        .find(|(key, _)| keys.iter().any(|wanted| key.eq_ignore_ascii_case(wanted)))
        .map(|(_, raw)| raw.trim());
    match op {
        CmpOp::IsSet => return raw.is_some(),
        CmpOp::IsNotSet => return raw.is_none(),
        _ => {}
    }
    let Some(at) = raw.and_then(|raw| raw.parse::<i64>().ok()) else {
        return false;
    };
    let resolve = |value: &Value| match value {
        Value::Date { literal } => ctx
            .cache
            .bound_timestamp(literal, ctx.today, ctx.now_ms, ctx.config),
        Value::Number { number } => Some(*number as i64),
        _ => None,
    };
    match op {
        CmpOp::Between => match value {
            Value::List { items } if items.len() == 2 => {
                match (resolve(&items[0]), resolve(&items[1])) {
                    (Some(a), Some(b)) => {
                        let (low, high) = if a > b { (b, a) } else { (a, b) };
                        at >= low && at < high
                    }
                    _ => false,
                }
            }
            _ => false,
        },
        CmpOp::Ge => resolve(value).is_some_and(|bound| at >= bound),
        CmpOp::Le => resolve(value).is_some_and(|bound| at <= bound),
        CmpOp::Gt => resolve(value).is_some_and(|bound| at > bound),
        CmpOp::Lt => resolve(value).is_some_and(|bound| at < bound),
        CmpOp::Eq => resolve(value).is_some_and(|bound| at == bound),
        CmpOp::NotEq => resolve(value).is_some_and(|bound| at != bound),
        _ => false,
    }
}

fn compare_day(
    op: CmpOp,
    value: &Value,
    day: i64,
    cache: &EvalCache,
    today: JournalDate,
    config: &ParseConfig,
) -> bool {
    let resolve = |value: &Value| match value {
        Value::Date { literal } => cache.bound_day(literal, today, config),
        Value::Number { number } => Some(*number as i64),
        _ => None,
    };
    match op {
        CmpOp::Between => match value {
            Value::List { items } if items.len() == 2 => {
                // OG's `build-between-two-arg` sorts its two resolved bounds.
                let (low, high) = match (resolve(&items[0]), resolve(&items[1])) {
                    (Some(low), Some(high)) if low > high => (Some(high), Some(low)),
                    pair => pair,
                };
                low.is_none_or(|low| day >= low) && high.is_none_or(|high| day <= high)
            }
            _ => false,
        },
        CmpOp::Ge => resolve(value).is_none_or(|bound| day >= bound),
        CmpOp::Le => resolve(value).is_none_or(|bound| day <= bound),
        CmpOp::Gt => resolve(value).is_some_and(|bound| day > bound),
        CmpOp::Lt => resolve(value).is_some_and(|bound| day < bound),
        CmpOp::Eq => resolve(value).is_some_and(|bound| day == bound),
        CmpOp::NotEq => resolve(value).is_some_and(|bound| day != bound),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planning_day_reads_both_forms_and_validates_the_calendar() {
        assert_eq!(planning_day("2026-07-29 Wed"), Some(20260729));
        assert_eq!(planning_day("<2026-07-29 Wed>"), Some(20260729));
        assert_eq!(planning_day("2026-07-29"), Some(20260729));
        assert_eq!(planning_day("2026-13-45"), None);
        assert_eq!(planning_day("2026-02-30"), None);
        assert_eq!(planning_day("2023-02-29"), None);
        assert_eq!(planning_day("2024-02-29"), Some(20240229));
        assert_eq!(
            planning_day("2026_07_29"),
            None,
            "planning text uses dashes only"
        );
    }

    /// I-22: a regex whose compiled program would be huge is refused at
    /// compile time (a false leaf), while a benign pattern at the extreme end of
    /// ordinary use still compiles and matches in linear time.
    #[test]
    fn regex_compilation_is_bounded_and_matching_is_linear() {
        let started = tine_base::clock::Instant::now();
        assert!(
            compile_regex("(a{1000}){1000}").is_none(),
            "hostile program refused"
        );
        assert!(compile_regex("((a+)+)+$").is_some());
        let hostile_input = "a".repeat(64 * 1024) + "!";
        assert!(!compile_regex("^((a+)+)+$")
            .unwrap()
            .is_match(&hostile_input));
        // Benign extreme: a 64-way literal alternation of long words.
        let words = (0..64)
            .map(|at| format!("word{at:03}{}", "x".repeat(200)))
            .collect::<Vec<_>>();
        let benign = compile_regex(&words.join("|")).expect("benign pattern compiles");
        assert!(benign.is_match(&format!("prefix {} suffix", words[63])));
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "bounded compile + linear match"
        );
    }
}

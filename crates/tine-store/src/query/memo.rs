//! The per-snapshot query answer memo, carried to the next snapshot with
//! scoped invalidation (og's shape, one memo for every query entry point).
//!
//! An answer stays valid across an edit of page P unless
//! - P already contributes to it (a returned group or page row is P), or
//! - the plan selects P in its old or new document (evaluated with the
//!   answer's own registry snapshot), or
//! - the plan read the property registry and P's registry rows moved, or
//! - the plan read the graph's tag targets (`used_as_tag`) and P's `tags::`
//!   moved (the one graph-wide read; every other leaf is page-local), or
//! - the day rolled over, or the query configuration changed.
//!
//! Per-page evaluation is page-local (refs, tags, properties, task attributes,
//! the page's own name and preamble), so these cover every input. Page file
//! additions/removals and alias changes never reach here: the snapshot drops
//! all memos for them (`ReadSnapshot::carry_memos_from`). A page that starts
//! or stops existing without a file (a reference-only page, a namespace
//! parent) is in no edited document: the publication drops the answers that
//! can list it (`drop_fileless_listings`, from `Snapshot::change_summary`).
//!
//! Persisted only inside the launch checkpoint (ADR 0070,
//! `memo_checkpoint.rs`), as part of the generation it belongs to; memory is bounded at 64
//! entries / 64 MiB, and an entry over 16 MiB is returned but not retained.
//! Charging covers the complete answer (including statistics/diagnostics/report),
//! plan/filter/registry, compiled-program reservations, contributor sets and keys.
//! Reservations are conservative; exceeding one skips caching, never execution.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, RwLock};

use tine_config::date::JournalDate;
use tine_config::ParseConfig;
use tine_index::model::{BoundedRefGroups, RefGroup};
use tine_index::query::AdvancedResult;
use tine_index::query::{QueryResult, QueryRows};
use tine_names::PageEntry;
use tine_query::statistics::StatisticsResourceLimit;
use tine_text::doc::Document;

use super::exec::Plan;
use super::index::PageFacts;

#[path = "memo_checkpoint.rs"]
pub(crate) mod checkpoint;
#[path = "retained.rs"]
pub(super) mod retained;

const MAX_ENTRIES: usize = 64;
const MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_ENTRY_BYTES: usize = 16 * 1024 * 1024;

/// One memoized answer.
#[derive(Clone)]
pub(crate) enum Answer {
    /// `query_run`'s result (a statistics refusal is as deterministic as rows).
    Result(Result<Arc<QueryResult>, StatisticsResourceLimit>),
    /// The legacy block-group bridge (`run_query`, Copy/Export).
    Groups(BoundedRefGroups),
    /// The advanced bridge: its groups plus the support report.
    Advanced {
        result: Arc<AdvancedResult>,
        total: usize,
        exceeded: bool,
    },
}

impl Answer {
    fn groups(&self) -> &[RefGroup] {
        match self {
            Answer::Result(Ok(result)) => match &result.rows {
                QueryRows::Block { groups } => groups,
                QueryRows::Page { .. } => &[],
            },
            Answer::Result(Err(_)) => &[],
            Answer::Groups(groups) => &groups.groups,
            Answer::Advanced { result, .. } => &result.groups,
        }
    }

    fn groups_mut(&mut self) -> &mut [RefGroup] {
        match self {
            Answer::Result(Ok(result)) => match &mut Arc::make_mut(result).rows {
                QueryRows::Block { groups } => groups,
                QueryRows::Page { .. } => &mut [],
            },
            Answer::Result(Err(_)) => &mut [],
            Answer::Groups(groups) => Arc::make_mut(&mut groups.groups).as_mut_slice(),
            Answer::Advanced { result, .. } => &mut Arc::make_mut(result).groups,
        }
    }

    /// The pages this answer returns rows from, as the keys `contains`
    /// probes: page-row paths, and `page_key` of every block group's page.
    /// Built once when the answer is retained, so an edit's carry asks one
    /// hash lookup per answer instead of re-folding every group (I-25).
    fn pages(&self) -> HashSet<String> {
        if let Answer::Result(Ok(result)) = self {
            if let QueryRows::Page { pages } = &result.rows {
                return pages.iter().map(|row| row.path.clone()).collect();
            }
        }
        self.groups()
            .iter()
            .map(|group| tine_names::page_key(&group.page).into_string())
            .collect()
    }

    fn estimated_bytes(&self) -> usize {
        let payload = match self {
            Answer::Result(Err(_)) => 0,
            Answer::Result(Ok(result)) => retained::serialized_bytes(result.as_ref()),
            Answer::Groups(groups) => retained::serialized_bytes(groups.groups.as_ref()),
            Answer::Advanced { result, .. } => retained::serialized_bytes(result.as_ref()),
        };
        payload.saturating_add(4096)
    }
}

#[derive(Clone)]
struct Entry {
    /// `None` when the answer does not depend on the graph (a refused or
    /// unsupported query).
    plan: Option<Arc<Plan>>,
    answer: Answer,
    /// [`Answer::pages`], shared across carried generations.
    pages: Arc<HashSet<String>>,
    bytes: usize,
}

impl Entry {
    fn contains(&self, entry: &PageEntry) -> bool {
        self.pages.contains(entry.rel_path_str())
            || self
                .pages
                .contains(tine_names::page_key(&entry.name).as_str())
    }
}

#[derive(Clone)]
struct Memo {
    today: i64,
    parse_config: ParseConfig,
    entries: HashMap<String, Entry>,
    lru: VecDeque<String>,
    bytes: usize,
}

#[derive(Default)]
pub(crate) struct QueryMemo {
    inner: RwLock<Option<Memo>>,
}

impl QueryMemo {
    /// The memoized answer for `key`, or `compute`'s (retained when it fits).
    /// `today` is the day the caller evaluates relative dates against (read
    /// once per query): the answer is filed under that day, so an evaluation
    /// that straddles midnight never lands in the next day's memo. `compute`
    /// runs with no lock held.
    #[cfg(any(test, feature = "test-faults"))]
    pub(crate) fn answer(
        &self,
        key: String,
        today: JournalDate,
        parse_config: &ParseConfig,
        compute: impl FnOnce() -> (Answer, Option<Arc<Plan>>),
    ) -> Answer {
        self.answer_cancellable(key, today, parse_config, &|| false, || Some(compute()))
            .expect("never cancelled")
    }

    /// [`Self::answer`] whose run may be cancelled. A run whose `cancelled`
    /// already reports true is answered `None` before the memo is read, so a
    /// cancelled run is never served from it; `None` from `compute`, or a
    /// cancellation observed once `compute` returns, is answered `None` and
    /// nothing is retained, so a cancelled run never stores into it.
    pub(crate) fn answer_cancellable(
        &self,
        key: String,
        today: JournalDate,
        parse_config: &ParseConfig,
        cancelled: &dyn Fn() -> bool,
        compute: impl FnOnce() -> Option<(Answer, Option<Arc<Plan>>)>,
    ) -> Option<Answer> {
        if cancelled() {
            return None;
        }
        let today = today.ordinal_key();
        {
            let mut memo = self.inner.write().unwrap();
            if let Some(memo) = memo.as_mut() {
                if memo.today == today && memo.parse_config == *parse_config {
                    if let Some(entry) = memo.entries.get(&key) {
                        let answer = entry.answer.clone();
                        touch(&mut memo.lru, &key);
                        return Some(answer);
                    }
                }
            }
        }
        let (answer, plan) = compute()?;
        if cancelled() {
            return None;
        }
        // The memo is per day; an answer that read the instant (`now`) is
        // stale within minutes, so it is returned but never retained.
        if plan.as_ref().is_some_and(|plan| plan.reads_clock()) {
            return Some(answer);
        }
        let pages = Arc::new(answer.pages());
        let bytes = answer
            .estimated_bytes()
            .saturating_add(plan.as_ref().map_or(0, |plan| plan.estimated_bytes()))
            .saturating_add(pages.iter().fold(pages.capacity() * 64, |bytes, page| {
                bytes.saturating_add(page.capacity())
            }))
            .saturating_add(retained::parse_config_bytes(parse_config))
            .saturating_add(key.len().saturating_mul(2));
        if bytes > MAX_ENTRY_BYTES {
            return Some(answer);
        }
        let mut guard = self.inner.write().unwrap();
        let memo = match guard.as_mut() {
            Some(memo) if memo.today == today && memo.parse_config == *parse_config => memo,
            // A different day's memo is not replaced by an answer computed for
            // an older day than it (a query that straddled midnight).
            Some(memo) if memo.today > today => return Some(answer),
            _ => guard.insert(Memo {
                today,
                parse_config: parse_config.clone(),
                entries: HashMap::new(),
                lru: VecDeque::new(),
                bytes: 0,
            }),
        };
        let entry = Entry {
            plan,
            pages,
            answer: answer.clone(),
            bytes,
        };
        if let Some(previous) = memo.entries.insert(key.clone(), entry) {
            memo.bytes = memo.bytes.saturating_sub(previous.bytes);
        }
        memo.bytes = memo.bytes.saturating_add(bytes);
        touch(&mut memo.lru, &key);
        while memo.entries.len() > MAX_ENTRIES || memo.bytes > MAX_BYTES {
            let Some(oldest) = memo.lru.pop_front() else {
                break;
            };
            if let Some(removed) = memo.entries.remove(&oldest) {
                memo.bytes = memo.bytes.saturating_sub(removed.bytes);
            }
        }
        Some(answer)
    }

    /// Carry `previous`'s answers into this (new) snapshot's memo, dropping
    /// every answer one of `edits` (entry, old document, new document) can
    /// change. `parse_config` is the new snapshot's.
    /// `graph` is the snapshot `previous` belongs to (its plans' reference
    /// classes are that generation's; a carry happens only when no alias
    /// and no page name moved).
    pub(crate) fn carry_from(
        &self,
        graph: &crate::model::ReadSnapshot,
        previous: &QueryMemo,
        parse_config: &ParseConfig,
        edits: &[(PageEntry, Arc<Document>, Arc<Document>)],
    ) {
        let Some(mut memo) = previous.inner.read().unwrap().clone() else {
            return;
        };
        if memo.today != JournalDate::today().ordinal_key() || memo.parse_config != *parse_config {
            return;
        }
        for (entry, before, after) in edits {
            let old_facts = PageFacts::of(entry, before, parse_config);
            let new_facts = PageFacts::of(entry, after, parse_config);
            memo.entries.retain(|_, cached| {
                let Some(plan) = &cached.plan else {
                    return true;
                };
                !(cached.contains(entry)
                    || plan.touches_edit(
                        graph,
                        entry,
                        before,
                        after,
                        &old_facts,
                        &new_facts,
                        parse_config,
                    ))
            });
        }
        memo.lru.retain(|key| memo.entries.contains_key(key));
        memo.bytes = memo.entries.values().map(|entry| entry.bytes).sum();
        *self.inner.write().unwrap() = Some(memo);
    }

    /// Drop every answer whose plan can list a fileless page keyed by one
    /// of `keys` ([`Plan::may_list_fileless`]); `None` admits any fileless row.
    /// O(entries x keys); nothing is cloned or taken when no answer goes.
    pub(crate) fn drop_fileless_listings(
        &self,
        keys: Option<&[String]>,
        format: &tine_config::date::JournalFormat,
    ) {
        let mut guard = self.inner.write().unwrap();
        let Some(memo) = guard.as_mut() else {
            return;
        };
        let before = memo.entries.len();
        memo.entries.retain(|_, cached| {
            cached
                .plan
                .as_ref()
                .is_none_or(|plan| !plan.may_list_fileless(keys, format))
        });
        if memo.entries.len() != before {
            memo.lru.retain(|key| memo.entries.contains_key(key));
            memo.bytes = memo.entries.values().map(|entry| entry.bytes).sum();
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.inner
            .read()
            .unwrap()
            .as_ref()
            .is_none_or(|memo| memo.entries.is_empty())
    }

    #[cfg(any(test, feature = "test-faults"))]
    pub(crate) fn cached(&self, key: &str) -> Option<Answer> {
        let memo = self.inner.read().unwrap();
        memo.as_ref()?
            .entries
            .get(key)
            .map(|entry| entry.answer.clone())
    }

    #[cfg(any(test, feature = "test-faults"))]
    pub(crate) fn len(&self) -> usize {
        self.inner
            .read()
            .unwrap()
            .as_ref()
            .map_or(0, |memo| memo.entries.len())
    }
}

fn touch(lru: &mut VecDeque<String>, key: &str) {
    if let Some(at) = lru.iter().position(|candidate| candidate == key) {
        lru.remove(at);
    }
    lru.push_back(key.to_owned());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groups(total: usize) -> Answer {
        Answer::Groups(BoundedRefGroups {
            groups: Arc::new(Vec::new()),
            total,
            exceeded: false,
        })
    }

    fn total(answer: &Answer) -> usize {
        match answer {
            Answer::Groups(groups) => groups.total,
            _ => unreachable!(),
        }
    }

    #[test]
    fn a_link_reading_answer_is_kept_in_memory_but_left_out_of_the_checkpoint() {
        // docs/contracts/tql-links-near.md "Memo": the answer depends on every
        // page, so it never outlives an edit, and the launch checkpoint leaves
        // it out (a build without `near` must still read the checkpoint).
        use tine_query::ir::*;
        let memo = QueryMemo::default();
        let config = ParseConfig::default();
        let plan_of = |filter: Filter| {
            let query = Query {
                anchor: Anchor::Page,
                filter,
                diagnostics: Vec::new(),
                source: Source::Tql {
                    original: String::new(),
                    og_options: String::new(),
                },
            };
            Arc::new(Plan::new(
                &query,
                JournalDate::today(),
                false,
                true,
                false,
                || unreachable!(),
                || unreachable!(),
            ))
        };
        let name = Filter::attr(Attr::Name, CmpOp::Eq, Value::text("a"));
        let near = plan_of(Filter::near(name.clone(), 2, NearDir::Both));
        let links = plan_of(Filter::rel(Rel::LinkedBy, Quant::None, Filter::True));
        let plain = plan_of(name);
        assert!(near.reads_links() && links.reads_links() && !plain.reads_links());
        for (key, plan) in [("near", near), ("links", links), ("plain", plain)] {
            memo.answer(key.into(), JournalDate::today(), &config, || {
                (groups(1), Some(plan))
            });
        }
        assert_eq!(memo.len(), 3);
        let state = memo.checkpoint_capture().expect("a memo");
        let restored: checkpoint::MemoState =
            serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        let restored = QueryMemo::from_checkpoint(Some(restored));
        assert_eq!(restored.len(), 1);
        assert!(restored.cached("plain").is_some());
        assert!(restored.cached("near").is_none() && restored.cached("links").is_none());
    }

    #[test]
    fn b_query_memo_charges_statistics_and_compiled_plans_without_refusing_answers() {
        use tine_query::ir::*;
        let memo = QueryMemo::default();
        let config = ParseConfig::default();
        let query = Query {
            anchor: Anchor::Block,
            filter: Filter::and(
                (0..9)
                    .map(|i| {
                        Filter::attr(
                            Attr::Content,
                            CmpOp::Regex,
                            Value::text(format!("pattern{i}")),
                        )
                    })
                    .collect(),
            ),
            diagnostics: Vec::new(),
            source: Source::Tql {
                original: String::new(),
                og_options: String::new(),
            },
        };
        let plan = Arc::new(Plan::new(
            &query,
            JournalDate::today(),
            false,
            true,
            false,
            || Arc::new(tine_query::registry::Registry::empty(&config)),
            || unreachable!(),
        ));
        let answer = memo.answer("regex".into(), JournalDate::today(), &config, || {
            (groups(9), Some(plan))
        });
        assert_eq!(
            total(&answer),
            9,
            "a cache budget may skip retention, never refuse the answer"
        );
        assert_eq!(
            memo.len(),
            0,
            "I-22: all compiled regex reservations must count toward the memo entry ceiling"
        );
    }

    /// A plan reading `used_as_tag` owns a graph-wide tag-target set; each
    /// memo entry holds its own, so it must count toward the entry ceiling
    /// (checkpoint-5 L02 B3, I-22).
    #[test]
    fn b_query_memo_charges_the_graph_wide_tag_target_set() {
        use tine_query::ir::*;
        let memo = QueryMemo::default();
        let config = ParseConfig::default();
        let query = Query {
            anchor: Anchor::Page,
            filter: Filter::attr(Attr::UsedAsTag, CmpOp::Eq, Value::Bool { value: true }),
            diagnostics: Vec::new(),
            source: Source::Tql {
                original: String::new(),
                og_options: String::new(),
            },
        };
        let targets: HashSet<String> = (0..150_000).map(|i| format!("tag-{i}")).collect();
        let plan = Arc::new(Plan::new(
            &query,
            JournalDate::today(),
            false,
            true,
            false,
            || Arc::new(tine_query::registry::Registry::empty(&config)),
            || Arc::new(targets),
        ));
        let answer = memo.answer("tags".into(), JournalDate::today(), &config, || {
            (groups(1), Some(plan))
        });
        assert_eq!(
            total(&answer),
            1,
            "a budget may skip retention, never refuse"
        );
        assert_eq!(
            memo.len(),
            0,
            "the tag-target set must be charged to the entry"
        );
    }

    /// `now` is the evaluation's instant, but the memo is keyed by day: a
    /// retained `created_at between -1d now` answer would serve yesterday-
    /// minutes results all day (checkpoint-5 L02 B3). Midnight-anchored
    /// tokens stay memoized.
    #[test]
    fn a_query_reading_the_clock_is_not_memoized_but_a_midnight_anchored_one_is() {
        use tine_query::ir::*;
        let config = ParseConfig::default();
        let plan_of = |bound: &str| {
            let query = Query {
                anchor: Anchor::Block,
                filter: Filter::attr(
                    Attr::CreatedAt,
                    CmpOp::Between,
                    Value::List {
                        items: vec![Value::date("-1d"), Value::date(bound)],
                    },
                ),
                diagnostics: Vec::new(),
                source: Source::Tql {
                    original: String::new(),
                    og_options: String::new(),
                },
            };
            Arc::new(Plan::new(
                &query,
                JournalDate::today(),
                false,
                true,
                false,
                || Arc::new(tine_query::registry::Registry::empty(&config)),
                || unreachable!(),
            ))
        };
        let memo = QueryMemo::default();
        memo.answer("now".into(), JournalDate::today(), &config, || {
            (groups(1), Some(plan_of("NOW")))
        });
        assert_eq!(memo.len(), 0, "a `now` bound must not be retained");
        memo.answer("today".into(), JournalDate::today(), &config, || {
            (groups(1), Some(plan_of("today")))
        });
        assert_eq!(memo.len(), 1, "a midnight-anchored bound stays memoized");
    }

    #[test]
    fn b_query_memo_charges_statistics_even_when_rows_are_omitted() {
        use tine_query::ir::*;
        let memo = QueryMemo::default();
        let config = ParseConfig::default();
        let result = QueryResult {
            rows: QueryRows::Page { pages: Vec::new() },
            diagnostics: Vec::new(),
            report: QueryReport::default(),
            total: 0,
            matched_total: None,
            exceeded: true,
            as_of_day: None,
            statistics: Some(QueryStatistics {
                count: 10_000,
                aggregates: Vec::new(),
                group_by: Some(Field("owner".into())),
                overall: Vec::new(),
                groups: Some(
                    (0..10_000)
                        .map(|i| QueryStatisticsGroup {
                            key: Some(format!("{i}{}", "x".repeat(500))),
                            count: 1,
                            cells: Vec::new(),
                        })
                        .collect(),
                ),
                grouping_status: QueryStatisticsGroupingStatus::Exact,
            }),
        };
        let answer = memo.answer("stats".into(), JournalDate::today(), &config, || {
            (Answer::Result(Ok(Arc::new(result))), None)
        });
        assert!(
            matches!(answer, Answer::Result(Ok(ref result)) if result.statistics.as_ref().unwrap().groups.as_ref().unwrap().len() == 10_000)
        );
        assert_eq!(
            memo.len(),
            0,
            "I-22: omitted rows can still retain statistics groups; they must be charged"
        );
        memo.answer("benign".into(), JournalDate::today(), &config, || {
            (groups(20_000), None)
        });
        assert_eq!(
            memo.len(),
            1,
            "a large logical count with no retained payload must still be memoized"
        );
    }

    #[test]
    fn b_query_memo_total_budget_evicts_program_reservations_and_reuses_small_plans() {
        use tine_query::ir::*;
        let memo = QueryMemo::default();
        let config = ParseConfig::default();
        let query = Query::new(
            Anchor::Block,
            Filter::and(
                (0..6)
                    .map(|i| {
                        Filter::attr(Attr::Content, CmpOp::Regex, Value::text(format!("p{i}")))
                    })
                    .collect(),
            ),
            Source::Builder,
        );
        let plan = Arc::new(Plan::new(
            &query,
            JournalDate::today(),
            false,
            true,
            false,
            || unreachable!(),
            || unreachable!(),
        ));
        for i in 0..8 {
            memo.answer(i.to_string(), JournalDate::today(), &config, || {
                (groups(i), Some(plan.clone()))
            });
        }
        assert_eq!(
            memo.len(),
            5,
            "I-22: independently charged entries must fit the total 64 MiB memo ceiling"
        );
        assert!(memo.cached("0").is_none());
        assert!(memo.cached("7").is_some());
        let served = memo.answer("7".into(), JournalDate::today(), &config, || {
            panic!("a fitting answer should remain memoized")
        });
        assert_eq!(total(&served), 7);
    }

    /// Reader B (og 14 Q2): an answer evaluated against yesterday — a query
    /// that started before midnight — must not be served as today's.
    #[test]
    fn an_answer_is_filed_under_the_day_it_was_evaluated_for() {
        let memo = QueryMemo::default();
        let config = ParseConfig::default();
        let today = JournalDate::today();
        let yesterday = today.add_days(-1);
        memo.answer("k".into(), yesterday, &config, || (groups(1), None));
        let served = memo.answer("k".into(), today, &config, || (groups(2), None));
        assert_eq!(total(&served), 2, "yesterday's answer was served for today");
        // …and a late straggler for yesterday does not evict today's memo.
        memo.answer("y".into(), yesterday, &config, || (groups(3), None));
        let again = memo.answer("k".into(), today, &config, || (groups(4), None));
        assert_eq!(
            total(&again),
            2,
            "a straggler for yesterday dropped today's memo"
        );
    }

    #[test]
    fn a_cancelled_run_is_never_served_from_nor_stored_into_the_memo() {
        let memo = QueryMemo::default();
        let config = ParseConfig::default();
        let today = JournalDate::today();
        // Cancelled before it starts: not served, even with an entry present.
        memo.answer("k".into(), today, &config, || (groups(1), None));
        let computed = std::cell::Cell::new(false);
        let served = memo.answer_cancellable("k".into(), today, &config, &|| true, || {
            computed.set(true);
            Some((groups(9), None))
        });
        assert!(served.is_none(), "a cancelled run was served from the memo");
        assert!(!computed.get(), "a cancelled run started computing");
        // Cancelled once its computation finished: answered nothing, stored
        // nothing (the next run computes its own answer).
        let cancel = std::cell::Cell::new(false);
        let late = memo.answer_cancellable("late".into(), today, &config, &|| cancel.get(), || {
            cancel.set(true);
            Some((groups(2), None))
        });
        assert!(late.is_none(), "a run cancelled as it completed answered");
        let next = memo.answer("late".into(), today, &config, || (groups(3), None));
        assert_eq!(total(&next), 3, "a cancelled run's answer was stored");
        // The first entry is untouched.
        let first = memo.answer("k".into(), today, &config, || (groups(4), None));
        assert_eq!(total(&first), 1);
    }
}

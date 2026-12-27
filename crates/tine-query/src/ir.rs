//! The ONE query intermediate representation (SPEC §3, I-12).
//!
//! A query is an **anchored filter**: one row type ([`Anchor`]), a boolean tree
//! ([`Filter`]), and leaves that are either a comparison on the anchor row's own
//! attributes or a quantifier over ONE of its relations. Three things produce it
//! (the legacy OG `{{query}}` parser, the TQL parser, the recognised
//! `#+BEGIN_QUERY` subset) and the walk, the SQL lowering, the builder and cache
//! invalidation all consume this one value — `Pred`, the TypeScript `Clause`
//! union and the datalog subset collapsed onto it.
//!
//! **The wire format is fixed by SPEC §3.1 and is not a lane's choice.** Every
//! enum is internally tagged on `kind` with `snake_case` names and every struct
//! field is `snake_case`, because a hand-written frontend mirror
//! (`src/query/queryIr.ts`) is pinned
//! against it by the golden fixtures in
//! `crates/tine-index/src/query/fixtures/query-ir/`.
//!
//! [`Span`] offsets are **UTF-16 code units** into the original source text: the
//! consumer is JavaScript, so the conversion from the byte offsets the parsers
//! compute happens once, here at the boundary ([`Span::from_byte_range`]).

use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::ops::Range;

/// A source span, in UTF-16 code units into the ORIGINAL source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    /// Convert a byte range in `source` into UTF-16 code-unit offsets. Out-of-range
    /// or non-boundary inputs are clamped rather than panicking: a span is a
    /// presentation hint, never a correctness input.
    pub(crate) fn from_byte_range(source: &str, start: usize, end: usize) -> Span {
        Span::counted_from(source, &Cell::default(), start..end)
    }

    /// [`Self::from_byte_range`], counted on from the last answer (`last`: a byte and
    /// its UTF-16 offset), so many spans in order cost one walk of `source`.
    pub(crate) fn counted_from(source: &str, last: &Cell<(usize, u32)>, at: Range<usize>) -> Span {
        let units = |byte: usize| {
            let ((from, units), to) = (last.get(), byte.min(source.len()));
            let walked = &source.as_bytes()[from.min(to)..from.max(to)];
            #[cfg(test)]
            tests::WALKED.set(tests::WALKED.get() + walked.len());
            // A character counts at its first byte, one of four bytes twice.
            let width = |b: &u8| u32::from(b & 0xC0 != 0x80) + u32::from(*b >= 0xF0);
            let sum: u32 = walked.iter().map(width).sum();
            let units = if to < from { units - sum } else { units + sum };
            last.set((to, units));
            units
        };
        let (start, end) = (units(at.start), units(at.end.max(at.start)));
        Span { start, end }
    }
}

/// The row type a query selects. Required in the IR and enforced by Tine (Q4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    Block,
    Page,
}

/// The attributes of a block row and of a page row, plus the three attributes of
/// the elements relations yield (`name` for ref/tag elements, `key`/`value`/
/// `atom_count` for property elements). Which set is legal is decided by the row
/// the leaf sits on, never by a second enum (I-12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Attr {
    // block row
    Content,
    Task,
    Priority,
    Scheduled,
    Deadline,
    /// The block's `created-at` / `created_at` property, epoch milliseconds:
    /// OG's `(between created-at START END)` (query_dsl.cljs:214-229). Bounds
    /// are timestamp tokens ([`resolve_timestamp_token`](crate::resolve_timestamp_token)).
    CreatedAt,
    /// The block's `last-modified-at` / `last_modified_at` property.
    LastModifiedAt,
    // page row
    Name,
    Journal,
    Day,
    Namespace,
    /// Some page's `tags::` names this page: OG `rules.cljc:96-98`
    /// `[_ :block/tags ?p]`, the `(all-page-tags)` rule. A GRAPH-wide
    /// relation, answered from the query's tag-target set rather than from the
    /// page row alone (`Plan::tag_targets`).
    UsedAsTag,
    // property element
    Key,
    Value,
    AtomCount,
}

/// The declared type of what a leaf compares (SPEC §4.2.3 operator × type matrix).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ValueType {
    Text,
    Number,
    Date,
    Checkbox,
}

impl ValueType {
    pub fn label(self) -> &'static str {
        match self {
            ValueType::Text => "text",
            ValueType::Number => "number",
            ValueType::Date => "date",
            ValueType::Checkbox => "checkbox",
        }
    }
}

impl Attr {
    /// The TQL spelling of this attribute on the row it belongs to.
    pub(crate) fn tql_name(self) -> &'static str {
        match self {
            Attr::Content => "content",
            Attr::Task => "task",
            Attr::Priority => "priority",
            Attr::Scheduled => "scheduled",
            Attr::Deadline => "deadline",
            Attr::CreatedAt => "created_at",
            Attr::LastModifiedAt => "last_modified_at",
            Attr::Name => "name",
            Attr::Journal => "journal",
            Attr::Day => "day",
            Attr::Namespace => "namespace",
            Attr::UsedAsTag => "used_as_tag",
            Attr::Key => "key",
            Attr::Value => "value",
            Attr::AtomCount => "atom_count",
        }
    }
}

pub use super::relations::Rel;

/// OData §5.1.1.13 quantifiers: `Any` is false and `Every` true on an empty
/// collection (Q5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Quant {
    Any,
    None,
    Every,
}

/// The complete comparison vocabulary (SPEC §3.3, M19). `Contains`/`EndsWith`
/// are `Like` patterns; `StartsWith` is the range-lowerable `like 'p%'` case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CmpOp {
    Eq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    Between,
    In,
    NotIn,
    Like,
    StartsWith,
    /// Full-text match on `content`. The lowering (P1) is FTS5; the walk
    /// implements it with Tine's own friendly-search matcher, which is what
    /// today's `(search "…")` head already means.
    Match,
    /// A case-sensitive Rust regex over `content` — Tine's `(content-regex "…")`
    /// head (§4.1 "Tine's extensions accepted today"). Never OG-expressible and
    /// deliberately absent from TQL v1's vocabulary.
    Regex,
    IsSet,
    IsNotSet,
    IsBlank,
}

/// A comparison operand. `Date` carries the UNRESOLVED literal (`-7d`,
/// `today`, `2026-09-04`); resolution happens at evaluation time in local time
/// from the evaluation's `today`, so a cached IR does not pin a day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Value {
    Text {
        text: String,
    },
    Number {
        number: f64,
    },
    Date {
        literal: String,
    },
    Bool {
        #[serde(rename = "bool")]
        value: bool,
    },
    List {
        items: Vec<Value>,
    },
    /// The operand of `IsSet` / `IsNotSet` / `IsBlank` and of nothing else.
    None,
}

impl Value {
    pub fn text(value: impl Into<String>) -> Value {
        Value::Text { text: value.into() }
    }
    pub fn date(literal: impl Into<String>) -> Value {
        Value::Date {
            literal: literal.into(),
        }
    }
    /// The text of a `Text` operand; `None` for any other value shape.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text { text } => Some(text.as_str()),
            _ => None,
        }
    }
    /// The items of a `List` operand; `None` for any other value shape.
    pub fn as_list(&self) -> Option<&[Value]> {
        match self {
            Value::List { items } => Some(items.as_slice()),
            _ => None,
        }
    }
    /// The value of a `Bool` operand; `None` for any other value shape.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool { value } => Some(*value),
            _ => None,
        }
    }
}

/// A number written back as a comparison operand: integers without a `.0` tail,
/// so `prop('k') = 12` compares against the atom text `12`.
pub fn format_number(number: f64) -> String {
    if number.fract() == 0.0 && number.abs() < 1e15 {
        format!("{}", number as i64)
    } else {
        format!("{number}")
    }
}

/// A self-contained test on the current row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Leaf {
    /// A comparison on one of the current row's own attributes.
    Attr { attr: Attr, op: CmpOp, value: Value },
    /// A quantifier over ONE relation of the current row.
    Rel {
        rel: Rel,
        quant: Quant,
        pred: Box<Filter>,
    },
    /// A page row within `k` link steps of a page `seeds` selects
    /// (Tine-only, `docs/contracts/tql-links-near.md`). Graph-wide: the
    /// executor answers it by breadth-first search over the link table, so it
    /// is never page-local.
    Near {
        /// The seed pages, a page-row condition.
        seeds: Box<Filter>,
        /// The step bound; `0` selects the seeds alone.
        k: u32,
        /// Which way a path follows links.
        #[serde(default)]
        #[cfg_attr(feature = "ts", ts(as = "Option<_>", optional))]
        dir: NearDir,
    },
    /// An independent advanced clause has a matching row anywhere in the graph.
    Exists { anchor: Anchor, pred: Box<Filter> },
}

/// The direction of a `near` search. `Both` is two searches, one per
/// direction, each path keeping its direction (OG graph-view meaning), never
/// the undirected ball.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum NearDir {
    /// Follow links forward: the pages a page links to.
    Out,
    /// Follow links backwards: the pages that link to a page.
    In,
    /// `Out` and `In`, united.
    #[default]
    Both,
}

impl NearDir {
    /// The TQL spelling (`'out'`, `'in'`, `'both'`), without quotes.
    pub(crate) fn tql_name(self) -> &'static str {
        match self {
            NearDir::Out => "out",
            NearDir::In => "in",
            NearDir::Both => "both",
        }
    }

    /// The direction a TQL spelling names, ASCII case-insensitively.
    pub(crate) fn from_tql_name(name: &str) -> Option<NearDir> {
        [NearDir::Out, NearDir::In, NearDir::Both]
            .into_iter()
            .find(|dir| dir.tql_name().eq_ignore_ascii_case(name))
    }
}

impl Leaf {
    /// This leaf's `content match` payload, or `None` (SPEC §5.10, §3.3).
    ///
    /// `Match` is legal on `content` and on nothing else — §4.2.3's matrix says
    /// so and `tql::op_applies` enforces it at parse time — so this recognizer
    /// is deliberately exact rather than "any leaf whose op is Match": a Match
    /// on another attribute is not a search query with a different subject, it
    /// is a leaf that should not exist.
    fn match_source(&self) -> Option<&str> {
        match self {
            Leaf::Attr {
                attr: Attr::Content,
                op: CmpOp::Match,
                value: Value::Text { text },
            } => Some(text),
            _ => None,
        }
    }
}

/// The boolean tree. Identity elements are explicit: `And([])` is [`Filter::True`]
/// and `Or([])` is [`Filter::False`] after [`Query::normalized`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Filter {
    And {
        items: Vec<Filter>,
    },
    Or {
        items: Vec<Filter>,
    },
    Not {
        inner: Box<Filter>,
    },
    Leaf {
        leaf: Leaf,
    },
    /// Q12: present, round-trips, structurally omitted at evaluation (§3.5).
    Off {
        inner: Box<Filter>,
    },
    /// An unparsed or unknown span. ALWAYS paired with a diagnostic, except OG's
    /// dropped clause ([`Filter::is_dropped_clause`]), which is no error.
    ///
    /// **Lossless by contract (§4.3.2, R4).** `text` is the exact UTF-8 payload
    /// the author wrote and `kind` is the diagnostic that rejected it; both
    /// survive every save, reopen and neighbouring edit. A save writes `text`
    /// itself where it reads back as this same node, and the
    /// `raw_hex('<kind>', '<hex>')` capsule elsewhere. The `span` is presentation
    /// metadata and may be regenerated, and the disabled state is derived from
    /// the CURRENT tree (whether an `Off` encloses this node), never stored.
    Raw {
        text: String,
        /// The retained diagnostic kind. **Named `diagnostic_kind` on the wire**
        /// because `kind` is already this enum's internal tag (`"kind": "raw"`),
        /// which §3.1 fixes and a lane may not change.
        #[serde(rename = "diagnostic_kind")]
        kind: DiagnosticKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        span: Option<Span>,
    },
    True,
    False,
}

impl Filter {
    pub fn and(items: Vec<Filter>) -> Filter {
        Filter::And { items }
    }
    pub fn or(items: Vec<Filter>) -> Filter {
        Filter::Or { items }
    }
    pub fn not(inner: Filter) -> Filter {
        Filter::Not {
            inner: Box::new(inner),
        }
    }
    pub fn off(inner: Filter) -> Filter {
        Filter::Off {
            inner: Box::new(inner),
        }
    }
    pub fn leaf(leaf: Leaf) -> Filter {
        Filter::Leaf { leaf }
    }
    /// A preservation capsule: the exact payload plus the kind that rejected it
    /// (§4.3.2). Spans are attached separately because they are presentation.
    pub fn raw(text: impl Into<String>, kind: DiagnosticKind) -> Filter {
        Filter::Raw {
            text: text.into(),
            kind,
            span: None,
        }
    }
    pub fn attr(attr: Attr, op: CmpOp, value: Value) -> Filter {
        Filter::leaf(Leaf::Attr { attr, op, value })
    }
    pub fn rel(rel: Rel, quant: Quant, pred: Filter) -> Filter {
        Filter::leaf(Leaf::Rel {
            rel,
            quant,
            pred: Box::new(pred),
        })
    }
    pub fn near(seeds: Filter, k: u32, dir: NearDir) -> Filter {
        Filter::leaf(Leaf::Near {
            seeds: Box::new(seeds),
            k,
            dir,
        })
    }

    pub(crate) fn exists(anchor: Anchor, pred: Filter) -> Filter {
        Filter::leaf(Leaf::Exists {
            anchor,
            pred: Box::new(pred),
        })
    }

    pub(crate) fn has_exists(&self) -> bool {
        self.any_leaf(&mut |leaf| matches!(leaf, Leaf::Exists { .. }))
    }

    /// Whether a leaf anywhere, including inside `Off`, needs a graph-wide
    /// answer: `near`, a link relation, or an independent advanced clause.
    pub fn reads_links(&self) -> bool {
        self.any_leaf(&mut |leaf| {
            matches!(
                leaf,
                Leaf::Near { .. }
                    | Leaf::Exists { .. }
                    | Leaf::Rel {
                        rel: Rel::Links | Rel::LinkedBy,
                        ..
                    }
            )
        })
    }

    /// The `Rel refs Any(name = x)` leaf both `[[x]]` and `#x` mean (Q2).
    pub fn page_ref(name: impl Into<String>) -> Filter {
        Filter::rel(
            Rel::Refs,
            Quant::Any,
            Filter::attr(Attr::Name, CmpOp::Eq, Value::text(name)),
        )
    }

    /// **OG's dropped clause (D-18, GH #422).** In an OG-dialect query, a
    /// `task` or `priority` membership test against an EMPTY list is how a bare
    /// `(task)`, `(todo)` or `(priority)` reads. OG `build-task` /
    /// `build-priority` (`query_dsl.cljs:279-296`) build nothing for it and
    /// `build-and-or-not` (`:174-182`) drops the nil clause from its group, so
    /// it adds no condition. It stays in the tree so the form prints back as
    /// written, and [`Query::evaluable_filter`] removes it exactly like a
    /// disabled subtree — for an OG source only: Tine's own dialect reads
    /// `task in ()` literally (an empty set, matching nothing). Any other head
    /// without its argument, `(property)`, or a sample that is no count, is kept as
    /// its text and dropped too.
    pub fn is_dropped_clause(&self) -> bool {
        let raw = |kind: &DiagnosticKind| *kind == DiagnosticKind::NotApplicable;
        matches!(self, Filter::Raw { kind, .. } if raw(kind))
            || matches!(
                self,
                Filter::Leaf {
                    leaf: Leaf::Attr {
                        attr: Attr::Task | Attr::Priority,
                        op: CmpOp::In,
                        value: Value::List { items },
                    },
                } if items.is_empty()
            )
    }

    /// Whether any node of the tree is an `Off` subtree.
    fn has_off(&self) -> bool {
        match self {
            Filter::Off { .. } => true,
            Filter::And { items } | Filter::Or { items } => items.iter().any(Filter::has_off),
            Filter::Not { inner } => inner.has_off(),
            Filter::Leaf {
                leaf: Leaf::Rel { pred, .. } | Leaf::Exists { pred, .. },
            } => pred.has_off(),
            Filter::Leaf {
                leaf: Leaf::Near { seeds, .. },
            } => seeds.has_off(),
            _ => false,
        }
    }

    /// **Structural omission (§3.5, N1/M17).** `Off` subtrees are removed
    /// bottom-up BEFORE evaluation: an `And`/`Or` whose children are all removed
    /// is removed, `Not(<removed>)` is removed, and a `Rel` whose `pred` is
    /// entirely removed is removed (never `Any(True)`). `None` means "removed";
    /// a removed root is read by [`Query::evaluable_filter`].
    fn without_off(&self) -> Option<Filter> {
        self.omitting(true, false)
    }

    /// [`Filter::without_off`] that also removes OG's dropped clauses
    /// ([`Filter::is_dropped_clause`]) by the same structural rule, which is
    /// OG's own: a nil clause leaves its `and`/`or`/`not`, and a group left
    /// with nothing is itself nil (`build-and-or-not`, `when (seq clauses)`).
    fn without_og_dropped(&self) -> Option<Filter> {
        self.omitting(true, true)
    }

    /// Only OG's dropped clauses removed, by the same rule; `Off` subtrees are
    /// authored content and kept as written (I-4). What a crossing to Tine's
    /// dialect prints.
    pub(crate) fn without_og_dropped_clauses(&self) -> Option<Filter> {
        self.omitting(false, true)
    }

    fn omitting(&self, off: bool, og_dropped: bool) -> Option<Filter> {
        match self {
            Filter::Off { .. } if off => None,
            Filter::Off { .. } => Some(self.clone()),
            dropped if og_dropped && dropped.is_dropped_clause() => None,
            // An ORIGINALLY EMPTY group is an active constant, not a group
            // emptied by disabling its children (§3.5). `or()` is false and
            // stays false; removing it would make a false query answer `True`.
            Filter::And { items } if items.is_empty() => Some(Filter::True),
            Filter::Or { items } if items.is_empty() => Some(Filter::False),
            Filter::And { items } => {
                let kept: Vec<Filter> = items
                    .iter()
                    .filter_map(|item| item.omitting(off, og_dropped))
                    .collect();
                (!kept.is_empty()).then(|| Filter::And { items: kept })
            }
            Filter::Or { items } => {
                let kept: Vec<Filter> = items
                    .iter()
                    .filter_map(|item| item.omitting(off, og_dropped))
                    .collect();
                (!kept.is_empty()).then(|| Filter::Or { items: kept })
            }
            Filter::Not { inner } => inner.omitting(off, og_dropped).map(Filter::not),
            Filter::Leaf {
                leaf: Leaf::Rel { rel, quant, pred },
            } => pred
                .omitting(off, og_dropped)
                .map(|pred| Filter::rel(*rel, *quant, pred)),
            // Seeds entirely removed remove the leaf, as a relation's predicate
            // does.
            Filter::Leaf {
                leaf: Leaf::Near { seeds, k, dir },
            } => seeds
                .omitting(off, og_dropped)
                .map(|seeds| Filter::near(seeds, *k, *dir)),
            Filter::Leaf {
                leaf: Leaf::Exists { anchor, pred },
            } => pred
                .omitting(off, og_dropped)
                .map(|pred| Filter::exists(*anchor, pred)),
            other => Some(other.clone()),
        }
    }

    /// Whether any leaf anywhere in the tree (including inside `Off`) is a
    /// property leaf. Drives the registry-generation term of the cache key (C6).
    pub fn has_props_leaf(&self) -> bool {
        self.any_leaf(&mut |leaf| {
            matches!(
                leaf,
                Leaf::Rel {
                    rel: Rel::Props,
                    ..
                }
            )
        })
    }

    /// Depth-first existential over every leaf of the tree.
    pub fn any_leaf(&self, test: &mut impl FnMut(&Leaf) -> bool) -> bool {
        self.visit_leaves(&mut |leaf| {
            if test(leaf) {
                std::ops::ControlFlow::Break(())
            } else {
                std::ops::ControlFlow::Continue(())
            }
        })
        .is_break()
    }

    // One structural walk, including relation predicates and disabled nodes.
    // ControlFlow preserves allocation-free early exit for any_leaf.
    pub(crate) fn visit_filters<'a>(
        &'a self,
        visit: &mut impl FnMut(&'a Filter) -> std::ops::ControlFlow<()>,
    ) -> std::ops::ControlFlow<()> {
        visit(self)?;
        match self {
            Filter::Leaf { leaf } => match leaf {
                Leaf::Rel { pred, .. } | Leaf::Exists { pred, .. } => pred.visit_filters(visit)?,
                Leaf::Near { seeds, .. } => seeds.visit_filters(visit)?,
                Leaf::Attr { .. } => {}
            },
            Filter::And { items } | Filter::Or { items } => {
                for item in items {
                    item.visit_filters(visit)?;
                }
            }
            Filter::Not { inner } | Filter::Off { inner } => inner.visit_filters(visit)?,
            Filter::Raw { .. } | Filter::True | Filter::False => {}
        }
        std::ops::ControlFlow::Continue(())
    }

    fn visit_leaves<'a>(
        &'a self,
        visit: &mut impl FnMut(&'a Leaf) -> std::ops::ControlFlow<()>,
    ) -> std::ops::ControlFlow<()> {
        self.visit_filters(&mut |node| match node {
            Filter::Leaf { leaf } => visit(leaf),
            _ => std::ops::ControlFlow::Continue(()),
        })
    }

    /// Every `content match` payload (see [`Leaf::match_source`]) in this tree,
    /// in depth-first order (SPEC §5.10, R3), INCLUDING leaves inside `Off`
    /// subtrees. Call it on [`Query::evaluable_filter`]'s result to get only the
    /// payloads that execute.
    ///
    /// A match payload is `crate::search_query` syntax, not raw FTS token
    /// syntax. This is the one place the tree is asked which of its leaves carry
    /// one, so an executor should parse each payload once and share the parsed
    /// matcher rather than re-deriving what `foo -draft OR "a b"` means (I-12).
    /// The store executor consumes these payloads. O(tree size).
    pub fn match_sources(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        self.for_each_leaf(&mut |leaf| {
            if let Some(text) = leaf.match_source() {
                out.push(text);
            }
        });
        out
    }

    /// Depth-first visit of every leaf of the tree.
    pub fn for_each_leaf<'a>(&'a self, visit: &mut impl FnMut(&'a Leaf)) {
        let _ = self.visit_leaves(&mut |leaf| {
            visit(leaf);
            std::ops::ControlFlow::Continue(())
        });
    }

    /// The key a `props` relation predicate selects. §3.3 writes every property
    /// form as `key = 'k'` conjoined with at most one atom test, so the key
    /// equality is what scopes the quantifier — this is the ONE reader of that
    /// convention (the walk, the candidate planner and both printers use it).
    ///
    /// Only the DIRECT shape is a property predicate: the predicate itself is
    /// the key equality, or an `And` with exactly one direct key-equality item.
    /// A second key, or a key buried in a nested `And`, is not a shape §3.3
    /// writes; reading it anyway silently dropped the other key or the buried
    /// atom test, so it answers `None` and the printers/evaluator treat the
    /// predicate as the general one they already handle.
    pub fn props_key(&self) -> Option<String> {
        match self {
            Filter::And { items } => {
                let mut keys = items.iter().filter_map(Filter::key_equality);
                let key = keys.next()?;
                keys.next().is_none().then_some(key)
            }
            other => other.key_equality(),
        }
    }

    /// `key = 'k'` as a direct leaf.
    fn key_equality(&self) -> Option<String> {
        match self {
            Filter::Leaf {
                leaf:
                    Leaf::Attr {
                        attr: Attr::Key,
                        op: CmpOp::Eq,
                        value: Value::Text { text },
                    },
            } => Some(text.clone()),
            _ => None,
        }
    }

    /// Everything in a `props` predicate EXCEPT the key equality: the atom test,
    /// or `None` when the leaf is bare presence.
    pub fn props_atom_test(&self) -> Option<Filter> {
        match self {
            Filter::And { items } => {
                let rest: Vec<Filter> = items
                    .iter()
                    .filter(|item| item.key_equality().is_none())
                    .cloned()
                    .collect();
                match rest.len() {
                    0 => None,
                    1 => rest.into_iter().next(),
                    _ => Some(Filter::And { items: rest }),
                }
            }
            other if other.key_equality().is_some() => None,
            other => Some(other.clone()),
        }
    }

    /// The name a `refs` / `tags` relation predicate selects (`name = 'x'`, the
    /// only predicate v1 accepts inside those relations).
    pub(crate) fn ref_name(&self) -> Option<String> {
        match self {
            Filter::Leaf {
                leaf:
                    Leaf::Attr {
                        attr: Attr::Name,
                        op: CmpOp::Eq,
                        value: Value::Text { text },
                    },
            } => Some(text.clone()),
            _ => None,
        }
    }

    /// `normalized()`'s tree rule (§3.5, R2). **Omission-safe by construction.**
    ///
    /// In order: an ORIGINALLY EMPTY `And([])` / `Or([])` becomes `True` /
    /// `False` — including inside a relation predicate, because those are active
    /// constants and are exactly what a group emptied by disabling its children
    /// is not; then same-kind groups flatten, singleton groups collapse and
    /// `Off(Off(x))` collapses to one `Off`. Child order is preserved.
    ///
    /// **No boolean identity removal, absorption, De Morgan rewriting or
    /// constant folding happens here.** This is the stored, editable form: an
    /// operand the author wrote must still be there when the tree is printed
    /// back, and `Off` is structural omission rather than a truth value, so
    /// dropping a `True` next to an `Off` sibling silently changes the query's
    /// answer. `Or(False, Off(True))` stays false and `Not(And(True, Off(True)))`
    /// stays false; under the old identity-dropping rule both normalized to a
    /// fully disabled root, which evaluates as `True` (§3.5). Ordinary boolean
    /// reduction is legal only on the executable tree, AFTER
    /// [`Filter::without_off`].
    fn normalize_tree(&self) -> Filter {
        match self {
            // Originally empty: an active constant, before anything else.
            Filter::And { items } if items.is_empty() => Filter::True,
            Filter::Or { items } if items.is_empty() => Filter::False,
            Filter::And { items } => {
                let mut out: Vec<Filter> = Vec::new();
                for item in items {
                    match item.normalize_tree() {
                        Filter::And { items } => out.extend(items),
                        other => out.push(other),
                    }
                }
                match out.len() {
                    // Unreachable: a nonempty group's children each normalize to
                    // at least one operand, because nothing is dropped.
                    0 => Filter::True,
                    1 => out.into_iter().next().expect("one"),
                    _ => Filter::And { items: out },
                }
            }
            Filter::Or { items } => {
                let mut out: Vec<Filter> = Vec::new();
                for item in items {
                    match item.normalize_tree() {
                        Filter::Or { items } => out.extend(items),
                        other => out.push(other),
                    }
                }
                match out.len() {
                    0 => Filter::False,
                    1 => out.into_iter().next().expect("one"),
                    _ => Filter::Or { items: out },
                }
            }
            Filter::Not { inner } => Filter::not(inner.normalize_tree()),
            Filter::Off { inner } => match inner.normalize_tree() {
                // `off(off(x))` is one `off` (§4.3 K10).
                Filter::Off { inner } => Filter::Off { inner },
                other => Filter::off(other),
            },
            Filter::Leaf {
                leaf: Leaf::Rel { rel, quant, pred },
            } => Filter::rel(*rel, *quant, pred.normalize_tree()),
            Filter::Leaf {
                leaf: Leaf::Near { seeds, k, dir },
            } => Filter::near(seeds.normalize_tree(), *k, *dir),
            Filter::Leaf {
                leaf: Leaf::Exists { anchor, pred },
            } => Filter::exists(*anchor, pred.normalize_tree()),
            // The payload and its kind are the preserved value; only the span is
            // presentation metadata (§4.3.2).
            Filter::Raw { text, kind, .. } => Filter::Raw {
                text: text.clone(),
                kind: *kind,
                span: None,
            },
            other => other.clone(),
        }
    }
}

/// Where a `Query` came from, and the bytes needed to re-emit it unchanged.
///
/// **Every macro-carried source has the same two fields** (§3.1, X4/W2): a
/// trailing options map is a property of being written inside a `{{…}}` macro,
/// not of the OG DSL, so TQL and advanced forms carry one too. `original` is the
/// exact form slice WITHOUT that map, and `og_options` is the map INCLUDING its
/// braces, verbatim and opaque — EDN comments and unknown keys and all. The map
/// has exactly ONE owner, the Rust parser: after this wave nothing outside
/// `query_parse` splits a query argument, and every macro printer re-appends it
/// once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// The OG DSL, from a `{{query …}}` macro.
    Og {
        original: String,
        #[serde(default)]
        #[cfg_attr(feature = "ts", ts(as = "Option<_>", optional))]
        og_options: String,
    },
    /// TQL, from a `{{tine-query …}}` macro or the text pane.
    Tql {
        original: String,
        #[serde(default)]
        #[cfg_attr(feature = "ts", ts(as = "Option<_>", optional))]
        og_options: String,
    },
    /// Datalog. `original` is the COMPLETE authored advanced form, including
    /// `:query` / `:inputs` when present (§4.4) — a whole `{:query …}` map is
    /// the FORM, and only a map that FOLLOWS it is options.
    Advanced {
        original: String,
        #[serde(default)]
        #[cfg_attr(feature = "ts", ts(as = "Option<_>", optional))]
        og_options: String,
    },
    /// Built in the UI: no authored text to preserve.
    Builder,
}

impl Source {
    /// The opaque trailing options map, or `""` for [`Source::Builder`]. The ONE
    /// reader every macro printer uses, so the map cannot be re-derived
    /// per-dialect (I-12).
    pub fn og_options(&self) -> &str {
        match self {
            Source::Og { og_options, .. }
            | Source::Tql { og_options, .. }
            | Source::Advanced { og_options, .. } => og_options,
            Source::Builder => "",
        }
    }

    /// The exact authored form slice, without the trailing options map.
    pub fn original(&self) -> Option<&str> {
        match self {
            Source::Og { original, .. }
            | Source::Tql { original, .. }
            | Source::Advanced { original, .. } => Some(original),
            Source::Builder => None,
        }
    }
}

/// Why a query is (partly) not understood. Every kind names an in-scope
/// scenario: unknown vocabulary, malformed input, or an I-22 refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticKind {
    UnknownHead,
    Syntax,
    UnknownIdent,
    NotApplicable,
    Depth,
    Size,
}

impl DiagnosticKind {
    /// The `raw_hex('<kind>', …)` spelling of this kind (§4.3.2). The mapping is
    /// exact and total in both directions: a capsule that survives a save must
    /// come back as the same kind, never as a nearest guess.
    pub(crate) fn capsule_name(self) -> &'static str {
        match self {
            DiagnosticKind::UnknownHead => "unknown_head",
            DiagnosticKind::Syntax => "syntax",
            DiagnosticKind::UnknownIdent => "unknown_ident",
            DiagnosticKind::NotApplicable => "not_applicable",
            DiagnosticKind::Depth => "depth",
            DiagnosticKind::Size => "size",
        }
    }

    /// The inverse of [`DiagnosticKind::capsule_name`]. An unrecognised name is
    /// `None`, and the caller degrades the capsule to `Syntax` rather than
    /// inventing a kind or executing the payload.
    fn from_capsule_name(name: &str) -> Option<DiagnosticKind> {
        Some(match name {
            "unknown_head" => DiagnosticKind::UnknownHead,
            "syntax" => DiagnosticKind::Syntax,
            "unknown_ident" => DiagnosticKind::UnknownIdent,
            "not_applicable" => DiagnosticKind::NotApplicable,
            "depth" => DiagnosticKind::Depth,
            "size" => DiagnosticKind::Size,
            _ => return None,
        })
    }
}

/// Encode a [`Filter::Raw`] payload as the lowercase hexadecimal UTF-8 bytes the
/// `raw_hex('<kind>', '<hex>')` capsule carries (§4.3.2).
///
/// Hex is an INTERNAL preservation form: it never appears in the vocabulary
/// picker and the error renderer shows the decoded original text, never this.
pub(crate) fn encode_raw_hex(payload: &str) -> String {
    let mut out = String::with_capacity(payload.len() * 2);
    for byte in payload.as_bytes() {
        out.push(char::from_digit((byte >> 4) as u32, 16).expect("nibble"));
        out.push(char::from_digit((byte & 0x0f) as u32, 16).expect("nibble"));
    }
    out
}

/// Why a `raw_hex` capsule could not be decoded. Every one of these produces a
/// `Syntax` diagnostic and a preserved payload — never an executable predicate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CapsuleError {
    /// The `<kind>` argument is not one of the six names.
    UnknownKind,
    /// Odd length, or a character that is not a hexadecimal digit.
    NotHex,
    /// The decoded bytes are not valid UTF-8.
    NotUtf8,
    /// The payload would exceed the source-size limit. Checked BEFORE allocating.
    TooLarge,
}

/// Decode a `raw_hex` capsule **strictly** (§4.3.2).
///
/// Even-length valid hexadecimal, valid UTF-8, and the source-size limit applied
/// **before** the payload is allocated — a hostile or corrupt capsule may not
/// make the decoder allocate proportionally to what it claims (I-22). Decoded
/// source is never evaluated or reparsed during execution.
pub(crate) fn decode_raw_hex(
    kind: &str,
    hex: &str,
) -> Result<(DiagnosticKind, String), CapsuleError> {
    let kind = DiagnosticKind::from_capsule_name(kind).ok_or(CapsuleError::UnknownKind)?;
    if hex.len() % 2 != 0 {
        return Err(CapsuleError::NotHex);
    }
    // Size first: the byte count is `hex.len() / 2` before a single byte exists.
    if hex.len() / 2 > crate::QUERY_SOURCE_MAX_BYTES {
        return Err(CapsuleError::TooLarge);
    }
    let digits = hex.as_bytes();
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for pair in digits.chunks_exact(2) {
        let high = (pair[0] as char).to_digit(16).ok_or(CapsuleError::NotHex)?;
        let low = (pair[1] as char).to_digit(16).ok_or(CapsuleError::NotHex)?;
        bytes.push((high * 16 + low) as u8);
    }
    let text = String::from_utf8(bytes).map_err(|_| CapsuleError::NotUtf8)?;
    Ok((kind, text))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Diagnostic {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub span: Option<Span>,
    pub message: String,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<_>", optional))]
    pub suggestions: Vec<String>,
    /// Set for a diagnostic inside an `Off` subtree: the row renders greyed with
    /// its message but does NOT invalidate the query (§3.5).
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<_>", optional))]
    pub disabled: bool,
    pub kind: DiagnosticKind,
}

impl Diagnostic {
    pub fn new(kind: DiagnosticKind, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            span: None,
            message: message.into(),
            suggestions: Vec::new(),
            disabled: false,
            kind,
        }
    }

    pub(crate) fn with_span(mut self, span: Option<Span>) -> Diagnostic {
        self.span = span;
        self
    }
}

/// A sort/group/column/aggregate target: a property key or an OG-sortable field
/// name, kept as the user wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(transparent)]
pub struct Field(pub String);

impl Field {
    pub fn new(name: impl Into<String>) -> Field {
        Field(name.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SortDir {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ViewKind {
    /// The existing fourth view (`Macro.tsx:108-109`), which stays.
    Search,
    List,
    Table,
    Board,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum AggFn {
    Count,
    Sum,
    Avg,
}

/// Presentation. NEVER part of the filter (Q15): `sort-by`, `sample`,
/// `aggregate` and `group-by` are lifted here on parse and re-emitted from here
/// by the printers until P2 moves them to block properties.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ViewSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub view: Option<ViewKind>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<_>", optional))]
    pub sort: Vec<(Field, SortDir)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub group_by: Option<Field>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<_>", optional))]
    pub columns: Vec<Field>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<_>", optional))]
    pub aggregates: Vec<(Field, AggFn)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub sample: Option<u32>,
}

/// The non-presentation half of a page- or block-result display override.
///
/// Every member is optional because authored scoped properties have two kinds
/// of absence. A missing `tine.<scope>-display` marker means there is no draft
/// and the singular settings are inherited. A marker with no members is an
/// empty draft and clears those inherited settings. The list members retain a
/// third state, `Some(vec![])`, for an explicitly authored empty property.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DisplayDraft {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub sort: Option<Vec<(Field, SortDir)>>,
    /// `Some(Field(""))` is the durable explicit grouping clear.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub group_by: Option<Field>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub columns: Option<Vec<Field>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub aggregates: Option<Vec<(Field, AggFn)>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub sample: Option<u32>,
}

/// Which source of page membership a Friendly mixed search requests.
///
/// Absence is retained by [`ScopedDisplaySettings`] as compatibility state. It
/// is the command/execution layer's job to resolve that absence to the historic
/// names-and-aliases behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum FriendlyPageMatchScope {
    Names,
    Content,
    Both,
}

/// Typed scoped state read from a query block's `tine.*` properties.
///
/// This is deliberately separate from [`ViewSettings`]: the existing singular
/// merge remains the compatibility answer, while callers may independently
/// resolve page and block overrides. Unreadable property names are metadata,
/// not query diagnostics, so malformed display bytes cannot invalidate the
/// query predicate.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ScopedDisplaySettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub page_presentation: Option<ViewKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub page_display: Option<DisplayDraft>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub block_presentation: Option<ViewKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub block_display: Option<DisplayDraft>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub page_match_scope: Option<FriendlyPageMatchScope>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<_>", optional))]
    pub unreadable_settings: Vec<String>,
}

/// The two construction limits every result bridge already enforces
/// (`RESULT_BRIDGE_MAX_ROWS` / `RESULT_BRIDGE_MAX_BYTES`) — and nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bounds {
    pub max_rows: usize,
    pub max_bytes: usize,
}

/// One query. Its JSON is pinned by the golden fixtures under
/// `crates/tine-index/src/query/fixtures/query-ir/` (the TypeScript mirror,
/// `src/interface/ipc.gen.ts` declares the wire variants for the window).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Query {
    pub anchor: Anchor,
    pub filter: Filter,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<_>", optional))]
    pub diagnostics: Vec<Diagnostic>,
    pub source: Source,
}

impl Query {
    pub fn new(anchor: Anchor, filter: Filter, source: Source) -> Query {
        Query {
            anchor,
            filter,
            diagnostics: Vec::new(),
            source,
        }
    }

    /// A query with at least one ENABLED diagnostic is invalid: it returns zero
    /// results plus its diagnostics (§3.5). A diagnostic inside an `Off` subtree
    /// carries `disabled: true` and does not invalidate.
    pub fn is_invalid(&self) -> bool {
        self.diagnostics.iter().any(|d| !d.disabled)
    }

    /// **Semantic equality** (§3.5): the stored, editable form round-trip tests
    /// compare. Sets `source` to `Builder`; drops diagnostic spans, messages and
    /// suggestions (keeping each diagnostic's `kind` and `disabled`) and `Raw`
    /// spans. Tree rule: an originally empty `And`/`Or` becomes `True`/`False`;
    /// nested same-kind `And`/`Or` flatten; single-child groups collapse;
    /// `Off(Off(x))` becomes `Off(x)`. It does NOT remove identity elements,
    /// absorb, or fold constants (`And(a, True)` keeps `True`), and it keeps
    /// child order and `Off` nodes. O(tree size); allocates a copy.
    pub fn normalized(&self) -> Query {
        Query {
            anchor: self.anchor,
            filter: self.filter.normalize_tree(),
            diagnostics: self
                .diagnostics
                .iter()
                .map(|d| Diagnostic {
                    span: None,
                    message: String::new(),
                    suggestions: Vec::new(),
                    disabled: d.disabled,
                    kind: d.kind,
                })
                .collect(),
            source: Source::Builder,
        }
    }

    /// Whether the page-properties header block is one of the query's block
    /// rows: true for every query written block-anchored. Logseq stores the
    /// header as the page's first block (`:block/pre-block? true`), and its query
    /// path never filters it out, so a block query matches and shows it
    /// (D-20261004 D3, GH #617). A `@page` query that the legacy bridge lists
    /// block by block does not show it. The one answer: the engine's plan and
    /// the conceptual-model bridge's `showHeaders` both read it.
    pub fn shows_header_rows(&self) -> bool {
        self.anchor == Anchor::Block
    }

    /// Whether block rows keep only the top-level matches (a match whose
    /// immediate parent also matched is absorbed), OG's rule for every block
    /// result. Only an advanced query can turn it off, with
    /// `:remove-block-children? false` (see `query_edn::removes_block_children`),
    /// written in the advanced map itself or in the trailing options map the macro carries.
    /// A BEGIN_QUERY whose map embeds the simple DSL (`{:query (task TODO) ...}`) reaches the
    /// engine as `(task TODO) {:remove-block-children? false}`, so that map is read for an OG
    /// source too. O(options bytes), empty for most queries.
    pub fn removes_block_children(&self) -> bool {
        use crate::query_edn::removes_block_children as removes;
        match &self.source {
            Source::Advanced {
                original,
                og_options,
            } => removes(original) && removes(og_options),
            Source::Og { og_options, .. } => removes(og_options),
            _ => true,
        }
    }

    /// The filter as the walk and the lowering evaluate it: `Off` removed
    /// bottom-up (§3.5), and for an OG-dialect source OG's dropped clauses too
    /// (D-18).
    ///
    /// A query with no condition left answers as its dialect says:
    /// - a root emptied by disabling (`Off`) becomes `True` (§3.5);
    /// - a root emptied only by OG's dropped clauses is OG's nil query, which
    ///   runs nothing (`query_dsl.cljs` `parse` / `query`: a nil `:query`
    ///   never reaches `query-wrapper`), so it becomes `False`;
    /// - an OG-dialect query written with no condition at all (`{{query }}`)
    ///   is the same nil query (`parse` returns nil for a blank string, and
    ///   `components/query.cljs` `custom-query-inner` renders nothing), so it
    ///   becomes `False` too. Tine's own dialect keeps `@page` = every page.
    pub fn evaluable_filter(&self) -> Filter {
        let og = matches!(self.source, Source::Og { .. });
        if og && matches!(&self.filter, Filter::True) {
            return Filter::False;
        }
        if og && matches!(&self.filter, Filter::And { items } if items.is_empty()) {
            return Filter::False;
        }
        let omitted = if og {
            self.filter.without_og_dropped()
        } else {
            self.filter.without_off()
        };
        match omitted {
            Some(filter) => filter,
            None if self.filter.has_off() => Filter::True,
            None => Filter::False,
        }
    }
}

/// The advanced-query report, preserved verbatim from `AdvancedResult` (M5):
/// OG/TQL sources report an empty `ignored` and `supported = true`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct QueryReport {
    #[serde(default)]
    pub ran: Vec<String>,
    #[serde(default)]
    pub ignored: Vec<String>,
    pub supported: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum QueryStatisticsMarker {
    NonFinite,
    DivisionByZero,
    EmptyGroup,
    NonNumeric,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum QueryStatisticsCell {
    Number {
        #[serde(serialize_with = "serialize_finite_statistic")]
        value: f64,
        skipped: usize,
    },
    Marker {
        reason: QueryStatisticsMarker,
        skipped: usize,
    },
}

fn serialize_finite_statistic<S: serde::Serializer>(
    value: &f64,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    if !value.is_finite() {
        return Err(serde::ser::Error::custom(
            "statistics numbers must be finite",
        ));
    }
    serializer.serialize_f64(*value)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum QueryStatisticsGroupingStatus {
    None,
    Exact,
    UnsupportedFormula,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct QueryStatisticsGroup {
    pub key: Option<String>,
    pub count: usize,
    pub cells: Vec<QueryStatisticsCell>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct QueryStatistics {
    pub count: usize,
    pub aggregates: Vec<(Field, AggFn)>,
    pub group_by: Option<Field>,
    pub overall: Vec<QueryStatisticsCell>,
    pub groups: Option<Vec<QueryStatisticsGroup>>,
    pub grouping_status: QueryStatisticsGroupingStatus,
}

/// The runtime inputs an execution binds against (SPEC §4.4, §7.1, R5).
///
/// It exists because an advanced query's answer is a function of WHERE and WHEN
/// it runs, not only of its text: `?current-page` resolves against the page the
/// macro is rendered on, and `:today` / relative-date inputs against the day the
/// execution happens on. Both used to be folded in at parse time, which froze
/// one page's and one day's answer into a value the caller could then reuse
/// anywhere. `query_run` and `query_explain_empty` therefore take this, and
/// `crate::resolve_for_execution` is the ONE place it is consumed.
///
/// A request can name its execution day so that every execution, including
/// both families of one answer, resolves for that day.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ExecutionContext {
    /// The page the query is being rendered on, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub current_page: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub day: Option<i64>,
}

impl ExecutionContext {
    /// The context of an execution with no owning page — an export, a test, a
    /// command whose caller did not supply one. It is NOT "the current page is
    /// unknown, guess": `?current-page` simply has no binding and the clause
    /// that needs it stays unsupported (§4.4).
    pub fn none() -> ExecutionContext {
        ExecutionContext::default()
    }
}

/// `query_explain_empty`'s complete answer (SPEC §7.1, §4.4).
///
/// The rows alone were not enough: when execution-time resolution fails there
/// are no honest counts to report, and returning an empty row list without the
/// diagnostics and the support report would read as "every conjunct matches
/// nothing" instead of "this query was never bound".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ExplainEmptyResult {
    pub rows: Vec<crate::view::EmptyExplanation>,
    #[serde(default)]
    pub diagnostics: Vec<Diagnostic>,
    pub report: QueryReport,
}

// ---------------------------------------------------------------------------
// Registry wire types (SPEC §6.1). The PRODUCER is P0-rust Wave B; the shapes
// live here because the golden fixtures and the TypeScript mirror pin them
// alongside the rest of the IR.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ObservedType {
    Text,
    Number,
    Date,
    Checkbox,
    Ref,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Cardinality {
    One,
    Many,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RegistryRow {
    pub normalized_name: String,
    pub cardinality: Cardinality,
    pub observed_type: ObservedType,
    pub count_blocks: u64,
    pub count_pages: u64,
    /// Atom counts per class, in the `ObservedType` order above.
    #[serde(default)]
    pub histogram: Vec<(ObservedType, u64)>,
    pub mismatch_count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub declared: Option<(ObservedType, Cardinality)>,
    /// At most eight, by count.
    #[serde(default)]
    pub top_values: Vec<(String, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RegistrySnapshot {
    pub rows: Vec<RegistryRow>,
    pub generation: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// Source bytes walked to place spans.
        pub(super) static WALKED: Cell<usize> = const { Cell::new(0) };
    }

    /// Placing each unreadable part goes on from the last one: the source is
    /// walked a few times in all, not once per part.
    #[test]
    fn placing_unreadable_parts_walks_the_source_a_fixed_number_of_times() {
        for (part, count) in [
            ("(property) ", 4_000),
            (")", 16_000),
            ("(and 😀 (nohead é)) ", 2_000),
            ("(task [a (b)]) ", 500),
            ("\"\\q\" ", 4_000),
        ] {
            let source = part.repeat(count);
            WALKED.set(0);
            let day = tine_config::date::JournalDate::from_ordinal(20261224);
            let (query, _) =
                crate::og::parse_og(&source, day, &tine_config::date::JournalFormat::default());
            let walked = WALKED.get();
            assert!(
                walked <= 6 * source.len(),
                "{part:?}: {walked} of {}",
                source.len()
            );
            fn last(filter: &Filter) -> (&str, Span) {
                match filter {
                    Filter::And { items } => last(items.last().unwrap()),
                    Filter::Raw { text, span, .. } => (text, span.unwrap()),
                    read => panic!("{read:?}"),
                }
            }
            let (text, span) = last(&query.filter);
            let start = source.rfind(text).unwrap();
            assert_eq!(
                span,
                Span::from_byte_range(&source, start, start + text.len())
            );
        }
    }

    fn leaf_a() -> Filter {
        Filter::page_ref("a")
    }
    fn leaf_b() -> Filter {
        Filter::page_ref("b")
    }

    #[test]
    fn span_offsets_are_utf16_code_units_not_bytes() {
        // "😀" is 4 UTF-8 bytes and 2 UTF-16 code units; "é" is 2 and 1.
        let source = "😀é ab";
        assert_eq!(
            Span::from_byte_range(source, 0, 4),
            Span { start: 0, end: 2 }
        );
        assert_eq!(
            Span::from_byte_range(source, 4, 6),
            Span { start: 2, end: 3 }
        );
        assert_eq!(
            Span::from_byte_range(source, 7, 9),
            Span { start: 4, end: 6 }
        );
    }

    /// **R2.** Flattening is structural and stays; identity removal is gone.
    /// Both constants below are operands the author can see and disable, so
    /// erasing them would change what a disabled sibling means (§3.5).
    #[test]
    fn normalized_flattens_same_kind_groups_and_keeps_active_constants() {
        let query = Query::new(
            Anchor::Block,
            Filter::and(vec![
                Filter::and(vec![leaf_a(), Filter::True]),
                Filter::or(vec![Filter::False, leaf_b()]),
            ]),
            Source::Builder,
        );
        assert_eq!(
            query.normalized().filter,
            Filter::and(vec![
                leaf_a(),
                Filter::True,
                Filter::or(vec![Filter::False, leaf_b()]),
            ])
        );
    }

    #[test]
    fn normalized_empty_and_is_true_empty_or_is_false() {
        let and = Query::new(Anchor::Block, Filter::and(vec![]), Source::Builder);
        assert_eq!(and.normalized().filter, Filter::True);
        let or = Query::new(Anchor::Block, Filter::or(vec![]), Source::Builder);
        assert_eq!(or.normalized().filter, Filter::False);
    }

    /// §3.5: an originally empty group is an ACTIVE CONSTANT, including inside
    /// a relation predicate — distinct from a group emptied by disabling its
    /// children, which `without_off` removes entirely.
    #[test]
    fn an_originally_empty_group_inside_a_relation_is_an_active_constant() {
        let query = Query::new(
            Anchor::Block,
            Filter::rel(Rel::Children, Quant::Any, Filter::or(vec![])),
            Source::Builder,
        );
        assert_eq!(
            query.normalized().filter,
            Filter::rel(Rel::Children, Quant::Any, Filter::False)
        );
        // The disabled-children case is the contrast: removed, not `Any(True)`.
        let disabled = Filter::rel(Rel::Children, Quant::Any, Filter::off(leaf_a()));
        assert_eq!(disabled.without_off(), None);
    }

    #[test]
    fn normalized_collapses_nested_off() {
        let query = Query::new(
            Anchor::Block,
            Filter::off(Filter::off(leaf_a())),
            Source::Builder,
        );
        assert_eq!(query.normalized().filter, Filter::off(leaf_a()));
    }

    #[test]
    fn normalized_drops_source_and_spans_but_keeps_diagnostic_kinds() {
        let mut query = Query::new(
            Anchor::Block,
            Filter::Raw {
                text: "(frobnicate x)".into(),
                kind: DiagnosticKind::UnknownHead,
                span: Some(Span { start: 1, end: 5 }),
            },
            Source::Og {
                original: "(frobnicate x)".into(),
                og_options: String::new(),
            },
        );
        query
            .diagnostics
            .push(Diagnostic::new(DiagnosticKind::UnknownHead, "unknown head"));
        let normalized = query.normalized();
        assert_eq!(normalized.source, Source::Builder);
        assert_eq!(
            normalized.filter,
            Filter::raw("(frobnicate x)", DiagnosticKind::UnknownHead)
        );
        assert_eq!(normalized.diagnostics[0].message, "");
        assert_eq!(normalized.diagnostics[0].kind, DiagnosticKind::UnknownHead);
    }

    // --- §3.5 `Off` structural-omission truth cases ------------------------

    #[test]
    fn off_or_off_is_removed_entirely() {
        let filter = Filter::or(vec![Filter::off(leaf_a()), Filter::off(leaf_b())]);
        assert_eq!(filter.without_off(), None);
    }

    #[test]
    fn and_with_one_off_child_keeps_the_other() {
        let filter = Filter::and(vec![leaf_a(), Filter::off(leaf_b())]);
        assert_eq!(
            filter.without_off(),
            Some(Filter::and(vec![leaf_a()])),
            "an `and` keeps its enabled children and drops the disabled ones"
        );
    }

    #[test]
    fn not_of_off_is_removed_never_negated_true() {
        let filter = Filter::not(Filter::off(leaf_a()));
        assert_eq!(filter.without_off(), None);
    }

    #[test]
    fn relation_whose_predicate_is_entirely_off_is_removed_not_any_true() {
        let filter = Filter::rel(Rel::Children, Quant::Any, Filter::off(leaf_a()));
        assert_eq!(
            filter.without_off(),
            None,
            "`any(children, off(a))` must not degrade to `any(children, true)`"
        );
    }

    #[test]
    fn relation_predicate_keeps_its_enabled_conjunct() {
        let filter = Filter::rel(
            Rel::Children,
            Quant::Any,
            Filter::and(vec![leaf_a(), Filter::off(leaf_b())]),
        );
        assert_eq!(
            filter.without_off(),
            Some(Filter::rel(
                Rel::Children,
                Quant::Any,
                Filter::and(vec![leaf_a()])
            ))
        );
    }

    #[test]
    fn off_of_raw_is_removed_so_a_disabled_broken_row_still_returns_results() {
        let filter = Filter::off(Filter::raw("(frobnicate x)", DiagnosticKind::UnknownHead));
        assert_eq!(filter.without_off(), None);
    }

    #[test]
    fn a_fully_disabled_root_evaluates_as_true() {
        let query = Query::new(Anchor::Block, Filter::off(leaf_a()), Source::Builder);
        assert_eq!(query.evaluable_filter(), Filter::True);
    }

    #[test]
    fn a_disabled_diagnostic_does_not_invalidate_the_query() {
        let mut query = Query::new(Anchor::Block, Filter::off(leaf_a()), Source::Builder);
        let mut diagnostic = Diagnostic::new(DiagnosticKind::Syntax, "broken");
        diagnostic.disabled = true;
        query.diagnostics.push(diagnostic);
        assert!(!query.is_invalid());
        query
            .diagnostics
            .push(Diagnostic::new(DiagnosticKind::Syntax, "broken"));
        assert!(query.is_invalid());
    }

    #[test]
    fn has_props_leaf_sees_through_off_and_relations() {
        let filter = Filter::off(Filter::rel(
            Rel::Children,
            Quant::Any,
            Filter::rel(
                Rel::Props,
                Quant::Any,
                Filter::attr(Attr::Key, CmpOp::Eq, Value::text("k")),
            ),
        ));
        assert!(filter.has_props_leaf());
        assert!(!Filter::off(leaf_a()).has_props_leaf());
    }
    #[test]
    fn leaf_walk_order_and_short_circuit_share_disabled_relation_traversal() {
        let filter = Filter::off(Filter::rel(
            Rel::Children,
            Quant::Any,
            Filter::And {
                items: vec![leaf_a(), leaf_a()],
            },
        ));
        let mut visited = Vec::new();
        filter.for_each_leaf(&mut |leaf| visited.push(leaf));
        assert_eq!(visited.len(), 5);
        let mut calls = 0;
        assert!(filter.any_leaf(&mut |leaf| {
            assert!(std::ptr::eq(leaf, visited[calls]));
            calls += 1;
            calls == 2
        }));
        assert_eq!(
            calls, 2,
            "I-12: Filter::visit_leaves must retain allocation-free early exit"
        );
        calls = 0;
        assert!(!filter.any_leaf(&mut |_| {
            calls += 1;
            false
        }));
        assert_eq!(calls, 5);
    }
}

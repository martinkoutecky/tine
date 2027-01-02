//! What a block brings in from elsewhere when it leaves Tine, as a copied piece (`take`) or on paper (`print`), and what is to be
//! said with it: what was left out, and who wrote a comment. Both ask here, so that neither shows less than there is without
//! a word.
use crate::answer::{Answer, AskedQuery, Totalled};
use crate::lists::Lists;
use crate::query::{Clock, answered_once};
use page::{Kind, Meaning, PropertyName, QueryText, SlotKind, Snapshot, Source, embeds, queries, slots};
use queries::{Half, LeftOut, NotRun};
use rules::{Block, BlockId, PageId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::Range;
use ts_rs::TS;

/// What is said of the answer to a query, in the words of the window; `{n}`, `{of}` and `{part}` are gaps.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AnswerLabels {
    pub pages: String,
    pub blocks: String,
    /// How many were found: one, and any other number.
    pub count_one: String,
    pub count_other: String,
    pub sampled: String,
    pub not_counted: String,
    /// A block has more queries than are asked.
    pub too_many: String,
    pub not_run: String,
    /// By the names of `WhyNotRun` and `WhyLeftOut`.
    pub not_run_why: BTreeMap<String, String>,
    pub left_out_why: BTreeMap<String, String>,
    /// The filter is wrong in some row, so all are there.
    pub filter_off: String,
    /// How the window writes numbers: its signs from nought to nine, and what stands between thousands.
    pub digits: String,
    pub thousands: String,
}

impl AnswerLabels {
    pub(crate) fn why_not(&self, refused: &NotRun) -> String {
        match self.not_run_why.get(&format!("{:?}", refused.why)) {
            Some(said) => said.replace("{part}", &refused.part),
            None if refused.part.is_empty() => self.not_run.clone(),
            None => format!("{}: {}", self.not_run, refused.part),
        }
    }

    /// Each part of the query that was not asked.
    pub(crate) fn left_out(&self, answer: &Answer) -> Vec<String> {
        let why = |LeftOut { part, why }: &LeftOut| match self.left_out_why.get(&format!("{why:?}")) {
            Some(said) => said.replace("{part}", part),
            None => part.clone(),
        };
        let off = answer.arranged.as_ref().and_then(|a| a.filter_off.as_ref()).map(|_| self.filter_off.clone());
        off.into_iter().chain(answer.left_out.iter().map(why)).collect()
    }

    /// These are some of all that fit, by chance.
    pub(crate) fn sampled(&self, answer: &Answer) -> Option<String> {
        let (n, of) = answer.arranged.as_ref().map(|a| (a.results, a.matches)).filter(|(n, of)| n < of)?;
        Some(self.sampled.replace("{n}", &self.number(n)).replace("{of}", &self.number(of)))
    }

    /// How many were found.
    pub(crate) fn count(&self, results: usize) -> String {
        let said = if results == 1 { &self.count_one } else { &self.count_other };
        said.replace("{n}", &self.number(results))
    }

    fn number(&self, n: usize) -> String {
        let plain = n.to_string();
        let mut said = String::new();
        for (at, digit) in plain.chars().enumerate() {
            if at > 0 && (plain.len() - at).is_multiple_of(3) {
                said.push_str(&self.thousands);
            }
            let own = digit.to_digit(10).and_then(|value| self.digits.chars().nth(value as usize));
            said.push(own.unwrap_or(digit));
        }
        said
    }

    pub(crate) fn total(&self, total: &Totalled) -> String {
        let said = format!("{}: {}", total.of.name(), total.value);
        match total.left_out {
            0 => said,
            n => format!("{said} ({})", self.not_counted.replace("{n}", &self.number(n))),
        }
    }

    pub(crate) fn half(&self, half: Half) -> String {
        match half {
            Half::Pages => self.pages.clone(),
            Half::Blocks => self.blocks.clone(),
        }
    }
}

pub(crate) enum Inner {
    Embed(Source),
    Query(Box<QueryText>),
    /// The pages under this name.
    Tree(String),
}

/// In the order in which they stand in its text, each with its place there.
pub(crate) struct Brought {
    pub(crate) parts: Vec<(Range<usize>, Inner)>,
    /// Further queries stand there as they are written.
    pub(crate) has_more: bool,
}

pub(crate) fn brought(block: &Block, kind: Kind) -> Brought {
    let asked = queries(block, kind);
    let last = asked.last().map(|query| query.part.end);
    let has_more = last.is_some_and(|end| {
        let behind = Block::new(block.id, block.depth, block.text()[end..].to_owned(), block.id.0);
        !queries(&behind, kind).is_empty()
    });
    let trees = slots(block, kind).into_iter().filter_map(|slot| match slot.what {
        SlotKind::Tree(under) => Some((slot.from..slot.to, Inner::Tree(under))),
        _ => None,
    });
    let embeds = embeds(block, kind).into_iter().map(|embed| (embed.part, Inner::Embed(embed.source)));
    let asked = asked.into_iter().map(|query| (query.part.clone(), Inner::Query(Box::new(query))));
    let mut parts: Vec<_> = embeds.chain(asked).chain(trees).collect();
    parts.sort_by_key(|(part, _)| part.start);
    Brought { parts, has_more }
}

/// The whole answer: where pages and blocks are asked for, pages first. If neither runs for the same reason, it is said once.
pub(crate) fn halves(
    query: &QueryText,
    within: (PageId, BlockId),
    graph: &Snapshot,
    lists: &Lists,
    clock: Clock,
    comments: bool,
) -> Vec<(Option<Half>, Result<Answer, NotRun>)> {
    let here = graph.directory.name_of(within.0).map(str::to_owned);
    let both = if query.looks.pages_too.is_some() { &[Some(Half::Pages), Some(Half::Blocks)][..] } else { &[None] };
    let asked = |half| AskedQuery {
        text: query.text.clone(),
        language: query.language,
        looks: query.looks.clone(),
        here: here.clone(),
        within: Some(within),
        draw: 0,
        half,
        seen: vec![],
        stays: vec![],
    };
    let mut all: Vec<_> =
        both.iter().map(|&half| (half, answered_once(&asked(half), graph, lists, clock, comments))).collect();
    if let [(_, Err(one)), (_, Err(other))] = &all[..]
        && one == other
    {
        all.truncate(1);
    }
    all
}

/// Of a comment at the margin, or an answer to one.
pub(crate) struct Remark {
    author: Option<String>,
    date: Option<String>,
    quote: Option<String>,
    resolved: bool,
}

impl Remark {
    pub(crate) fn is_one(said: &Meaning) -> bool {
        said.property(&PropertyName::QUOTE).is_some()
    }

    pub(crate) fn of(said: &Meaning, is_under_one: bool) -> Option<Self> {
        let is_answer = || said.author().is_some() || said.property(&PropertyName::SENT).is_some();
        (Self::is_one(said) || is_under_one && is_answer()).then(|| Self {
            author: said.author().map(str::to_owned),
            date: said.value(&PropertyName::SENT).map(str::to_owned),
            quote: said.value(&PropertyName::QUOTE).filter(|quote| !quote.is_empty()).map(str::to_owned),
            resolved: said.value(&PropertyName::of("tine.resolved")) == Some("true"),
        })
    }

    /// `Comment — Bob, 2026-11-07 (what it is about)`
    pub(crate) fn says(&self, comment: &str, resolved: &str) -> String {
        let who: Vec<&str> = self.author.as_deref().into_iter().chain(self.date.as_deref()).collect();
        let mut parts = vec![comment.to_owned()];
        parts.extend((!who.is_empty()).then(|| who.join(", ")));
        parts.extend(self.resolved.then(|| resolved.to_owned()));
        let head = parts.join(" — ");
        self.quote.as_ref().map_or(head.clone(), |quote| format!("{head} ({quote})"))
    }
}

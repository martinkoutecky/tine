//! What shows with today at its foot (06): sections, each a query as it would stand in a block. So it is one and the same whether
//! Tine shows them by itself or the user has them on a page, to arrange them.
use crate::edn::quoted;
use crate::query::queries;
use crate::{Kind, Language, QueryText, Settings, Slot, SlotKind, meaning, slots, visible, visible_but_queries};
use rules::{Block, BlockId, Stamp};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TodaySection {
    /// Of the block that asks the same, in Markdown.
    pub text: String,
    pub query: QueryText,
    pub folded: bool,
    /// By this one knows again how it was left, whatever its title and its days are now.
    pub key: String,
}

/// What a block asks that says nothing else.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Asks {
    Query(Box<QueryText>),
    /// `{{upcoming}}`
    Upcoming,
}

/// Overdue by more days than these is said in one line.
const LONG_OVERDUE: usize = 7;

/// `due`, `overdue`: the titles of Tine's own.
pub fn sections_of_today(settings: &Settings, due: &str, overdue: &str) -> Vec<TodaySection> {
    let mut all = Vec::new();
    if settings.dated_with_today {
        let within = |date: &str| format!("{date} between '-{LONG_OVERDUE}d' and '+{}d'", settings.days_ahead);
        let near = format!("({} or {})", within("scheduled"), within("deadline"));
        let long_ago = format!("(scheduled < '-{LONG_OVERDUE}d' or deadline < '-{LONG_OVERDUE}d') and not {near}");
        // a template is a pattern of a task, and no task (Q-TASKS-IN-TEMPLATES)
        let is_open = "not task in ('DONE', 'CANCELED', 'CANCELLED') and prop('template') is null \
                       and none(ancestors, prop('template') is not null)";
        let own = |key: &str, dates: &str, title: &str, folded: &str| {
            let options = format!("{{:title {} :group-by-page? false :remove-block-children? false}}", quoted(title));
            let query = format!("{{{{tine-query @block and {dates} and {is_open} {options}}}}}");
            section(format!("{query}\ntine.sort:: tine.due{folded}"), Some(key))
        };
        all.push(own("due", &near, due, ""));
        all.push(own("overdue", &long_ago, overdue, "\ncollapsed:: true"));
    }
    all.extend(
        settings.queries_with_today.iter().map(|map| section(format!("#+BEGIN_QUERY\n{map}\n#+END_QUERY"), None)),
    );
    all
}

fn section(text: String, key: Option<&str>) -> TodaySection {
    let block = Block::new(BlockId(Stamp::new(0, 1)), 0, text.clone(), Stamp::new(0, 2));
    let found = queries(&block, Kind::Markdown).into_iter().next();
    let query = found.unwrap_or_else(|| QueryText::alone(&text, Language::Logseq));
    let folded = query.collapsed || meaning(&block, Kind::Markdown).folded();
    let key = key.map_or_else(|| text.clone(), str::to_owned);
    TodaySection { text, query, folded, key }
}

/// The pages that say of themselves that they arrange it; the first of them counts.
pub const ARRANGES_TODAY: &str =
    "@page and (page_prop('tine.journal-sections') = 'true' or page_prop('tine/journal-sections') = 'true')";

/// `None`: it has words of its own, or asks nothing.
pub fn asks_alone(block: &Block, kind: Kind) -> Option<Asks> {
    if !block.text().contains("{{") && !block.text().contains("#+") {
        return None; // most blocks
    }
    if let Some(query) = queries(block, kind).into_iter().next() {
        return visible_but_queries(block, kind).trim().is_empty().then(|| Asks::Query(Box::new(query)));
    }
    let is_all = |slot: &Slot| block.text().get(slot.from..slot.to) == Some(visible(block, kind).trim());
    slots(block, kind).iter().any(|slot| slot.what == SlotKind::Upcoming(()) && is_all(slot)).then_some(Asks::Upcoming)
}

//! How the answer of a query is to look, as the properties of its block say (chapter 08): kept there and read here, and
//! nowhere else. What the query's own text says of it, `queries` reads.
use crate::edn::{self, Edn};
use crate::{Kind, Property, PropertyName, formula, from_url, meaning};
use rules::Block;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum View {
    List,
    Table,
    Board,
    /// Never the answer of a query: what is under the block, its children as rows and theirs as cells.
    Grid,
    /// Each result by itself with the place where it stands, and what is under it folded, as a search shows them.
    Excerpts,
}

/// Something about a block or a page: a column, or by what results are sorted and grouped (09).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub enum Field {
    /// The block's own words; of a page its name.
    Title,
    State,
    Priority,
    Scheduled,
    Deadline,
    /// The earlier of these two.
    Due,
    Tags,
    Page,
    Property(PropertyName),
    Formula(PropertyName),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SortBy {
    pub field: Field,
    /// For priorities that is from A on: A is the highest.
    pub descending: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum GroupBy {
    Nothing,
    Field(Field),
}

/// What is said under a column, of all its values (09).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Total {
    Sum,
    Average,
    Median,
    Min,
    Max,
    Range,
    /// Of the values as the whole, not a sample.
    Stddev,
    Earliest,
    Latest,
    Empty,
    Filled,
    Unique,
    Checked,
    Unchecked,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TotalOf {
    /// How many results there are.
    Count,
    Field(Field, Total),
}

/// Nothing where nobody has said it. What is empty says that there is to be none.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AnswerLook {
    pub view: Option<View>,
    pub sort: Option<Vec<SortBy>>,
    pub group: Option<GroupBy>,
    /// The groups with most results come first, not in the order of what they are grouped by.
    pub largest_first: Option<bool>,
    /// 0: all.
    pub sample: Option<usize>,
    /// Of a table, in this order.
    pub columns: Option<Vec<Field>>,
    /// Of a table of what is under a block: these stand first, also without a value; what else a row has comes behind them (09).
    pub fields: Option<Vec<Field>>,
    pub totals: Option<Vec<TotalOf>>,
    /// Above a result stands what it is under.
    pub ways: Option<bool>,
    /// The results of a page stand under its name.
    pub by_page: Option<bool>,
}

/// All that a block says of the look of its answer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Looks {
    #[serde(default)]
    pub expressions: Vec<Expression>,
    /// Of these the kind is said, so they are columns also where no row has one (05).
    #[serde(default)]
    pub declared: Vec<Field>,
    /// Of the blocks and of the pages that are found, by the properties of ours.
    pub blocks: AnswerLook,
    pub pages: AnswerLook,
    /// By Logseq's; its order counts in a table alone, as there.
    pub logseq: AnswerLook,
    /// Beside the blocks that fit, pages are found too, as an answer of their own (07). `None`: only what the text asks for.
    pub pages_too: Option<PagesBy>,
}

/// A column that is worked out, or, without a name, the filter (09). As he typed it, also if nobody can read it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Expression {
    pub name: Option<PropertyName>,
    pub source: String,
}

/// When a page counts, of which words are asked for that its blocks have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PagesBy {
    /// Its name has them.
    Name,
    /// The blocks on it have them, taken together.
    Text,
    Either,
}

/// One thing that is to be so from now on. `None`: the block says nothing of it any more, so it is as the query's text says, or
/// as usual.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum LookChange {
    /// `was`: what he saw when he began to change it; if the line says something else by now, nothing is done.
    Expression {
        name: Option<PropertyName>,
        was: Option<String>,
        source: Option<String>,
    },
    View(Option<View>),
    Sort(Option<Vec<SortBy>>),
    Group(Option<GroupBy>),
    LargestFirst(Option<bool>),
    Sample(Option<usize>),
    /// `as_logseq`: it is a table by Logseq's own settings, so its line is written, as long as it can say these.
    Columns {
        these: Option<Vec<Field>>,
        as_logseq: bool,
    },
    Fields(Vec<Field>),
    Totals(Option<Vec<TotalOf>>),
    Ways(Option<bool>),
    PagesToo(Option<PagesBy>),
}

impl View {
    fn named(name: &str) -> Option<Self> {
        Some(match name.trim().to_lowercase().as_str() {
            "list" => View::List,
            "table" => View::Table,
            "board" => View::Board,
            "grid" => View::Grid,
            "search" => View::Excerpts,
            _ => return None,
        })
    }
    fn name(self) -> &'static str {
        match self {
            View::List => "list",
            View::Table => "table",
            View::Board => "board",
            View::Grid => "grid",
            View::Excerpts => "search",
        }
    }
}

const OWN: [(&str, Field); 8] = [
    ("title", Field::Title),
    ("state", Field::State),
    ("priority", Field::Priority),
    ("scheduled", Field::Scheduled),
    ("deadline", Field::Deadline),
    ("tine.due", Field::Due), // as no property of a user's begins
    ("tags", Field::Tags),
    ("page", Field::Page),
];

impl Field {
    /// `state`, `cost`, `prop:cost`, `formula:rest`. `None`: no name stands there.
    pub fn named(name: &str) -> Option<Self> {
        let name = name.trim();
        if let Some(own) = name.strip_prefix("prop:") {
            return Some(Field::Property(PropertyName::of(own.trim()))).filter(|_| !own.trim().is_empty());
        }
        if let Some(formula) = name.strip_prefix("formula:").or(name.strip_prefix("formula.")) {
            return Some(Field::Formula(PropertyName::of(formula.trim()))).filter(|_| !formula.trim().is_empty());
        }
        let lower = name.to_lowercase();
        let own = OWN.iter().find(|(word, _)| *word == lower).map(|(_, field)| field.clone());
        own.or_else(|| (!name.is_empty()).then(|| Field::Property(PropertyName::of(name))))
    }

    /// As `named` reads it; `prop:` only where a name would else be read as another field.
    pub fn name(&self) -> String {
        match self {
            Field::Property(name) if Field::named(name.as_page()).as_ref() == Some(self) => name.as_page().to_owned(),
            _ => self.whole_name(),
        }
    }

    fn whole_name(&self) -> String {
        match self {
            Field::Property(name) => format!("prop:{}", name.as_page()),
            Field::Formula(name) => format!("formula:{}", name.as_page()),
            own => OWN.iter().find(|(_, field)| field == own).map_or("", |(word, _)| word).to_owned(),
        }
    }

    /// Logseq's `:status` and its like. `:state` is a property there.
    fn of_logseq(key: &str) -> Self {
        match key {
            "block" => Field::Title,
            "state" | "title" => Field::Property(PropertyName::of(key)),
            _ => Field::named(key).unwrap_or(Field::Title),
        }
    }
    fn as_logseq(&self) -> Option<String> {
        let key = match self {
            Field::Title => "block".to_owned(),
            Field::Property(name) => name.as_page().to_owned(),
            Field::State | Field::Formula(_) => return None,
            own => own.whole_name(),
        };
        let is_key = !key.is_empty() && key.chars().all(|c| c.is_alphanumeric() || "-_.*+!?/".contains(c));
        (is_key && Field::of_logseq(&key) == *self).then(|| format!(":{key}"))
    }
}

impl Total {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "sum" => Total::Sum,
            "average" | "avg" => Total::Average,
            "median" => Total::Median,
            "min" => Total::Min,
            "max" => Total::Max,
            "range" => Total::Range,
            "stddev" => Total::Stddev,
            "earliest" => Total::Earliest,
            "latest" => Total::Latest,
            "empty" => Total::Empty,
            "filled" | "count" => Total::Filled,
            "unique" => Total::Unique,
            "checked" => Total::Checked,
            "unchecked" => Total::Unchecked,
            _ => return None,
        })
    }
    /// As the line of a query has it (08).
    pub fn name(self) -> &'static str {
        match self {
            Total::Sum => "sum",
            Total::Average => "avg",
            Total::Median => "median",
            Total::Min => "min",
            Total::Max => "max",
            Total::Range => "range",
            Total::Stddev => "stddev",
            Total::Earliest => "earliest",
            Total::Latest => "latest",
            Total::Empty => "empty",
            Total::Filled => "filled",
            Total::Unique => "unique",
            Total::Checked => "checked",
            Total::Unchecked => "unchecked",
        }
    }
}

impl TotalOf {
    fn named(name: &str) -> Option<Self> {
        if name.trim().eq_ignore_ascii_case("count") {
            return Some(TotalOf::Count);
        }
        let (field, how) = name.rsplit_once('=')?;
        Some(TotalOf::Field(Field::named(field)?, Total::named(&how.trim().to_lowercase())?))
    }
    /// As the line has it.
    pub fn name(&self) -> String {
        match self {
            TotalOf::Count => "count".to_owned(),
            TotalOf::Field(field, how) => format!("{}={}", field.name(), how.name()),
        }
    }
}

impl SortBy {
    fn named(name: &str) -> Option<Self> {
        let (field, way) = name.trim().rsplit_once(char::is_whitespace).unwrap_or((name, ""));
        let descending = way.eq_ignore_ascii_case("desc");
        let field = if descending || way.eq_ignore_ascii_case("asc") { field } else { name };
        Some(SortBy { field: Field::named(field)?, descending })
    }
    fn name(&self) -> String {
        format!("{}{}", self.field.name(), if self.descending { " desc" } else { "" })
    }
}

/// `a; b`: what can be read of it. `None`: there is something, and nothing of it can.
fn each<T>(said: &str, one: impl Fn(&str) -> Option<T>) -> Option<Vec<T>> {
    let parts = || said.split(';').filter(|part| !part.trim().is_empty());
    let read: Vec<T> = parts().filter_map(one).collect();
    (!read.is_empty() || parts().next().is_none()).then_some(read)
}

impl AnswerLook {
    /// `:table-view? true` and its like in the map of a query's text.
    pub fn in_options(map: &str) -> Self {
        let Some(map) = edn::read(map) else { return AnswerLook::default() };
        let is = |key: &str| map.get(key).and_then(Edn::yes);
        AnswerLook {
            view: is("table-view?").map(|is_table| if is_table { View::Table } else { View::List }),
            ways: is("breadcrumb-show?"),
            by_page: is("group-by-page?"),
            ..AnswerLook::default()
        }
    }

    /// What this says; of what it doesn't, the other.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        AnswerLook {
            view: self.view.or(other.view),
            sort: self.sort.or(other.sort),
            group: self.group.or(other.group),
            largest_first: self.largest_first.or(other.largest_first),
            sample: self.sample.or(other.sample),
            columns: self.columns.or(other.columns),
            fields: self.fields.or(other.fields),
            totals: self.totals.or(other.totals),
            ways: self.ways.or(other.ways),
            by_page: self.by_page.or(other.by_page),
        }
    }
}

impl Looks {
    pub fn of(block: &Block, kind: Kind) -> Self {
        Looks::read(block, kind, false)
    }

    /// What this column is computed by, or what the filter says.
    pub fn expression(&self, name: Option<&PropertyName>) -> Option<&str> {
        self.expressions.iter().find(|e| e.name.as_ref() == name).map(|e| e.source.as_str())
    }

    /// `is_under`: of the table of what is under it.
    pub(crate) fn read(block: &Block, kind: Kind, is_under: bool) -> Self {
        let said = meaning(block, kind);
        let ours = |of: &str| {
            let line = |name: &str| said.value(&PropertyName::of(&format!("tine.{of}{name}"))).map(str::trim);
            let whole_group = |said: &str| match said {
                "" => Some(GroupBy::Nothing),
                said => Field::named(said).map(GroupBy::Field),
            };
            // `name=kind` in the older line is about the kinds of a table's columns (05)
            let older_columns = || line("fields").filter(|said| !is_under && !said.contains('='));
            AnswerLook {
                view: line("view").and_then(View::named),
                sort: line("sort").and_then(|said| each(said, SortBy::named)),
                group: line("group-field").or_else(|| line("group-by")).and_then(whole_group),
                largest_first: line("group-order").map(|said| said.eq_ignore_ascii_case("count")),
                sample: line("sample").and_then(|said| if said.is_empty() { Some(0) } else { said.parse().ok() }),
                columns: line("columns").or_else(older_columns).and_then(|said| each(said, Field::named)),
                fields: line("fields")
                    .filter(|_| is_under)
                    .and_then(|said| each(said, |part| name_in("fields", part).1)),
                totals: line("col-aggregates").and_then(|said| each(said, TotalOf::named)),
                ways: line("breadcrumbs").and_then(yes),
                by_page: None,
            }
        };
        let all = ours("");
        let theirs = |name: &str| said.value(&PropertyName::of(name)).map(str::trim);
        let by = theirs("query-sort-by").map(|by| by.trim_start_matches(':')).filter(|by| !by.is_empty());
        let logseq = AnswerLook {
            view: theirs("query-table").and_then(yes).map(|yes| if yes { View::Table } else { View::List }),
            sort: by.map(|by| {
                let descending = theirs("query-sort-desc").and_then(yes).unwrap_or(true);
                vec![SortBy { field: Field::of_logseq(by), descending }]
            }),
            columns: theirs("query-properties").and_then(edn::read).and_then(|said| match said {
                Edn::Row(keys) if !keys.is_empty() => {
                    let mut fields: Vec<Field> = Vec::new();
                    for key in keys {
                        let (Edn::Key(key) | Edn::Text(key)) = key else { continue };
                        let field = Field::of_logseq(&key);
                        if !fields.contains(&field) {
                            fields.push(field);
                        }
                    }
                    Some(fields)
                }
                _ => None,
            }),
            ..AnswerLook::default()
        };
        let is = |name: &str, word: &str| theirs(name).is_some_and(|said| said.eq_ignore_ascii_case(word));
        let by = [("content", PagesBy::Text), ("both", PagesBy::Either)];
        let by = by.into_iter().find(|(word, _)| is(MATCH_SCOPE, word)).map_or(PagesBy::Name, |(_, by)| by);
        let pages_too = is(RESULT_KINDS, "pages-and-blocks").then_some(by);
        let expression = |line: &Property| {
            let name = match line.name.as_page() {
                "tine.filter" => None,
                name => Some(PropertyName::of(name.strip_prefix("tine.formula.")?)),
            };
            Some(Expression { name, source: formula::from_stored(line.value.trim()) })
        };
        let expressions = said.values().filter_map(expression).collect();
        let fields = theirs("tine.fields").into_iter().flat_map(|said| said.split(';'));
        let declared = fields.filter(|part| part.contains('=')).filter_map(|part| name_in("fields", part).1).collect();
        Looks {
            expressions,
            declared,
            blocks: ours("block-").or(all.clone()),
            pages: ours("page-").or(all),
            logseq,
            pages_too,
        }
    }
}

const RESULT_KINDS: &str = "tine.result-kinds";
const MATCH_SCOPE: &str = "tine.page-match-scope";

fn yes(said: &str) -> Option<bool> {
    if said.eq_ignore_ascii_case("true") { Some(true) } else { said.eq_ignore_ascii_case("false").then_some(false) }
}

/// The properties that are to say something else for it, or to go: to be set one after the other. `of_pages`: pages are found, for
/// which a block can say it apart from blocks, and then that line is the one that is read. Where both are found each says it apart.
pub fn set_answer_look(
    block: &Block,
    kind: Kind,
    of_pages: bool,
    change: &LookChange,
) -> Vec<(PropertyName, Option<String>)> {
    let said = meaning(block, kind);
    let now = |name: &str| said.value(&PropertyName::of(name)).map(str::to_owned);
    let joined = |parts: Vec<String>| parts.join("; ");
    let (part, other) = if of_pages { ("tine.page-", "tine.block-") } else { ("tine.block-", "tine.page-") };
    let looks = Looks::of(block, kind);
    let is_apart = looks.pages_too.is_some();
    let has = |name: &str| now(name).is_some();
    // the names of one line, the one that is read first before the others
    let lines = |names: &[&str]| -> Vec<String> {
        let all = [part, "tine."].into_iter().flat_map(|of| names.iter().map(move |name| format!("{of}{name}")));
        all.filter(|name| has(name)).collect()
    };
    // said where it is read; if nothing is to be said, no line may be left that would count then
    let set = |names: &[&str], value: Option<String>| -> Vec<(PropertyName, Option<String>)> {
        let there = lines(names);
        let Some(value) = value else {
            // a line for both has said it for the others too, and for them it stays so
            let of_others = |name: &&&str| {
                is_apart && !names.iter().any(|one| has(&format!("{other}{one}"))) && has(&format!("tine.{name}"))
            };
            let is_older = |name: &str| name == "fields" && now("tine.fields").is_some_and(|said| said.contains('='));
            let left = names
                .iter()
                .filter(|name| !is_older(name))
                .find(of_others)
                .map(|name| (format!("{other}{name}"), now(&format!("tine.{name}"))));
            let gone = there.iter().map(|name| (PropertyName::of(name), None));
            return left.into_iter().map(|(name, value)| (PropertyName::of(&name), value)).chain(gone).collect();
        };
        let has_own = there.first().is_some_and(|name| name.starts_with(part));
        let of = if has_own || is_apart { part } else { "tine." };
        vec![(PropertyName::of(&format!("{of}{}", names[0])), Some(value))]
    };
    match change {
        LookChange::Expression { name, was, source } => {
            let line = (expression_key(name.as_ref()), source.as_deref().map(formula::to_stored));
            let Some(column) = name.clone().map(Field::Formula) else { return vec![line] };
            let look = if of_pages { looks.pages } else { looks.blocks };
            // where columns are chosen, a new one is chosen too; one that is gone goes from all lists
            let others = match (look.or(looks.logseq).columns, was, source) {
                (Some(mut these), None, Some(_)) if !these.contains(&column) => {
                    these.push(column);
                    set(&["columns"], Some(joined(these.iter().map(Field::name).collect())))
                }
                (_, _, None) => with_other_column(block, kind, &column, None).unwrap_or_default(),
                _ => vec![],
            };
            std::iter::once(line).chain(others).collect()
        }
        LookChange::View(view) => set(&["view"], view.map(|v| v.name().to_owned())),
        LookChange::Sort(sort) => {
            set(&["sort"], sort.as_ref().map(|all| joined(all.iter().map(SortBy::name).collect())))
        }
        LookChange::Group(group) => {
            let value = group.as_ref().map(|group| match group {
                GroupBy::Nothing => String::new(),
                GroupBy::Field(field) => field.whole_name(),
            });
            set(&["group-field", "group-by"], value)
        }
        LookChange::Sample(sample) => {
            set(&["sample"], sample.map(|n| if n == 0 { String::new() } else { n.to_string() }))
        }
        LookChange::Columns { these: Some(these), as_logseq } => {
            let keys: Option<Vec<String>> = these.iter().map(Field::as_logseq).collect();
            match keys.filter(|keys| *as_logseq && !is_apart && lines(&["columns"]).is_empty() && !keys.is_empty()) {
                Some(keys) => {
                    vec![(PropertyName::of("query-properties"), Some(format!("[{}]", keys.join(" "))))]
                }
                None => set(&["columns"], Some(joined(these.iter().map(Field::name).collect()))),
            }
        }
        LookChange::Columns { these: None, .. } => {
            let mut gone = set(&["columns", "fields"], None);
            // `name=kind` in the older line is about something else
            gone.retain(|(name, _)| {
                !name.as_page().ends_with("fields") || !said.value(name).is_some_and(|v| v.contains('='))
            });
            // Logseq's line is for both, too: the others keep what it says
            let others_own =
                ["columns", "fields"].iter().any(|name| has(&format!("{other}{name}")) || has(&format!("tine.{name}")));
            if let Some(columns) = looks.logseq.columns.filter(|_| is_apart && !others_own) {
                let names = joined(columns.iter().map(Field::name).collect());
                gone.push((PropertyName::of(&format!("{other}columns")), Some(names)));
            }
            gone.push((PropertyName::of("query-properties"), None));
            gone
        }
        LookChange::Fields(these) => {
            let old = now("tine.fields").unwrap_or_default();
            let parts = || old.split(';').map(str::trim).filter(|part| !part.is_empty());
            let of = |part: &str| name_in("fields", part).1;
            // with the kind that was said of it
            let one = |field: &Field| {
                let there = parts().find(|part| of(part).as_ref() == Some(field)).map(str::to_owned);
                there.unwrap_or_else(|| match field {
                    Field::Property(_) => field.name(),
                    own => format!("{0}={0}", own.name()),
                })
            };
            let others = parts().filter(|part| of(part).is_none_or(|field| !these.contains(&field)));
            let all = these.iter().map(one).chain(others.map(str::to_owned)).collect();
            vec![("tine.fields".into(), Some(joined(all)))]
        }
        LookChange::Totals(totals) => {
            // what nobody here can read is somebody else's, and stays
            let others = |name: &str| -> Vec<String> {
                let old = now(name).unwrap_or_default();
                let parts = old.split(';').map(str::trim).filter(|p| !p.is_empty() && TotalOf::named(p).is_none());
                parts.map(str::to_owned).collect()
            };
            let said = totals.as_ref().map(|all| all.iter().map(TotalOf::name).collect::<Vec<_>>());
            let all = set(&["col-aggregates"], said.as_ref().map(|_| String::new()));
            let with_others = |(name, value): (PropertyName, _)| {
                if name.as_page().starts_with(other) {
                    return (name, value);
                }
                let parts: Vec<String> = said.iter().flatten().cloned().chain(others(name.as_page())).collect();
                (name, (said.is_some() || !parts.is_empty()).then(|| joined(parts)))
            };
            all.into_iter().map(with_others).collect()
        }
        LookChange::LargestFirst(largest) => {
            set(&["group-order"], largest.map(|yes| if yes { "count" } else { "" }.to_owned()))
        }
        LookChange::Ways(ways) => set(&["breadcrumbs"], ways.map(|w| w.to_string())),
        LookChange::PagesToo(by) => {
            let scope = match by {
                Some(PagesBy::Text) => Some("content"),
                Some(PagesBy::Either) => Some("both"),
                Some(PagesBy::Name) | None => None,
            };
            let lines = [(RESULT_KINDS, by.map(|_| "pages-and-blocks")), (MATCH_SCOPE, scope)];
            lines.map(|(name, value)| (PropertyName::of(name), value.map(str::to_owned))).into()
        }
    }
}

/// The line in which it stands.
fn expression_key(name: Option<&PropertyName>) -> PropertyName {
    name.map_or_else(|| "tine.filter".into(), |name| PropertyName::of(&format!("tine.formula.{}", name.as_page())))
}

/// Why a column can't have this name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoSuchColumn {
    /// The block that shows the table says something of a column or a formula of this name already.
    IsNamed,
    /// A formula or the filter uses it, and can't say the new name.
    NotInFormula,
}

/// The lines of ours and of Logseq's that say something else once this column is called otherwise, or is gone (`None`): of each
/// only the name in its parts, and all else as it is written, also what nobody here can read.
pub fn with_other_column(
    block: &Block,
    kind: Kind,
    old: &Field,
    new: Option<&PropertyName>,
) -> Result<Vec<(PropertyName, Option<String>)>, NoSuchColumn> {
    let mut changed = Vec::new();
    for line in &meaning(block, kind).properties {
        let (name, said) = (line.name.as_page(), line.value.trim());
        let list = name.strip_prefix("tine.").map(|of| of.trim_start_matches("block-").trim_start_matches("page-"));
        let value = match list {
            Some("filter") => in_formula(said, old, new)?,
            Some(of) if of.starts_with("formula.") => {
                if new.is_some_and(|new| PropertyName::of(&of["formula.".len()..]) == *new) {
                    return Err(NoSuchColumn::IsNamed);
                }
                in_formula(said, old, new)?
            }
            Some("sort" | "columns" | "col-aggregates" | "fields" | "table-widths" | "group-field" | "group-by") => {
                let of = list.unwrap_or_default();
                let parts = || said.split(';').map(|part| (part, name_in(of, part)));
                if new.is_some_and(|new| {
                    parts().any(|(_, (_, field))| field.as_ref().is_some_and(|f| *f == Field::Property(new.clone())))
                }) {
                    return Err(NoSuchColumn::IsNamed);
                }
                let other = |(part, (written, field)): (&str, (&str, Option<Field>))| match new {
                    _ if field.as_ref() != Some(old) => Some(part.to_owned()),
                    Some(new) => Some(part.replacen(written, &as_written(new, written), 1)),
                    None => None,
                };
                let left: Vec<String> = parts().filter_map(other).collect();
                // an empty list says that there is to be none: without the line others would say it
                let says_none = matches!(of, "sort" | "columns" | "col-aggregates");
                Some(left.join(";").trim().to_owned()).filter(|said| says_none || !said.is_empty())
            }
            None if name == "query-sort-by" => {
                let is_it = Field::of_logseq(said.trim_start_matches(':')) == *old;
                if is_it { new.map(|new| new.as_page().to_owned()) } else { continue }
            }
            None if name == "query-properties" => in_keys(said, old, new),
            _ => continue,
        };
        if value.as_deref() != Some(said) {
            changed.push((line.name.clone(), value));
        }
    }
    Ok(changed)
}

/// The name in a part of this list, as it is written there, and what it says.
fn name_in<'a>(list: &str, part: &'a str) -> (&'a str, Option<Field>) {
    let part = part.trim();
    let name = match list {
        "col-aggregates" | "table-widths" => part.rsplit_once('=').map_or(part, |(name, _)| name),
        "fields" => part.split_once('=').map_or(part, |(name, _)| name),
        "sort" => part
            .rsplit_once(char::is_whitespace)
            .filter(|(_, way)| ["asc", "desc"].iter().any(|one| way.eq_ignore_ascii_case(one)))
            .map_or(part, |(name, _)| name),
        _ => part,
    }
    .trim();
    let said = if list == "table-widths" { from_url(name) } else { name.to_owned() };
    (name, Field::named(&said))
}

/// In the way of the old name: with `prop:` before it, and with `%` for signs, if it was so.
fn as_written(new: &PropertyName, old: &str) -> String {
    let field = Field::Property(new.clone());
    let has_sign = |sign: &str| old.trim_start().starts_with(sign);
    if has_sign("prop%3A") || has_sign("prop%3a") {
        format!("prop%3A{}", percented(new.as_page()))
    } else if has_sign("prop:") {
        field.whole_name()
    } else {
        field.name()
    }
}

/// A name in `tine.table-widths`.
pub(crate) fn percented(name: &str) -> String {
    let one = |byte: u8| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(byte).to_string(),
        _ => format!("%{byte:02X}"),
    };
    name.bytes().map(one).collect()
}

/// A formula that only loses its column stays as it is.
fn in_formula(said: &str, old: &Field, new: Option<&PropertyName>) -> Result<Option<String>, NoSuchColumn> {
    let (Field::Property(old), Some(new)) = (old, new) else { return Ok(Some(said.to_owned())) };
    let other = formula::renamed(said, formula::Named::Column, old.as_page(), new.as_page());
    other.map(Some).ok_or(NoSuchColumn::NotInFormula)
}

/// `[:block :owner]`; what stands between the keys stays.
fn in_keys(said: &str, old: &Field, new: Option<&PropertyName>) -> Option<String> {
    let mut left = String::new();
    for part in said.split_inclusive(|c: char| c.is_whitespace() || c == ']') {
        let word = part.trim_matches(|c: char| c.is_whitespace() || "[]".contains(c));
        let is_it = word.starts_with([':', '"']) && Field::of_logseq(word.trim_matches([':', '"'])) == *old;
        let other = new.map_or(String::new(), |new| {
            Field::Property(new.clone()).as_logseq().unwrap_or_else(|| format!("\"{}\"", new.as_page()))
        });
        left.push_str(&if is_it { part.replacen(word, &other, 1) } else { part.to_owned() });
    }
    let left = if new.is_none() { left.replace("  ", " ").replace(" ]", "]") } else { left };
    Some(left).filter(|left| !matches!(edn::read(left), Some(Edn::Row(keys)) if keys.is_empty()))
}

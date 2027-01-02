//! What a query asks for (chapter 08): one form, in whichever of its languages it was written. Who answers it (15) reads no
//! query's text, and who reads one knows nothing of the graph.
mod advanced;
mod alternatives;
mod builder;
pub use alternatives::{Alternative, alternatives};
pub use builder::{Builder, Clause, Connect, EditCondition, Predicate, Subject, TestAs};
mod names;
pub use names::rename_key;
mod reader;
mod renamed;
mod said;
mod simple;
mod tine;

use page::{
    AnswerLook, DateKind, Day, Field, GroupBy, Language, Looks, Moment, PagesBy, Priority, PropertyName, Settings,
    SortBy, State, TotalOf, View,
};
pub use renamed::{Rename, Renamed};
pub use said::said;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockInput {
    Current,
    Parent,
}

/// Read on one day with one page in view, so the same text can be another question tomorrow.
#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    /// Blocks are asked for, else pages.
    pub of_blocks: bool,
    /// `None`: nothing is asked, so nothing is found.
    pub what: Option<Condition>,
    /// The first decides, the next where that is equal.
    pub order: Vec<OrderBy>,
    /// So many of them, by chance.
    pub sample: Option<usize>,
    pub shown: Shown,
    /// What is found under another one that is found is a result of its own; else it is shown inside that.
    pub each_alone: bool,
    pub left_out: Vec<LeftOut>,
}

/// How the answer is to be shown, as the text and the block that it is written in say together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub expressions: Vec<page::Expression>,
    pub declared: Vec<Field>,
    pub view: View,
    pub group: Option<Field>,
    pub largest_first: bool,
    /// `None`: nobody has chosen any.
    pub columns: Option<Vec<Field>>,
    /// As in `AnswerLook`.
    pub fields: Vec<Field>,
    pub totals: Vec<TotalOf>,
    pub ways: bool,
    pub by_page: bool,
    /// How it would look without our own properties.
    pub plain: AnswerLook,
}

/// `All` of none is true, `Any` of none is not. It is true or not, never unknown: what isn't there fits nothing, so `Not` of it fits.
#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    All(Vec<Condition>),
    Any(Vec<Condition>),
    Not(Box<Condition>),
    Is(Fact),
    /// One of these fits. That all fit: no one doesn't.
    Some(Around, Box<Condition>),
}

/// A number that was written is one, so each is equal to itself.
impl Eq for Condition {}

/// Whom a condition asks in place of the block or the page itself. Behind each: what it is about, and what it leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Around {
    /// A block's; also of a block, like the next three.
    Children,
    Parent,
    /// All blocks it stands under; the page is none of them.
    Above,
    /// All that stand under it.
    Below,
    /// The pages a block itself links to, also those that nobody has written yet.
    PagesItLinksTo,
    /// The blocks on a page.
    Blocks,
    /// From page to page.
    LinksTo,
    LinkedFrom,
    /// These pages themselves too, and all from which one comes to them by at most so many links of one direction.
    Within(usize, Way),
    /// What a property of the block says, one after the other; then only `Fact::Value` can be asked.
    Values(PropertyName),
    ValuesOfPage(PropertyName),
}

/// How the pages that are sought are linked with those that are named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Those are linked from the named ones.
    Out,
    /// They link to the named ones.
    In,
    Both,
}

/// What is true of a block or a page, or is not. Names of pages lead there by any spelling.
#[derive(Clone, Debug, PartialEq)]
pub enum Fact {
    /// Compare a result or its direct parent with an input of an advanced query.
    Block(BlockInput, BlockInput),
    /// Links to this page or one under it, stands under a block that does, or on the page.
    Links(String),
    /// It stands directly under the block in which this is asked.
    UnderIt,
    /// It does itself.
    LinksItself(String),
    /// By `#x`, or in its `tags`; under this name only.
    Tag(String),
    /// Its text as it stands in the file, each letter as it is.
    Holds(String),
    Text(Compared),
    /// Words as in the search (chapter 07).
    Words(String),
    /// All blocks of its page, taken together, have them.
    PageHolds(String),
    Expression(String),
    State(Vec<State>),
    Priority(Vec<Priority>),
    /// It has the property.
    Has(PropertyName),
    Says(PropertyName, Compared),
    /// It has this date, between these two or on one of them.
    Dated(DateKind, Day, Day),
    /// This property says a time since the first and before the second, as far as there are such.
    Since(PropertyName, Option<Moment>, Option<Moment>),

    /// What follows is true of a page, and of a block if it is of its page.
    Name(Compared),
    /// The name directly above it: `Shed` of `Shed/Tools`.
    NameAbove(Compared),
    /// `Shed/Tools/Saw` stands under `Shed` too.
    Under(String),
    PageHas(PropertyName),
    PageSays(PropertyName, Compared),
    /// One of these is among the page's `tags`.
    Tagged(Vec<String>),
    /// It is a tag of some page.
    IsTag,
    /// It is a day between these two, or one of them.
    IsDay(Day, Day),

    /// Its name and its other names, taken together, have these words, as in the search.
    NameHolds(String),

    /// Of one value of a property, within `Around::Values`.
    Value(Compared),
}

/// Something that is said, and what it is to be. Of several values one has to fit.
#[derive(Clone, Debug, PartialEq)]
pub enum Compared {
    /// The same name, number or text, whatever the case.
    Is(String),
    /// `%` stands for anything, whatever the case.
    Like(String),
    Less(Worth),
    AtMost(Worth),
    More(Worth),
    AtLeast(Worth),
}

/// Only what is of the same kind can be less or more.
#[derive(Clone, Debug, PartialEq)]
pub enum Worth {
    Number(f64),
    Day(Day),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fallback {
    Priority(String),
    Date(i64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderBy {
    pub fallback: Option<Fallback>,
    pub what: Key,
    pub ascending: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Formula(PropertyName),
    /// A is more than B.
    Priority,
    Page,
    Date(DateKind),
    /// The earlier of its two.
    Due,
    Property(PropertyName),
    /// Its text as it stands in the file.
    Text,
    /// Its words, without state, priority and dates.
    Title,
    /// As a task goes on: from TODO to DONE.
    State,
    /// By the first of them.
    Tags,
}

impl Key {
    /// `None`: Tine can't sort by it yet.
    pub fn of(field: &Field) -> Option<Self> {
        Some(match field {
            Field::Title => Key::Title,
            Field::State => Key::State,
            Field::Priority => Key::Priority,
            Field::Scheduled => Key::Date(DateKind::Scheduled),
            Field::Deadline => Key::Date(DateKind::Deadline),
            Field::Due => Key::Due,
            Field::Tags => Key::Tags,
            Field::Page => Key::Page,
            Field::Property(name) => Key::Property(name.clone()),
            Field::Formula(name) => Key::Formula(name.clone()),
        })
    }
    /// `None`: no column shows it.
    pub fn field(&self) -> Option<Field> {
        Some(match self {
            Key::Title => Field::Title,
            Key::State => Field::State,
            Key::Priority => Field::Priority,
            Key::Date(DateKind::Scheduled) => Field::Scheduled,
            Key::Date(DateKind::Deadline) => Field::Deadline,
            Key::Due => Field::Due,
            Key::Tags => Field::Tags,
            Key::Page => Field::Page,
            Key::Property(name) => Field::Property(name.clone()),
            Key::Formula(name) => Field::Formula(name.clone()),
            Key::Text => return None,
        })
    }
}

/// A part that is not run while the others are; it is marked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LeftOut {
    pub part: String,
    pub why: WhyLeftOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum WhyLeftOut {
    /// Logseq does not run it either.
    AsInLogseq,
    /// `off(…)`: whoever wrote it wants it so.
    SwitchedOff,
    /// `(task)`: nothing is chosen, so it asks for nothing.
    AsksNothing,
    /// Only how the answer is shown would be otherwise.
    NotBuilt,
    /// Whoever asks here gets a plain list, in which each result stands once: the command line.
    InGroups,
}

/// The whole query is not run, for this part of it: never half an answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct NotRun {
    pub part: String,
    pub why: WhyNotRun,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum WhyNotRun {
    /// No condition has this name.
    NotKnown,
    /// It is not what can stand there.
    DoesNotFit,
    /// A bracket or a quote is not closed, or something is missing.
    NotWhole,
    TooDeep,
    /// Tine will run it, but does not yet.
    NotBuilt,
}

/// Which of the two answers of a query that has two is meant (07: pages and blocks, each apart).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Half {
    Pages,
    Blocks,
}

/// Where and when it is asked.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    pub now: Moment,
    /// The page in view; else the home page, else today.
    pub here: Option<&'a str>,
    pub settings: &'a Settings,
}

/// For each of so many conditions the whole graph may be looked at.
const MOST_WALKS: usize = 20;

/// Is this single value of a property the name of a page, `[[Name]]` or `#name`?
pub fn is_reference(value: &str) -> bool {
    reader::name_at(value) == Some(value.len())
}

impl Query {
    /// What stands in `{{query …}}`, `{{tine-query …}}` or `#+BEGIN_QUERY`.
    /// `looks`: what the block says in which it stands. `half`: only the pages that fit, or only the blocks, whichever the text asks for.
    pub fn read(
        text: &str,
        language: Language,
        looks: &Looks,
        half: Option<Half>,
        asked: Asked,
    ) -> Result<Self, NotRun> {
        Self::reading(text, language, looks, half, asked, None)
    }

    fn reading(
        text: &str,
        language: Language,
        looks: &Looks,
        half: Option<Half>,
        asked: Asked,
        rows: Option<&mut Builder>,
    ) -> Result<Self, NotRun> {
        let not_run = |why| Err(NotRun { part: reader::excerpt(text.trim()), why });
        let mut query = match language {
            Language::Logseq => simple::read(text, asked, rows)?,
            Language::Tine => tine::read(text, asked, rows)?,
            Language::Under => Query::under(),
        };
        match half {
            Some(Half::Pages) => query.becomes_of_pages(looks.pages_too.unwrap_or(PagesBy::Name)),
            Some(Half::Blocks) => query.of_blocks = true, // what is true of a page is true of its blocks
            None => {}
        }
        if let Some(options) = language.options(text) {
            let said = AnswerLook::in_options(&text[options..]);
            query.shown.plain = said.or(std::mem::take(&mut query.shown.plain));
        }
        query.looks(looks);
        let of = if query.of_blocks { Of::Block } else { Of::Page };
        if query.what.as_ref().is_some_and(|what| !what.fits(of)) {
            return not_run(WhyNotRun::DoesNotFit); // the readers name the part, so none comes here
        }
        if query.what.as_ref().map_or(0, Condition::walks) > MOST_WALKS {
            return not_run(WhyNotRun::TooDeep);
        }
        Ok(query)
    }
}

impl Default for Shown {
    fn default() -> Self {
        Shown {
            expressions: vec![],
            declared: vec![],
            view: View::List,
            group: None,
            largest_first: false,
            columns: None,
            fields: vec![],
            totals: vec![],
            ways: true,
            by_page: true,
            plain: AnswerLook::default(),
        }
    }
}

impl Query {
    fn under() -> Self {
        let what = Some(Condition::Is(Fact::UnderIt));
        Query {
            of_blocks: true,
            what,
            order: vec![],
            sample: None,
            shown: Shown::default(),
            each_alone: false,
            left_out: vec![],
        }
    }
    /// Asked for is what stands under the block in which it is asked, and nothing else.
    pub fn is_under(&self) -> bool {
        self.what == Some(Condition::Is(Fact::UnderIt))
    }

    /// Its words are sought in the name of a page or in all its blocks together; what else is asked of a block, one of the
    /// page's has to fit.
    fn becomes_of_pages(&mut self, by: PagesBy) {
        if !std::mem::take(&mut self.of_blocks) {
            return;
        }
        self.what = self.what.take().map(|what| match by {
            PagesBy::Either => Condition::Any(vec![what.clone().of_pages(PagesBy::Name), what.of_pages(PagesBy::Text)]),
            by => what.of_pages(by),
        });
    }

    /// The words that are sought in texts, to be marked there; one of them is enough. Empty: none are.
    pub fn words(&self) -> String {
        let mut all = Vec::new();
        self.what.iter().for_each(|what| what.words(&mut all));
        all.join(" OR ")
    }

    /// The block's own word goes before that of the query's text (08).
    fn looks(&mut self, looks: &Looks) {
        let ours = if self.of_blocks { &looks.blocks } else { &looks.pages };
        let mut plain = looks.logseq.clone();
        plain.sort = None;
        plain = plain.or(std::mem::take(&mut self.shown.plain));
        let view = ours.view.or(plain.view).unwrap_or(View::List);
        if view == View::Table {
            plain.sort = looks.logseq.sort.clone().or(plain.sort);
        }
        // what the text itself is sorted by may be more than a field
        let by_text: Option<Vec<SortBy>> = {
            let said = |by: &OrderBy| Some(SortBy { field: by.what.field()?, descending: !by.ascending });
            self.order.iter().map(said).collect()
        };
        plain.sort = plain.sort.or(by_text.filter(|all| !all.is_empty()));
        plain.sample = self.sample;
        let mut left_out = Vec::new();
        let sort = ours.sort.as_ref().or(looks.logseq.sort.as_ref().filter(|_| view == View::Table));
        if let Some(sort) = sort {
            let one =
                |by: &SortBy| Some(OrderBy { fallback: None, what: Key::of(&by.field)?, ascending: !by.descending });
            self.order = sort.iter().filter_map(one).collect();
        }
        if let Some(n) = ours.sample {
            self.sample = Some(n).filter(|n| *n > 0);
        }
        let said = ours.clone().or(plain.clone());
        let group = said.group.and_then(|group| if let GroupBy::Field(field) = group { Some(field) } else { None });
        self.shown = Shown {
            view,
            expressions: looks.expressions.clone(),
            declared: looks.declared.clone(),
            group,
            largest_first: said.largest_first.unwrap_or(false),
            columns: said.columns,
            fields: said.fields.unwrap_or_default(),
            totals: said.totals.unwrap_or_default(),
            ways: said.ways.unwrap_or(true),
            by_page: said.by_page.unwrap_or(true),
            plain,
        };
        if view == View::Board {
            left_out.push(LeftOut { part: "board".into(), why: WhyLeftOut::NotBuilt });
        }
        self.left_out.extend(left_out);
    }
}

/// Of what something can be true.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Of {
    Block,
    Page,
    Value,
}

impl Fact {
    fn is_of(&self) -> Of {
        use Fact::{IsDay, IsTag, Name, NameAbove, NameHolds, PageHas, PageSays, Tagged, Under, Value};
        match self {
            Value(_) => Of::Value,
            Name(_) | NameAbove(_) | NameHolds(_) | Under(_) | PageHas(_) | PageSays(..) | Tagged(_) | IsTag
            | IsDay(..) => Of::Page,
            _ => Of::Block,
        }
    }
    pub fn is_of_page(&self) -> bool {
        self.is_of() == Of::Page
    }
}

impl Around {
    /// Of what it is, and to what it leads.
    fn ends(&self) -> (Of, Of) {
        match self {
            Around::Children | Around::Parent | Around::Above | Around::Below => (Of::Block, Of::Block),
            Around::PagesItLinksTo => (Of::Block, Of::Page),
            Around::Blocks => (Of::Page, Of::Block),
            Around::LinksTo | Around::LinkedFrom | Around::Within(..) => (Of::Page, Of::Page),
            Around::Values(_) => (Of::Block, Of::Value),
            Around::ValuesOfPage(_) => (Of::Page, Of::Value),
        }
    }
}

impl Condition {
    fn of_pages(self, by: PagesBy) -> Self {
        let all = |these: Vec<Condition>| these.into_iter().map(|this| this.of_pages(by)).collect();
        let on_page = |this| Condition::Some(Around::Blocks, Box::new(this));
        match self {
            Condition::All(these) => Condition::All(all(these)),
            Condition::Any(these) => Condition::Any(all(these)),
            Condition::Not(this) => Condition::Not(Box::new(this.of_pages(by))),
            Condition::Is(Fact::Words(typed)) if by == PagesBy::Name => Condition::Is(Fact::NameHolds(typed)),
            Condition::Is(Fact::Words(typed)) => on_page(Condition::Is(Fact::PageHolds(typed))),
            this if this.fits(Of::Page) => this,
            this => on_page(this),
        }
    }

    fn words<'a>(&'a self, take: &mut Vec<&'a str>) {
        match self {
            Condition::All(these) | Condition::Any(these) => these.iter().for_each(|this| this.words(take)),
            Condition::Is(Fact::Words(typed)) => take.push(typed),
            Condition::Is(_) | Condition::Not(_) | Condition::Some(..) => {}
        }
    }

    /// Can each part be asked where it stands? What is true of a page can be asked of its blocks.
    fn fits(&self, of: Of) -> bool {
        let is_asked_of = |this: Of| this == of || (this, of) == (Of::Page, Of::Block);
        match self {
            Condition::All(these) | Condition::Any(these) => these.iter().all(|this| this.fits(of)),
            Condition::Not(this) => this.fits(of),
            Condition::Is(fact) => is_asked_of(fact.is_of()),
            Condition::Some(around, this) => is_asked_of(around.ends().0) && this.fits(around.ends().1),
        }
    }

    /// How many lead to other pages.
    fn walks(&self) -> usize {
        match self {
            Condition::All(these) | Condition::Any(these) => these.iter().map(Condition::walks).sum(),
            Condition::Not(this) => this.walks(),
            Condition::Is(_) => 0,
            Condition::Some(around, this) => {
                let ends = around.ends();
                usize::from(ends.0 != ends.1 && ends.1 != Of::Value || ends == (Of::Page, Of::Page)) + this.walks()
            }
        }
    }
}

/// `<% current page %>`: the page in view, else the home page, else today.
fn current_page(asked: Asked) -> String {
    let here = asked.here.map(str::to_owned).or_else(|| asked.settings.home.clone());
    here.unwrap_or_else(|| asked.now.day.name(asked.settings))
}

/// `today`, `-7d`, `+1y`, `[[Jan 31st, 2026]]`; also `now`, hours `h` and minutes `n`, counted from the start of today.
fn boundary(word: &str, asked: Asked) -> Option<Moment> {
    let today = asked.now.day;
    let at = |day: Day| Moment { day, hour: 0, minute: 0, second: 0 };
    match word.to_lowercase().as_str() {
        "now" => return Some(Moment { second: 0, ..asked.now }),
        "today" => return Some(at(today)),
        "yesterday" => return Some(at(today.plus(-1))),
        "tomorrow" => return Some(at(today.plus(1))),
        _ => {}
    }
    Day::named(word, &asked.settings.day_title).map(at).or_else(|| later(word, today))
}

/// `-7d`, `2w`: so much later than the start of this day.
fn later(word: &str, day: Day) -> Option<Moment> {
    let (number, unit) = word.split_at_checked(word.len().checked_sub(1)?)?;
    let digits = number.strip_prefix(['+', '-']).unwrap_or(number);
    let n = number.parse::<i64>().ok().filter(|_| digits.len() <= 5 && digits.bytes().all(|b| b.is_ascii_digit()))?;
    let minutes = match unit {
        "h" => n * 60,
        "n" => n,
        _ => 0,
    };
    let day = match unit {
        "d" => day.plus(n),
        "w" => day.plus(7 * n),
        "m" => day.months_later(n)?,
        "y" => day.months_later(12 * n)?,
        "h" | "n" => day.plus(minutes.div_euclid(24 * 60)),
        _ => return None,
    };
    let minutes = minutes.rem_euclid(24 * 60);
    Some(Moment { day, hour: (minutes / 60) as u8, minute: (minutes % 60) as u8, second: 0 })
}

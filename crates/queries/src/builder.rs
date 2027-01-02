//! The conditions of a query as rows: each knows where it stands in the text, so that a change of one leaves all other letters
//! alone (chapter 08, "Building it without typing"). Both readers make them while they read.
use crate::reader::name_in;
use crate::tine::FIELDS;
use crate::{Asked, Compared, Condition, Fact, NotRun, Of, Query, boundary, is_reference};
use page::{AnswerLook, DateKind, Language, Looks, Priority, PropertyName, State, number};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::ops::Range;
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Subject {
    Content,
    Task,
    Priority,
    Scheduled,
    Deadline,
    Created,
    Modified,
    Name,
    Day,
    Journal,
    Namespace,
    UsedAsTag,
    Ref,
    DirectRef,
    Tag,
    PageTag,
    Property(PropertyName),
    PageProperty(PropertyName),
    /// One value of a property, within `any(prop('k'), …)`; no row says it.
    #[serde(skip)]
    #[ts(skip)]
    Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TestAs {
    Equal,
    Different,
    Less,
    AtMost,
    More,
    AtLeast,
    Between,
    Like,
    Matches,
    Regexp,
    Set,
    Missing,
    Contains,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Predicate {
    pub field: Subject,
    pub op: TestAs,
    pub value: String,
    pub to: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Connect {
    All,
    Any,
    NotAll,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum EditCondition {
    Put(usize, Predicate),
    Add(Option<usize>, Predicate),
    Delete(usize),
    Toggle(usize),
    Group(usize, Connect),
    Ungroup(usize),
    Move(usize, usize),
    Blocks(bool),
    Swap(usize, usize),
}

/// A condition, or several that are joined.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Clause {
    pub id: usize,
    pub at: Range<usize>,
    pub join: Option<Connect>,
    pub children: Vec<Clause>,
    /// `None`: no row can say it, so it is shown as `words` and edited as text.
    pub line: Option<Predicate>,
    /// Within `off(…)`.
    pub off: Option<Range<usize>>,
    /// It asks for something.
    pub active: bool,
    /// It can't be asked as it is written, so the query is not run. It stays as it is, and so do all others.
    pub wrong: Option<NotRun>,
    pub words: String,
    #[serde(skip)]
    #[ts(skip)]
    condition: Option<Condition>,
    /// The words that join; in the simple language the one before all.
    #[serde(skip)]
    #[ts(skip)]
    pub(super) between: Vec<Range<usize>>,
    /// In Tine's language of a `not`: from it to the end of what it negates, without the brackets that stand round both.
    #[serde(skip)]
    #[ts(skip)]
    pub(super) negated: Option<Range<usize>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Builder {
    /// Only its text can be edited.
    pub opaque: bool,
    pub blocks: bool,
    /// All in one, or none.
    pub nodes: Vec<Clause>,
    /// What can be chosen for a task: those that are open, any, and each.
    pub tasks: Vec<String>,
    /// By the `id` of each condition: how many it finds alone, and how many are found without it.
    pub counts: Option<Vec<(usize, usize)>>,
    #[serde(skip)]
    #[ts(skip)]
    pub(super) size: usize,
    /// `@block`
    #[serde(skip)]
    #[ts(skip)]
    pub(super) anchor: Range<usize>,
    /// The `and` behind it.
    #[serde(skip)]
    #[ts(skip)]
    pub(super) first: Option<Range<usize>>,
}

fn prefix(blocks: bool) -> &'static str {
    if blocks { "@block" } else { "@page" }
}

/// What a condition says when it stands alone.
fn says(text: &str, language: Language, blocks: bool, asked: Asked) -> Option<Condition> {
    let whole = if language == Language::Tine { format!("{} and {text}", prefix(blocks)) } else { text.to_owned() };
    Query::read(&whole, language, &Looks::default(), None, asked).ok()?.what
}

impl Builder {
    pub fn read(text: &str, language: Language, asked: Asked) -> Result<(Self, Query), NotRun> {
        let (mut rows, query) = Self::parse(text, language, asked)?;
        let blank =
            rows.nodes.is_empty() && query.what.is_none() && (text.is_empty() || language.options(text) == Some(0));
        rows.blocks = query.of_blocks || blank;
        let words =
            |fits: fn(&State) -> bool| State::ALL.iter().filter(|s| fits(s)).map(|s| s.word()).collect::<Vec<_>>();
        rows.tasks = vec![words(|s| s.is_open()).join(" "), words(|_| true).join(" ")];
        rows.tasks.extend(words(|_| true).into_iter().map(str::to_owned));
        rows.opaque |= rows.nodes.is_empty() && !blank && rows.anchor.is_empty();
        if rows.opaque {
            rows.nodes.clear();
        }
        let blocks = rows.blocks;
        rows.nodes.iter_mut().for_each(|row| row.fill(text, language, blocks, asked));
        Ok((rows, query))
    }

    fn parse(text: &str, language: Language, asked: Asked) -> Result<(Self, Query), NotRun> {
        let mut rows = Self::default();
        let query = Query::reading(text, language, &Looks::default(), None, asked, Some(&mut rows))?;
        Ok((rows, query))
    }

    pub(super) fn push(
        &mut self,
        start: usize,
        at: Range<usize>,
        join: Option<Connect>,
        line: Option<Predicate>,
        found: Option<&Condition>,
    ) -> &mut Clause {
        let children = self.nodes.split_off(start);
        self.size += 1;
        self.nodes.push(Clause {
            id: self.size,
            at,
            join,
            children,
            line,
            off: None,
            active: found.is_some(),
            wrong: None,
            words: String::new(),
            condition: found.cloned(),
            between: vec![],
            negated: None,
        });
        self.nodes.last_mut().expect("it was just put there")
    }

    /// Of each condition that asks for something: itself, and the whole question without it.
    pub fn apart(&self) -> Vec<(usize, Condition, Option<Condition>)> {
        let mut found = Vec::new();
        if let Some(root) = self.nodes.first() {
            root.each(&mut |row| found.extend(row.condition.clone().map(|own| (row.id, own, root.without(row.id)))));
        }
        found
    }
}

impl Predicate {
    pub(super) fn new(field: Subject, op: TestAs, value: &str) -> Self {
        Self { field, op, value: value.to_owned(), to: String::new() }
    }
    pub(super) fn link(c: &Condition) -> Option<Self> {
        use Subject::*;
        let Condition::Is(fact) = c else { return None };
        let (field, value) = match fact {
            Fact::Links(s) => (Ref, s),
            Fact::LinksItself(s) => (DirectRef, s),
            Fact::Tag(s) => (Tag, s),
            Fact::Tagged(v) if v.len() == 1 => (PageTag, &v[0]),
            _ => return None,
        };
        Some(Self::new(field, TestAs::Equal, value))
    }
    pub(super) fn simple(c: &Condition) -> Option<Self> {
        use Subject::*;
        use TestAs::*;
        let Condition::Is(fact) = c else { return None };
        let (field, op, value) = match fact {
            Fact::Has(k) => (Property(k.clone()), Set, ""),
            Fact::PageHas(k) => (PageProperty(k.clone()), Set, ""),
            Fact::Says(k, Compared::Is(v)) => (Property(k.clone()), Equal, v.as_str()),
            Fact::PageSays(k, Compared::Is(v)) => (PageProperty(k.clone()), Equal, v.as_str()),
            Fact::Holds(v) => (Content, Contains, v.as_str()),
            Fact::Name(Compared::Is(v)) => (Name, Equal, v.as_str()),
            Fact::NameAbove(Compared::Is(v)) => (Namespace, Equal, v.as_str()),
            Fact::Words(v) => (Content, Matches, v.as_str()),
            Fact::Expression(v) => (Content, Regexp, v.as_str()),
            Fact::IsTag => (UsedAsTag, Equal, "true"),
            Fact::IsDay(page::Day::MIN, page::Day::MAX) => (Journal, Equal, "true"),
            Fact::Dated(DateKind::Scheduled, page::Day::MIN, page::Day::MAX) => (Scheduled, Set, ""),
            Fact::Dated(DateKind::Deadline, page::Day::MIN, page::Day::MAX) => (Deadline, Set, ""),
            _ => return Self::link(c),
        };
        Some(Self::new(field, op, value))
    }

    fn text(&self, language: Language, blocks: bool, asked: Asked) -> Option<String> {
        let line = self.plain();
        if language == Language::Logseq { line.simple_text(blocks, asked) } else { line.tine_text(blocks) }
    }

    /// `#home` and `[[home]]` name what `home` names.
    fn plain(&self) -> Cow<'_, Self> {
        let own = |value: &str| is_reference(value.trim()).then(|| name_in(value.trim()));
        let is_text = matches!(self.field, Subject::Content | Subject::Task | Subject::Priority);
        match own(&self.value).filter(|_| !is_text) {
            Some(value) => Cow::Owned(Self { value, to: own(&self.to).unwrap_or(self.to.clone()), ..self.clone() }),
            None => Cow::Borrowed(self),
        }
    }

    /// Several states or priorities, if all are known; else what is written, as one.
    fn words(&self) -> Vec<String> {
        let is_known = |word: &String| match self.field {
            Subject::Task => State::of_word(word).is_some(),
            _ => Priority::of_word(word).is_some(),
        };
        let parts = self.value.split(|c: char| c == ',' || c.is_whitespace()).filter(|word| !word.is_empty());
        let words: Vec<_> = parts.map(str::to_uppercase).collect();
        if !words.is_empty() && words.iter().all(is_known) { words } else { vec![self.value.clone()] }
    }

    /// In words that Logseq reads, and reads the same (its `query_dsl.cljs`). `None`: it has none for this.
    fn simple_text(&self, blocks: bool, asked: Asked) -> Option<String> {
        use Subject::*;
        use TestAs::*;
        // it looks for names between quotes, too, and for `#` between any two of them
        let quote = |v: &str| {
            let is_read = !(v.contains("[[") || v.contains('"') && v.contains('#'));
            is_read.then(|| format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\"")))
        };
        let day = |v: &str| {
            let day = page::Day::read(v, "yyyy-MM-dd").or_else(|| page::Day::named(v, &asked.settings.day_title));
            match day {
                Some(day) => Some(format!("[[{}]]", day.name(asked.settings))),
                None if boundary(v, asked).is_some() => Some(v.to_owned()),
                None => quote(v),
            }
        };
        let v = &self.value;
        Some(match (&self.field, self.op) {
            (Task | Priority, Equal) => {
                let is_word = |word: &String| !word.is_empty() && word.chars().all(char::is_alphanumeric);
                let words = self.words().into_iter().map(|w| if is_word(&w) { Some(w) } else { quote(&w) });
                let head = if self.field == Task { "task" } else { "priority" };
                format!("({head} {})", words.collect::<Option<Vec<_>>>()?.join(" "))
            }
            (Property(k) | PageProperty(k), Equal | Set) => {
                let head = if matches!(self.field, Property(_)) { "property" } else { "page-property" };
                let key = quote(k.as_page())?;
                if self.op == Set { format!("({head} {key})") } else { format!("({head} {key} {})", quote(v)?) }
            }
            (Content, Contains) => quote(v)?,
            (Name, Equal) if blocks => format!("(page {})", quote(v)?),
            (Namespace, Equal) => format!("(namespace {})", quote(v)?),
            (Ref, Equal)
                if !v.trim().is_empty() && !v.contains(['"', '\\']) && !v.contains("[[") && !v.contains("]]") =>
            {
                format!("[[{v}]]")
            }
            (PageTag, Equal) => format!("(page-tags {})", quote(v)?),
            (Day, Equal) if blocks => format!("(between {} {})", day(v)?, day(v)?),
            (Day, Between) if blocks => format!("(between {} {})", day(v)?, day(&self.to)?),
            _ => return None,
        })
    }

    fn tine_text(&self, blocks: bool) -> Option<String> {
        use Subject::*;
        use TestAs::*;
        let is_property = matches!(self.field, Property(_) | PageProperty(_));
        let date = is_property || matches!(self.field, Day | Scheduled | Deadline | Created | Modified);
        let value = |v: &str| {
            let is_bare = date && matches!(v, "today" | "tomorrow" | "yesterday")
                || is_property && number(v).is_some()
                || matches!(self.field, Journal | UsedAsTag) && matches!(v, "true" | "false");
            if is_bare { v.to_owned() } else { quoted(v) }
        };
        let v = value(&self.value);
        let field = match &self.field {
            Property(k) => format!("prop({})", quoted(k.as_page())),
            PageProperty(k) => format!("page_prop({})", quoted(k.as_page())),
            Ref => return Some(format!("ref({v})")),
            DirectRef => return Some(format!("direct_ref({v})")),
            Tag => return Some(format!("tag({v})")),
            PageTag => return Some(format!("page_tag({v})")),
            field => {
                let (name, _, of) = FIELDS.iter().find(|(_, this, _)| this == field)?;
                format!("{}{name}", if blocks && *of == Of::Page { "page." } else { "" })
            }
        };
        if matches!(self.field, Task | Priority) && matches!(self.op, Equal | Different) {
            let words = self.words();
            if words.len() > 1 {
                let sign = if self.op == Equal { "in" } else { "not in" };
                let all: Vec<_> = words.iter().map(|word| quoted(word)).collect();
                return Some(format!("{field} {sign} ({})", all.join(", ")));
            }
        }
        let op = match self.op {
            Equal => "=",
            Different => "!=",
            Less => "<",
            AtMost => "<=",
            More => ">",
            AtLeast => ">=",
            Like => "like",
            Matches => "match",
            Regexp => "regexp",
            Set => return Some(format!("{field} is not null")),
            Missing => return Some(format!("{field} is null")),
            Between => return Some(format!("{field} between {v} and {}", value(&self.to))),
            Contains => return None,
        };
        Some(format!("{field} {op} {v}"))
    }
}

/// In Tine's language a quote in a text is written twice.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// The page in view, in both languages.
const HERE: &str = "<% current page %>";

/// Is what was written in Tine's language the same as what stood there?
fn is_same(old: &Condition, new: &Condition) -> bool {
    use Condition::{Any, Is};
    fn same<T: PartialEq>(a: &[T], b: &[T]) -> bool {
        a.iter().all(|one| b.contains(one)) && b.iter().all(|one| a.contains(one))
    }
    match (old, new) {
        (Is(Fact::State(a)), Is(Fact::State(b))) => same(a, b),
        (Is(Fact::Priority(a)), Is(Fact::Priority(b))) => same(a, b),
        (Is(Fact::Tagged(names)), Any(these)) => {
            names.iter().map(|name| Is(Fact::Tagged(vec![name.clone()]))).eq(these.iter().cloned())
        }
        (Is(Fact::Holds(text)), Is(Fact::Expression(said))) => literally(text) == *said,
        _ => old == new,
    }
}

/// The expression that finds this text and nothing else.
fn literally(text: &str) -> String {
    let sign = |c: char| if r"\.+*?()|[]{}^$".contains(c) { Some('\\') } else { None };
    text.chars().flat_map(|c| sign(c).into_iter().chain([c])).collect()
}

/// A change on the way into Tine's language: of which condition, and what becomes of it. `Err`: this part has no words there.
type Said = Result<String, String>;
type Change<'a> = (usize, &'a dyn Fn(Said) -> Said);

impl Clause {
    /// The places in the text as it was before something was put in. False: one lies within what was put in.
    pub(super) fn moves(&mut self, before: &impl Fn(usize) -> Option<usize>) -> bool {
        let mut own = std::iter::once(&mut self.at).chain(&mut self.between);
        own.all(|part| before(part.start).zip(before(part.end)).map(|(from, to)| *part = from..to).is_some())
            && self.children.iter_mut().all(|child| child.moves(before))
    }

    fn each<'a>(&'a self, take: &mut impl FnMut(&'a Self)) {
        take(self);
        self.children.iter().for_each(|child| child.each(take));
    }

    /// A row is only what says the same when it is written anew.
    fn fill(&mut self, text: &str, language: Language, blocks: bool, asked: Asked) {
        self.children.iter_mut().for_each(|child| child.fill(text, language, blocks, asked));
        let raw = &text[self.at.clone()];
        if self.join.is_some() {
            return;
        }
        let is_said = |line: &Predicate| {
            let written = || says(&line.text(language, blocks, asked)?, language, blocks, asked);
            !raw.contains("<%") && !raw.contains('\n') && (self.condition.is_none() || written() == self.condition)
        };
        self.line = self.line.take().filter(is_said);
        if self.line.is_none() {
            self.words = raw.to_owned();
        }
    }

    /// In Tine's language `a and b` can stand without brackets, and so can what follows a `not`.
    fn is_in_brackets(&self) -> bool {
        let end = self.negated.as_ref().unwrap_or(&self.at).end;
        self.children.last().is_some_and(|last| last.at.end < end)
    }

    /// As it can stand anywhere, whatever joins it with its neighbours there.
    fn said<'a>(&self, text: &'a str, language: Language) -> Cow<'a, str> {
        let own = &text[self.at.clone()];
        let is_loose = matches!(self.join, Some(Connect::All | Connect::Any)) && !self.is_in_brackets();
        if language == Language::Tine && is_loose { format!("({own})").into() } else { own.into() }
    }

    fn without(&self, id: usize) -> Option<Condition> {
        if self.id == id {
            return None;
        }
        let Some(join) = self.join else { return self.condition.clone() };
        let mut these: Vec<_> = self.children.iter().filter_map(|child| child.without(id)).collect();
        let one = match (these.len(), join) {
            (0 | 1, _) => these.pop()?,
            (_, Connect::Any) => Condition::Any(these),
            _ => Condition::All(these),
        };
        Some(if join == Connect::NotAll { Condition::Not(Box::new(one)) } else { one })
    }

    fn locate(&self, id: usize) -> Option<(&Self, Option<(&Self, usize)>)> {
        if self.id == id {
            return Some((self, None));
        }
        let i = self.children.partition_point(|c| c.id < id);
        let child = self.children.get(i)?;
        if child.id == id { Some((child, Some((self, i)))) } else { child.locate(id) }
    }

    /// Of a condition in the simple language: as it stands, if Tine's reads the same there, else in its words.
    fn leaf_in_tine(&self, raw: &str, blocks: bool, asked: Asked) -> Said {
        let no = || raw.to_owned();
        if self.wrong.is_some() {
            return self.line.as_ref().and_then(|line| line.tine_text(blocks)).ok_or_else(no);
        }
        // the page in view stays what it is, whichever it is now
        let (alone, asks) =
            Builder::parse(raw, Language::Logseq, Asked { here: Some(HERE), ..asked }).map_err(|_| no())?;
        let (Some(own), Some(found)) = (&self.condition, &asks.what) else {
            // `(sort-by …)` asks for nothing, but does something
            return if asks.shown.plain == AnswerLook::default() { Ok(format!("off({raw})")) } else { Err(no()) };
        };
        let is_off = !blocks && !own.fits(Of::Page);
        let of_blocks = blocks || is_off;
        let mut ways = vec![raw.to_owned()];
        let line = alone.nodes.into_iter().next().and_then(|row| row.line).or_else(|| Predicate::simple(found));
        if let Some(line) = line {
            ways.extend(line.tine_text(of_blocks));
            // Logseq takes the days in either order
            ways.extend(Predicate { value: line.to.clone(), to: line.value.clone(), ..line }.tine_text(of_blocks));
        }
        match found {
            Condition::Is(Fact::Tagged(names)) => {
                let each: Vec<_> = names.iter().map(|name| format!("page_tag({})", quoted(name))).collect();
                ways.push(format!("({})", each.join(" or ")));
            }
            Condition::Is(Fact::Holds(text)) => ways.push(format!("content regexp {}", quoted(&literally(text)))),
            _ => {}
        }
        let signs = |text: &str| text.matches("<%").count();
        let stands = |way: &String| {
            signs(way) == signs(raw)
                && says(way, Language::Tine, of_blocks, asked).is_some_and(|new| is_same(own, &new))
        };
        let way = ways.into_iter().find(stands).ok_or_else(no)?;
        Ok(if is_off { format!("off({way})") } else { way })
    }

    fn in_tine(&self, text: &str, blocks: bool, asked: Asked, change: Option<Change>) -> Said {
        let raw = &text[self.at.clone()];
        let said = || match self.join {
            None => self.leaf_in_tine(raw, blocks, asked),
            Some(_) if self.children.is_empty() => Ok(format!("off({raw})")),
            Some(join) => {
                let each = self.children.iter().map(|child| child.in_tine(text, blocks, asked, change));
                let each = each.collect::<Result<Vec<_>, _>>()?;
                Ok(wrapped(&each.join(&format!(" {} ", word(join))), Language::Tine, join))
            }
        };
        match change {
            Some((id, how)) if id == self.id => how(said()),
            _ => said(),
        }
    }

    /// `@block` becomes `@page`, or the other way. What can't be asked there is switched off.
    fn switch(&self, text: &str, blocks: bool, changes: &mut Vec<(Range<usize>, String)>) {
        use Subject::*;
        if self.join.is_some() {
            self.children.iter().for_each(|child| child.switch(text, blocks, changes));
        } else if self.active {
            let old = &text[self.at.clone()];
            changes.push((
                self.at.clone(),
                match self.line.as_ref().map(|line| &line.field) {
                    Some(PageTag | PageProperty(_)) => return,
                    Some(Name | Day | Namespace | Journal | UsedAsTag) if blocks => format!("page.{old}"),
                    Some(Name | Day | Namespace | Journal | UsedAsTag) => {
                        old.get("page.".len()..).unwrap_or(old).to_owned()
                    }
                    _ => format!("off({old})"),
                },
            ));
        }
    }
}

fn word(join: Connect) -> &'static str {
    if join == Connect::Any { "or" } else { "and" }
}

fn wrapped(text: &str, language: Language, join: Connect) -> String {
    match (language, join) {
        (Language::Logseq, Connect::NotAll) => format!("(not {text})"),
        (Language::Logseq, _) => format!("({} {text})", word(join)),
        // a table of what is under a block has no text
        (Language::Tine | Language::Under, Connect::NotAll) => format!("not ({text})"),
        (Language::Tine | Language::Under, _) => format!("({text})"),
    }
}

/// The text `from` which it begins, with other words at these places in it.
fn with_words(text: &str, from: usize, places: &[Range<usize>], word: &str) -> String {
    let mut new = text.to_owned();
    places.iter().rev().for_each(|place| new.replace_range(place.start - from..place.end - from, word));
    new
}

impl Builder {
    /// The text with this change, and in which language it is then: Logseq's as long as that has words for it. `Err`: it can't be
    /// made, for this part of the text if one is named.
    pub fn edit(
        &self,
        text: &str,
        language: Language,
        edit: &EditCondition,
        asked: Asked,
    ) -> Result<(Language, String), String> {
        use EditCondition::*;
        let no = String::new;
        if self.opaque {
            return Err(no());
        }
        let (language, new) = match self.changed(text, language, edit, asked) {
            Some(changes) => self.of_same(with(text, changes), language, asked)?,
            None if language == Language::Logseq && matches!(edit, Put(..) | Add(..) | Toggle(_) | Blocks(_)) => {
                (Language::Tine, self.in_tine(text, edit, asked)?)
            }
            None => return Err(no()),
        };
        // a value may be a mistake, and is kept and named; but all has to stay in rows
        if Self::parse(&new, language, asked).is_ok() { Ok((language, new)) } else { Err(no()) }
    }

    /// In the simple language the conditions say what is found: where only those about pages are left, blocks are found no more.
    /// Tine's has a word for that.
    fn of_same(&self, new: String, language: Language, asked: Asked) -> Result<(Language, String), String> {
        if language == Language::Logseq
            && self.blocks
            && let Ok((rows, _)) = Self::read(&new, language, asked)
            && !rows.blocks
        {
            return Ok((Language::Tine, rows.in_tine(&new, &EditCondition::Blocks(true), asked)?));
        }
        Ok((language, new))
    }

    /// All of a text in the simple language, for a change that this has no words for.
    fn in_tine(&self, text: &str, edit: &EditCondition, asked: Asked) -> Said {
        use EditCondition::*;
        let blocks = if let Blocks(blocks) = edit { *blocks } else { self.blocks };
        let line = match edit {
            Put(_, line) | Add(_, line) => line.text(Language::Tine, blocks, asked).ok_or_else(String::new)?,
            _ => String::new(),
        };
        let id = match edit {
            Put(id, _) | Add(Some(id), _) | Toggle(id) => Some(*id),
            _ => None,
        };
        let join = match id {
            Some(id) => self.nodes.first().and_then(|root| root.locate(id)).ok_or_else(String::new)?.0.join,
            None => None,
        };
        let how = |old: Said| match (edit, join) {
            (Put(..), _) => Ok(line.clone()),
            (Toggle(_), _) => Ok(format!("off({})", old?)),
            (_, Some(join)) => {
                old.map(|old| format!("{} {} {line})", old.strip_suffix(')').unwrap_or(&old), word(join)))
            }
            (_, None) => Ok(format!("({} and {line})", old?)),
        };
        let mut new = prefix(blocks).to_owned();
        if let Some(root) = self.nodes.first() {
            let body = root.in_tine(text, blocks, asked, id.map(|id| (id, &how as &dyn Fn(_) -> _)))?;
            // the conditions of the outermost `and` need no brackets
            let bare = (root.join == Some(Connect::All) && id != Some(root.id)).then(|| body.get(1..body.len() - 1));
            new += " and ";
            new += bare.flatten().filter(|_| !root.children.is_empty()).unwrap_or(&body);
        }
        if let Add(None, _) = edit {
            new += " and ";
            new += &line;
        }
        let tail = &text[self.nodes.first().map_or(0, |root| root.at.end)..];
        Ok(new + if self.nodes.is_empty() && !tail.is_empty() { " " } else { "" } + tail)
    }

    /// What is written at which places. `None`: it can't be said in this language, or makes no sense.
    fn changed(
        &self,
        text: &str,
        language: Language,
        edit: &EditCondition,
        asked: Asked,
    ) -> Option<Vec<(Range<usize>, String)>> {
        use EditCondition::*;
        let simple = language == Language::Logseq;
        let root = self.nodes.first();
        let find = |id: &usize| root?.locate(*id);
        let said = |row: &Clause| &text[row.at.clone()];
        let remove = |id: &usize| {
            let (mut node, mut parent) = find(id)?;
            while !simple
                && let Some((p, _)) = parent
                && p.children.len() == 1
            {
                (node, parent) = find(&p.id)?;
            }
            let sign = match parent {
                _ if simple => None,
                Some((p, i)) => p.between.get(i.saturating_sub(1)),
                None => self.first.as_ref(),
            };
            Some(std::iter::once(&node.at).chain(sign).map(|part| (part.clone(), String::new())).collect::<Vec<_>>())
        };
        Some(match edit {
            Put(id, line) => vec![(find(id)?.0.at.clone(), line.text(language, self.blocks, asked)?)],
            Add(Some(id), line) => {
                let (node, new) = (find(id)?.0, line.text(language, self.blocks, asked)?);
                let (from, to) = (node.at.start, node.at.end);
                match (node.join, node.children.first()) {
                    (Some(_), _) if simple => vec![(to - 1..to - 1, format!(" {new}"))],
                    (Some(Connect::NotAll), Some(only)) if !node.is_in_brackets() => {
                        let (from, to) = (only.at.start, only.at.end);
                        vec![(from..from, "(".into()), (to..to, format!(" and {new})"))]
                    }
                    (Some(join), Some(_)) => {
                        let end = node.children.last()?.at.end;
                        vec![(end..end, format!(" {} {new}", word(join)))]
                    }
                    _ if simple => vec![(from..to, format!("(and {} {new})", said(node)))],
                    _ => vec![(from..to, format!("({} and {new})", said(node)))],
                }
            }
            Add(None, line) => {
                let new = line.text(language, self.blocks, asked)?;
                match root {
                    None if simple => vec![(0..0, if text.is_empty() { new } else { new + " " })],
                    None => vec![(self.anchor.end..self.anchor.end, format!(" and {new}"))],
                    Some(root) if simple && root.join != Some(Connect::All) => {
                        vec![(root.at.clone(), format!("(and {} {new})", said(root)))]
                    }
                    Some(root) if simple => vec![(root.at.end - 1..root.at.end - 1, format!(" {new}"))],
                    Some(root) if root.join == Some(Connect::Any) => {
                        vec![(root.at.clone(), format!("({}) and {new}", said(root)))]
                    }
                    Some(root) => vec![(root.at.end..root.at.end, format!(" and {new}"))],
                }
            }
            Delete(id) => remove(id)?,
            Toggle(_) if simple => return None,
            Toggle(id) => {
                let node = find(id)?.0;
                let new = match &node.off {
                    None => format!("off({})", said(node)),
                    Some(own) => {
                        let whole = format!("{} and {}", prefix(self.blocks), &text[own.clone()]);
                        let inside = Self::parse(&whole, language, asked)
                            .ok()
                            .and_then(|(rows, _)| rows.nodes.into_iter().next());
                        // what can't be read stays as it is
                        inside.map_or(text[own.clone()].to_owned(), |row| row.said(&whole, language).into_owned())
                    }
                };
                vec![(node.at.clone(), new)]
            }
            Group(id, join) => {
                let node = find(id)?.0;
                let is_not = *join == Connect::NotAll;
                match node.join {
                    None => vec![(node.at.clone(), wrapped(said(node), language, *join))],
                    Some(_) if simple => {
                        vec![(node.between.first()?.clone(), if is_not { "not" } else { word(*join) }.to_owned())]
                    }
                    Some(before) => {
                        let (from, to) = (node.at.start, node.at.end);
                        let has_brackets = node.children.last().is_some_and(|last| last.at.end < to);
                        let (open, close) = if has_brackets { ("", "") } else { ("(", ")") };
                        let words = node.between.iter().map(|sign| (sign.clone(), word(*join).to_owned()));
                        let round = |not: &str| vec![(from..from, format!("{not}{open}")), (to..to, close.to_owned())];
                        let mut changes = match (before, is_not) {
                            (Connect::NotAll, true) => vec![],
                            (Connect::NotAll, false) => {
                                let not = node.negated.as_ref()?.start;
                                [round(""), vec![(not..not + "not".len(), String::new())]].concat()
                            }
                            (_, true) => round("not "),
                            (_, false) => round(""),
                        };
                        changes.extend(words);
                        changes
                    }
                }
            }
            Ungroup(id) => {
                let (node, parent) = find(id)?;
                let (first, last) = (node.children.first()?, node.children.last()?);
                let inside = &text[first.at.start..last.at.end];
                let new = match parent {
                    // nothing holds them together then
                    None if first.id != last.id => return None,
                    Some((p, _)) if !simple => {
                        let join = p.join.unwrap_or(Connect::All);
                        let new = with_words(inside, first.at.start, &node.between, word(join));
                        if join == Connect::NotAll && !p.is_in_brackets() { format!("({new})") } else { new }
                    }
                    _ => inside.to_owned(),
                };
                vec![(node.at.clone(), new)]
            }
            Move(id, to) if find(to)?.0.join.is_some() => {
                let (node, group) = (find(id)?.0, find(to)?.0);
                let mut changes = remove(id)?;
                let at = group.children.last()?.at.end;
                let is_within = changes.iter().any(|(part, _)| part.start < at && at <= part.end);
                if is_within || !simple && group.join == Some(Connect::NotAll) && !group.is_in_brackets() {
                    return None;
                }
                let sign = if simple { String::new() } else { format!("{} ", word(group.join?)) };
                changes.push((at..at, format!(" {sign}{}", node.said(text, language))));
                changes
            }
            Swap(id, to) | Move(id, to) => {
                let (node, other) = (find(id)?.0, find(to)?.0);
                if node.at.start < other.at.end && other.at.start < node.at.end {
                    return None;
                }
                let placed = |row: &Clause| row.said(text, language).into_owned();
                vec![(node.at.clone(), placed(other)), (other.at.clone(), placed(node))]
            }
            Blocks(_) if simple => return None,
            Blocks(blocks) => {
                let mut changes = vec![(self.anchor.clone(), prefix(*blocks).to_owned())];
                root.into_iter().for_each(|root| root.switch(text, *blocks, &mut changes));
                changes
            }
        })
    }
}

/// None of the places lies in another.
fn with(text: &str, mut changes: Vec<(Range<usize>, String)>) -> String {
    changes.sort_by_key(|(part, _)| part.start);
    let mut new = text.to_owned();
    changes.into_iter().rev().for_each(|(part, words)| new.replace_range(part, &words));
    new
}

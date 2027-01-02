//! Logseq's simple language: `(and [[Garden]] (task TODO))`. As its `query_dsl.cljs` reads it, but where that passes over what it
//! does not know, the query is refused.
use super::names::{self, Behind};
use super::reader::{Form, Part, Reader, excerpt};
use super::{Asked, Compared, Condition, Fact, Key, LeftOut, NotRun, OrderBy, Query, Shown, WhyLeftOut, WhyNotRun};
use super::{Builder, Connect, Predicate, Subject, TestAs, advanced};
use super::{boundary, current_page};
use page::edn;
use page::{DateKind, Day, Field, GroupBy, How, Link, Moment, Priority, PropertyName, State, Total, TotalOf, View};
use std::ops::Range;

type Read<T> = Result<T, NotRun>;

pub(super) fn read(text: &str, asked: Asked, rows: Option<&mut Builder>) -> Read<Query> {
    let mut places = Vec::new();
    let expanded = resolved(text, asked, rows.is_some().then_some(&mut places))?;
    let text = expanded.as_str();
    let mut query = Query {
        of_blocks: false,
        what: None,
        order: vec![],
        sample: None,
        shown: Shown::default(),
        each_alone: false,
        left_out: vec![],
    };
    let mut text = text.trim_start();
    let mut map = "";
    if text.starts_with('{') {
        map = text;
        text = in_map(map, &mut query, asked)?.trim_start();
    }
    // a vector that is no name is the advanced language
    if text.starts_with('[') && !text.starts_with("[[") {
        let found = advanced::read(text, map, asked)?;
        (query.of_blocks, query.what) = (found.of_blocks, found.what);
        return Ok(query);
    }
    // what `:result-transform` says goes before every `sort-by`
    let transformed = std::mem::take(&mut query.order);
    let mut reader = Reader { text, at: 0 };
    let mut simple =
        Simple { text, asked, query, names: vec![], for_names: false, rows: rows.filter(|_| map.is_empty()) };
    if let Some(part) = reader.part()? {
        simple.query.what = simple.condition(&part)?;
    }
    simple.behind(reader)?;
    if let Some(rows) = simple.rows {
        // back to the places in the text as it is written
        let before = |i: usize| {
            let at = i + expanded.len() - text.len();
            let n = places.partition_point(|(part, _)| part.end <= at);
            let is_within = places.get(n).is_some_and(|(part, _)| part.start < at);
            (!is_within).then(|| places[..n].last().map_or(at, |(part, behind)| behind + at - part.end))
        };
        rows.opaque = !rows.nodes.iter_mut().all(|row| row.moves(&before));
    }
    simple.query.order.reverse(); // in Logseq the last one counts
    simple.query.order.splice(0..0, transformed);
    Ok(simple.query)
}

/// The words of the text that are names. `None`: it is not of this language, or a bracket is not closed.
pub(super) fn names(text: &str, asked: Asked) -> Option<Vec<Link>> {
    let text = &without_places(text);
    let mut query = Query {
        of_blocks: false,
        what: None,
        order: vec![],
        sample: None,
        shown: Shown::default(),
        each_alone: false,
        left_out: vec![],
    };
    let is_map = text.trim_start().starts_with('{');
    let said = if is_map { in_map(text, &mut query, asked).ok()?.trim_start() } else { text.trim_start() };
    if said.starts_with('[') && !said.starts_with("[[") {
        return None;
    }
    let begin = if said.is_empty() { 0 } else { said.as_ptr() as usize - text.as_ptr() as usize };
    let part = Reader { text: said, at: 0 }.part().ok()?;
    let mut simple = Simple { text: said, asked, query, names: vec![], for_names: true, rows: None };
    part.iter().for_each(|part| drop(simple.condition(part)));
    let moved = |link: Link| Link { at: begin + link.at.start..begin + link.at.end, ..link };
    Some(simple.names.into_iter().map(moved).collect())
}

/// `<% today %>` as a name that says nothing, as long as it was.
fn without_places(text: &str) -> String {
    let (mut whole, mut rest) = (String::new(), text);
    while let Some((before, (inside, after))) =
        rest.split_once("<%").and_then(|(before, behind)| Some((before, behind.split_once("%>")?)))
    {
        whole.extend([before, "[[", &" ".repeat(inside.len()), "]]"]);
        rest = after;
    }
    whole + rest
}

/// `{:title "Open" :query (task TODO)}`: the query in it, as it is written there.
fn in_map<'a>(map: &'a str, query: &mut Query, asked: Asked) -> Read<&'a str> {
    let refused = |why| Err(NotRun { part: excerpt(map), why });
    if advanced::too_deep(map) {
        return refused(WhyNotRun::TooDeep);
    }
    if !edn::is_whole(map) {
        return refused(WhyNotRun::NotWhole);
    }
    if let Some(program) = edn::value(map, "result-transform") {
        let named = program
            .strip_prefix(':')
            .and_then(|key| asked.settings.query_transforms.as_deref().and_then(|map| edn::value(map, key)));
        query.order = advanced::order(named.unwrap_or(program)).map_err(|mut reason| {
            reason.part = excerpt(program);
            reason
        })?;
    }
    query.each_alone = edn::value(map, "remove-block-children?") == Some("false");
    if let Some(view) = edn::value(map, "view") {
        query.left_out.push(LeftOut { part: excerpt(&format!(":view {view}")), why: WhyLeftOut::NotBuilt });
    }
    let inner = edn::value(map, "query").unwrap_or_default();
    // a map of `:find` and `:where`, or a map in a map
    if inner.starts_with('{') {
        return Err(NotRun { part: excerpt(inner), why: WhyNotRun::DoesNotFit });
    }
    Ok(inner)
}

/// `<% today %>`, `<% current page %>` are put in before anything is read, also between quotes.
fn resolved(text: &str, asked: Asked, mut places: Option<&mut Vec<(Range<usize>, usize)>>) -> Read<String> {
    let (mut whole, mut rest) = (String::new(), text);
    let day = |n: i64| Some(asked.now.day.plus(n).name(asked.settings));
    while let Some((before, (inside, after))) =
        rest.split_once("<%").and_then(|(before, behind)| Some((before, behind.split_once("%>")?)))
    {
        whole.push_str(before);
        let name = match inside.trim().to_lowercase().as_str() {
            "" => None,
            "today" => day(0),
            "yesterday" => day(-1),
            "tomorrow" => day(1),
            "current page" => Some(current_page(asked)),
            _ => return Err(NotRun { part: format!("<%{inside}%>"), why: WhyNotRun::NotKnown }),
        };
        let is_linked = before.ends_with("[[") && after.starts_with("]]");
        let from = whole.len();
        whole.extend(name.map(|name| if is_linked { name } else { format!("[[{name}]]") }));
        rest = after;
        if let Some(p) = &mut places {
            p.push((from..whole.len(), text.len() - rest.len()));
        }
    }
    Ok(whole + rest)
}

struct Simple<'a, 'b> {
    rows: Option<&'b mut Builder>,
    text: &'a str,
    asked: Asked<'a>,
    query: Query,
    names: Vec<Link>,
    /// Only the names are wanted; what can't be run is passed over.
    for_names: bool,
}

impl Simple<'_, '_> {
    /// `None`: it asks for nothing.
    fn condition(&mut self, part: &Part) -> Read<Option<Condition>> {
        let start = self.rows.as_ref().map_or(0, |r| r.nodes.len());
        let mut read = self.read(part);
        // among rows it is one that is marked, and the others stay
        let wrong = read.as_ref().err().filter(|_| self.rows.is_some()).cloned();
        if wrong.is_some() {
            read = Ok(None);
        }
        if self.rows.is_some()
            && let Ok(found) = &read
        {
            let (join, line) = self.as_row(part, found.as_ref());
            if let Some(rows) = &mut self.rows {
                let row = rows.push(start, part.at.clone(), join.as_ref().map(|(join, _)| *join), line, found.as_ref());
                row.wrong = wrong;
                row.between.extend(join.map(|(_, sign)| sign));
            }
        }
        if self.for_names { Ok(read.unwrap_or(None)) } else { read }
    }

    /// The word that joins, and where it stands; or what a row says of this one. What can't be asked can be said all the same.
    fn as_row(&self, part: &Part, found: Option<&Condition>) -> (Option<(Connect, Range<usize>)>, Option<Predicate>) {
        let own = found.and_then(Predicate::simple);
        let Form::List(all) = &part.form else {
            let is_empty = matches!(&part.form, Form::Text(text) if text.is_empty());
            return (None, own.or_else(|| is_empty.then(|| Predicate::new(Subject::Content, TestAs::Contains, ""))));
        };
        let Some(Part { form: Form::Word(head), at }) = all.first() else { return (None, own) };
        let words = |parts: &[Part]| parts.iter().map(|part| self.word(part).unwrap_or_default()).collect::<Vec<_>>();
        let listed = |field| Some(Predicate::new(field, TestAs::Equal, &words(chosen_of(&all[1..])).join(" ")));
        let line = match (head.to_lowercase().as_str(), &all[1..]) {
            ("and", _) => return (Some((Connect::All, at.clone())), None),
            ("or", _) => return (Some((Connect::Any, at.clone())), None),
            ("not", _) => return (Some((Connect::NotAll, at.clone())), None),
            ("task" | "todo", _) => listed(Subject::Task),
            ("priority", _) => listed(Subject::Priority),
            ("between", ends @ [_, _]) => match words(ends).as_slice() {
                [from, to] if from == to => Some(Predicate::new(Subject::Day, TestAs::Equal, from)),
                [from, to] => Some(Predicate { to: to.clone(), ..Predicate::new(Subject::Day, TestAs::Between, from) }),
                _ => None,
            },
            _ => own,
        };
        (None, line)
    }

    /// What is written there is a name.
    fn is_name(&mut self, part: &Part, how: How) {
        let (Ok(name), written) = (self.word(part), &self.text[part.at.clone()]) else { return };
        let (signs, behind) = match part.form {
            Form::Name(_) if written.starts_with("#[[") => (3, 2),
            Form::Name(_) if written.starts_with('#') => (1, 0),
            Form::Name(_) => (2, 2),
            Form::Text(_) => (1, 1),
            _ => (usize::from(written.starts_with(':')), 0),
        };
        let at = part.at.start + signs..part.at.end - behind;
        self.names.push(Link { name: name.trim().to_owned(), how, at });
    }

    fn read(&mut self, part: &Part) -> Read<Option<Condition>> {
        self.is_name_by_its_sign(part);
        let fact = match &part.form {
            Form::Name(name) if name.is_empty() => return self.asks_nothing(part),
            Form::Name(name) => Fact::Links(name.clone()),
            Form::Text(text) | Form::Word(text) if text.is_empty() => return Ok(None),
            Form::Text(text) | Form::Word(text) => Fact::Holds(text.clone()),
            Form::Choice(_) => return self.refuse(part, WhyNotRun::DoesNotFit),
            Form::List(all) => return self.named(part, all),
        };
        self.is(fact)
    }

    /// `#name`
    fn is_name_by_its_sign(&mut self, part: &Part) {
        if matches!(part.form, Form::Name(_)) {
            self.is_name(part, How::Query);
        }
    }

    /// `(name argument …)`
    fn named(&mut self, whole: &Part, all: &[Part]) -> Read<Option<Condition>> {
        let Some((head, args)) = all.split_first() else { return self.asks_nothing(whole) };
        let Form::Word(name) = &head.form else { return self.refuse(whole, WhyNotRun::DoesNotFit) };
        let name = name.to_lowercase();
        if !["and", "or", "not"].contains(&name.as_str()) {
            // even if it asks for nothing, it says what is asked for
            self.query.of_blocks |= OF_BLOCKS.contains(&name.as_str());
        }
        self.names_behind(&name, args);
        match name.as_str() {
            "and" | "or" | "not" => {
                let mut these = Vec::new();
                for part in args {
                    these.extend(self.condition(part)?);
                }
                let one = if these.len() < 2 { these.pop() } else { None };
                Ok(match (name.as_str(), one) {
                    ("not", None) if !these.is_empty() => Some(Condition::Not(Box::new(Condition::All(these)))),
                    ("not", one) => one.map(|this| Condition::Not(Box::new(this))),
                    (_, None) if these.is_empty() => None,
                    (_, Some(one)) => Some(one),
                    ("and", None) => Some(Condition::All(these)),
                    (_, None) => Some(Condition::Any(these)),
                })
            }
            "task" | "todo" => {
                let states = self.choice(args, |word| State::of_word(&word.to_uppercase()))?;
                self.chosen(whole, states, Fact::State)
            }
            "priority" => {
                let these = self.choice(args, |word| Priority::of(&format!("[#{}]", word.to_uppercase())))?;
                self.chosen(whole, these, Fact::Priority)
            }
            "page-tags" | "tags" => {
                let names = self.choice(args, |name| Some(name.to_owned()).filter(|n| !n.is_empty()))?;
                self.chosen(whole, names, Fact::Tagged)
            }
            "property" | "page-property" => {
                let (key, value) = match args {
                    [key] => (key, None),
                    [key, value] => (key, Some(Compared::Is(self.word(value)?))),
                    _ => return self.wrong_number(whole, args),
                };
                let key = self.key(key)?;
                self.is(match (name.as_str(), value) {
                    ("property", None) => Fact::Has(key),
                    ("property", Some(value)) => Fact::Says(key, value),
                    (_, None) => Fact::PageHas(key),
                    (_, Some(value)) => Fact::PageSays(key, value),
                })
            }
            "page-ref" | "tag" | "page" | "namespace" | "search" | "content-regex" => {
                let [arg] = args else { return self.wrong_number(whole, args) };
                let said = if let Form::Name(name) = &arg.form { name.clone() } else { self.word(arg)? };
                if said.trim().is_empty() {
                    return self.asks_nothing(whole);
                }
                self.is(match name.as_str() {
                    "page-ref" | "tag" => Fact::Links(said),
                    "page" => Fact::Name(Compared::Is(said)),
                    "namespace" => Fact::NameAbove(Compared::Is(said)),
                    "search" => Fact::Words(said),
                    _ => Fact::Expression(said),
                })
            }
            "all-page-tags" => self.alone(whole, args, Fact::IsTag),
            "journal" => self.alone(whole, args, Fact::IsDay(Day::MIN, Day::MAX)),
            "scheduled" => self.alone(whole, args, Fact::Dated(DateKind::Scheduled, Day::MIN, Day::MAX)),
            "deadline" => self.alone(whole, args, Fact::Dated(DateKind::Deadline, Day::MIN, Day::MAX)),
            "between" => self.between(whole, args),
            "sort-by" => {
                let (key, ascending) = match args {
                    [] => return self.asks_nothing(whole),
                    [key] => (key, false),
                    [key, way] => (key, self.way(way)?),
                    _ => return self.wrong_number(whole, args),
                };
                let what = sort_key(self.key(key)?);
                self.query.order.push(OrderBy { what, ascending, fallback: None });
                Ok(None)
            }
            "sample" => {
                let [n] = args else {
                    return if args.is_empty() { self.asks_nothing(whole) } else { self.wrong_number(whole, args) };
                };
                let Ok(n) = self.word(n)?.parse() else { return self.refuse(n, WhyNotRun::DoesNotFit) };
                self.query.sample = Some(n);
                Ok(None)
            }
            "group-by" => {
                let [field] = args else {
                    return if args.is_empty() { self.asks_nothing(whole) } else { self.wrong_number(whole, args) };
                };
                let field = self.field(field)?;
                self.query.shown.plain.group = Some(GroupBy::Field(field));
                Ok(None)
            }
            "aggregate" => {
                let (how, field) = match args {
                    [] => return self.asks_nothing(whole),
                    [how] => (how, None),
                    [how, field] => (how, Some(self.field(field)?)),
                    _ => return self.wrong_number(whole, args),
                };
                let word = self.word(how)?.to_lowercase();
                let of = match (field, word.as_str()) {
                    (None, "count") => TotalOf::Count,
                    (None, _) => return self.refuse(how, WhyNotRun::NotWhole),
                    (Some(field), _) => {
                        let Some(total) = Total::named(&word) else { return self.refuse(how, WhyNotRun::NotKnown) };
                        TotalOf::Field(field, total)
                    }
                };
                self.query.shown.plain.totals.get_or_insert_default().push(of);
                Ok(None)
            }
            _ if self.for_names => {
                args.iter().for_each(|part| drop(self.condition(part)));
                Ok(None)
            }
            _ => self.refuse(head, WhyNotRun::NotKnown),
        }
    }

    /// The arguments that are names, whether or not the rest can be read.
    fn names_behind(&mut self, head: &str, args: &[Part]) {
        let Some(behind) = names::behind(head) else { return };
        let all = match (behind, args) {
            (Behind::Pages, _) if head.ends_with("tags") => chosen_of(args),
            (Behind::Pages, [_]) => args,
            (Behind::Pages, _) => &[],
            _ => &args[..args.len().min(1)],
        };
        let uses = |simple: &Self, part: &Part| behind.uses(&simple.word(part).ok()?);
        for part in all {
            if let Some(how) = uses(self, part) {
                self.is_name(part, how);
            }
        }
        if let (Behind::Property, [key, values @ ..]) = (behind, args)
            && let Ok(key) = self.key(key)
            && let Some(how) = names::values_of(&key, &self.asked.settings.properties)
        {
            values.iter().for_each(|name| self.is_name(name, how));
        }
    }

    fn between(&mut self, whole: &Part, args: &[Part]) -> Read<Option<Condition>> {
        let (field, from, to) = match args {
            [from, to] => (PropertyName::of("journal"), from, to),
            [field, from, to] => (self.key(field)?, from, to),
            _ => return self.wrong_number(whole, args),
        };
        if DateKind::of(&field).is_some() {
            return self.leave_out(whole, WhyLeftOut::AsInLogseq);
        }
        let (from, to) = (self.boundary(from)?, self.boundary(to)?);
        let (from, to) = (from.min(to), from.max(to));
        let is_day = Fact::IsDay(from.day, to.day);
        let dates = [DateKind::Scheduled, DateKind::Deadline].map(|kind| Fact::Dated(kind, from.day, to.day));
        self.is(match field.as_page() {
            "journal" => is_day,
            "any" => {
                let all = std::iter::once(is_day).chain(dates).map(Condition::Is).collect();
                return Ok(Some(Condition::Any(all)));
            }
            "created-at" | "last-modified-at" => Fact::Since(field, Some(from), Some(to)),
            _ => return self.refuse(&args[0], WhyNotRun::NotKnown),
        })
    }

    fn boundary(&self, part: &Part) -> Read<Moment> {
        let word = self.word(part)?;
        boundary(&word, self.asked).ok_or_else(|| self.refused(part, WhyNotRun::DoesNotFit))
    }

    /// What stands behind the first condition: Logseq passes over it.
    fn behind(&mut self, mut reader: Reader) -> Read<()> {
        reader.skip();
        let from = reader.at;
        let rest = reader.rest().trim_end();
        let is_table = |word: &str| word.is_empty() || word == "table";
        // how it is to look: `{:title "Books"}`, `table`
        let (words, options) = rest.split_at(rest.find('{').unwrap_or(rest.len()));
        if !options.is_empty() && !edn::is_whole(options) {
            return Err(NotRun { part: excerpt(options), why: WhyNotRun::NotWhole });
        }
        if words.trim() == "table" {
            self.query.shown.plain.view = Some(View::Table);
        }
        if !is_table(words.trim()) {
            let part = excerpt(self.text[from..from + words.len()].trim_end());
            self.query.left_out.push(LeftOut { part, why: WhyLeftOut::AsInLogseq });
        }
        Ok(())
    }

    fn is(&mut self, fact: Fact) -> Read<Option<Condition>> {
        self.query.of_blocks |= !fact.is_of_page();
        Ok(Some(Condition::Is(fact)))
    }

    fn alone(&mut self, whole: &Part, args: &[Part], fact: Fact) -> Read<Option<Condition>> {
        if args.is_empty() { self.is(fact) } else { self.wrong_number(whole, args) }
    }

    fn chosen<T>(&mut self, whole: &Part, these: Vec<T>, fact: fn(Vec<T>) -> Fact) -> Read<Option<Condition>> {
        if these.is_empty() { self.asks_nothing(whole) } else { self.is(fact(these)) }
    }

    /// `TODO DOING`, or `[TODO DOING]`.
    fn choice<T>(&self, args: &[Part], read: impl Fn(&str) -> Option<T>) -> Read<Vec<T>> {
        let one = |part: &Part| read(&self.word(part)?).ok_or_else(|| self.refused(part, WhyNotRun::NotKnown));
        chosen_of(args).iter().map(one).collect()
    }

    /// What is written there, without the signs of a name.
    fn word(&self, part: &Part) -> Read<String> {
        match &part.form {
            Form::Name(name) => Ok(name.clone()),
            Form::Text(word) => Ok(word.clone()),
            Form::Word(word) => Ok(word.strip_prefix(':').unwrap_or(word).to_owned()),
            Form::List(_) | Form::Choice(_) => Err(self.refused(part, WhyNotRun::DoesNotFit)),
        }
    }

    /// The name of a property or a field.
    fn key(&self, part: &Part) -> Read<PropertyName> {
        let key = PropertyName::of(&self.word(part)?);
        if key.is_empty() { Err(self.refused(part, WhyNotRun::DoesNotFit)) } else { Ok(key) }
    }

    fn field(&mut self, part: &Part) -> Read<Field> {
        let field = Field::named(&self.word(part)?).ok_or_else(|| self.refused(part, WhyNotRun::DoesNotFit))?;
        if matches!(field, Field::Property(_)) {
            self.is_name(part, How::QueryKey);
        }
        Ok(field)
    }

    fn way(&self, part: &Part) -> Read<bool> {
        match self.word(part)?.to_lowercase().as_str() {
            "asc" => Ok(true),
            "desc" => Ok(false),
            _ => Err(self.refused(part, WhyNotRun::NotKnown)),
        }
    }

    fn asks_nothing(&mut self, part: &Part) -> Read<Option<Condition>> {
        self.leave_out(part, WhyLeftOut::AsksNothing)
    }

    fn leave_out(&mut self, part: &Part, why: WhyLeftOut) -> Read<Option<Condition>> {
        self.query.left_out.push(LeftOut { part: self.said(part), why });
        Ok(None)
    }

    fn wrong_number<T>(&self, whole: &Part, args: &[Part]) -> Read<T> {
        self.refuse(whole, if args.is_empty() { WhyNotRun::NotWhole } else { WhyNotRun::DoesNotFit })
    }

    fn refuse<T>(&self, part: &Part, why: WhyNotRun) -> Read<T> {
        Err(self.refused(part, why))
    }

    fn refused(&self, part: &Part, why: WhyNotRun) -> NotRun {
        NotRun { part: self.said(part), why }
    }

    fn said(&self, part: &Part) -> String {
        excerpt(&self.text[part.at.clone()])
    }
}

/// `TODO DOING`, or those in `[TODO DOING]`.
/// By what `sort-by` sorts.
pub(super) fn sort_key(key: PropertyName) -> Key {
    match key.as_page() {
        // to Logseq these two are properties like others
        "state" | "title" => Key::Property(key),
        _ => Field::named(key.as_page()).and_then(|f| Key::of(&f)).unwrap_or(Key::Property(key)),
    }
}

pub(super) fn chosen_of(args: &[Part]) -> &[Part] {
    if let [Part { form: Form::Choice(these) | Form::List(these), .. }] = args { these } else { args }
}

/// Conditions about blocks; a query with one of them finds blocks, of pages that meet the others.
const OF_BLOCKS: [&str; 12] = [
    "between",
    "content-regex",
    "deadline",
    "page",
    "page-ref",
    "priority",
    "property",
    "scheduled",
    "search",
    "tag",
    "task",
    "todo",
];

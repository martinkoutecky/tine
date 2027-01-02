//! Tine's own query text (chapter 08): `@block and task = 'TODO'`, written as SQLite writes an expression. It is read
//! into the form of `query`; whole, or the smallest part that is wrong is named and nothing of it is run.
mod fields;
mod signs;

use super::names::values_of;
use super::reader::excerpt;
use super::{Around, Asked, Compared, Condition, Fact, LeftOut, NotRun, Of, Query, Shown, Way, WhyLeftOut};
use super::{Builder, Connect, Predicate, Subject, TestAs};
use super::{WhyNotRun, current_page};
pub(crate) use fields::FIELDS;
use fields::{How, Test, Value, not};
use page::Language;
use page::edn;
use page::{How as Used, Link, PropertyName};
use signs::{DEEPEST, Kind, Signs};
use std::cmp::Ordering;

type Read<T> = Result<T, NotRun>;

/// A longer text is not looked at.
const LONGEST: usize = 10_000;
/// So far `near` goes.
const FARTHEST: usize = 20;

pub(super) fn read(text: &str, asked: Asked, rows: Option<&mut Builder>) -> Read<Query> {
    if text.len() > LONGEST {
        return Err(NotRun { part: excerpt(text), why: WhyNotRun::TooDeep });
    }
    let (said, options) = without_options(text)?;
    let mut tine = Tine { building: rows.is_some(), rows, ..Tine::new(Signs::cut(said)?, asked) };
    tine.skip_off();
    if let Some(rows) = &mut tine.rows {
        rows.anchor = tine.signs.place(tine.signs.at);
    }
    let of_blocks = tine.signs.is(0, "@block");
    if !tine.signs.take("@block") && !tine.signs.take("@page") {
        return Err(NotRun { part: excerpt(said.trim()), why: WhyNotRun::NotWhole });
    }
    let before = tine.signs.at;
    let left = tine.left_out.len();
    tine.skip_off();
    let has_and = tine.signs.take("and");
    if has_and {
        if let Some(rows) = &mut tine.rows {
            rows.first = Some(tine.signs.place(tine.signs.at - 1));
        }
    } else {
        tine.signs.at = before;
        tine.left_out.truncate(left);
    }
    let of = if of_blocks { Of::Block } else { Of::Page };
    let what = if has_and || tine.signs.ahead(0).is_some() { tine.any(of, 0)? } else { None };
    if tine.signs.ahead(0).is_some() {
        return Err(tine.wrong(tine.signs.at));
    }
    Ok(Query {
        of_blocks,
        what,
        order: vec![],
        sample: None,
        shown: Shown::default(),
        each_alone: edn::value(options, "remove-block-children?") == Some("false"),
        left_out: tine.left_out,
    })
}

/// The words of the text that are names. What can't be read is passed over: the rest may still name something.
pub(super) fn names(text: &str, asked: Asked) -> Vec<Link> {
    let said = &text[..Language::Tine.options(text).unwrap_or(text.len())];
    let signs = Signs::as_far(said).0;
    let by_sign = signs.tags();
    let mut tine = Tine { for_names: true, ..Tine::new(signs, asked) };
    while tine.signs.at < tine.signs.len() {
        let from = tine.signs.at;
        if tine.any(Of::Block, 0).is_err() || tine.signs.at == from {
            tine.signs.at = tine.signs.at.max(from + 1);
        }
    }
    tine.names.extend(by_sign.into_iter().map(|at| Link { name: said[at.clone()].to_owned(), how: Used::Query, at }));
    tine.names
}

/// What stands before the options map, and the map. Of it only this is looked at here: that it can be read, and is the last.
fn without_options(text: &str) -> Read<(&str, &str)> {
    let Some(from) = Language::Tine.options(text) else { return Ok((text, "")) };
    let (said, map) = text.split_at(from);
    if !edn::is_whole(map) {
        return Err(NotRun { part: excerpt(map), why: WhyNotRun::NotWhole });
    }
    let behind = map[map_length(map)..].trim();
    if behind.is_empty() { Ok((said, map)) } else { Err(NotRun { part: excerpt(behind), why: WhyNotRun::DoesNotFit }) }
}

fn map_length(map: &str) -> usize {
    let (mut depth, mut is_quoted, mut escaped) = (0_usize, false, false);
    for (at, c) in map.char_indices() {
        match c {
            _ if std::mem::take(&mut escaped) => {}
            '\\' => escaped = true,
            '"' => is_quoted = !is_quoted,
            '{' if !is_quoted => depth += 1,
            '}' if !is_quoted && depth <= 1 => return at + 1,
            '}' if !is_quoted => depth -= 1,
            _ => {}
        }
    }
    map.len()
}

/// Where a function begins and where its bracket opens.
#[derive(Clone, Copy)]
struct Call {
    head: usize,
    open: usize,
}

struct Tine<'a, 'b> {
    rows: Option<&'b mut Builder>,
    line: Option<Predicate>,
    /// In a condition whose words can be read: why it can't be asked all the same. Only for rows; else the query is refused.
    wrong: Option<NotRun>,
    building: bool,
    signs: Signs<'a>,
    asked: Asked<'a>,
    left_out: Vec<LeftOut>,
    names: Vec<Link>,
    /// Only the names are wanted, also those where they don't fit, or are switched off.
    for_names: bool,
    /// Those of a property that holds names, and how they are used.
    values_are_names: Option<Used>,
}

/// `None` here and below: all that stood there is switched off.
type Found = Read<Option<Condition>>;

impl<'a> Tine<'a, '_> {
    fn new(signs: Signs<'a>, asked: Asked<'a>) -> Self {
        Tine {
            signs,
            asked,
            left_out: vec![],
            names: vec![],
            for_names: false,
            values_are_names: None,
            rows: None,
            line: None,
            wrong: None,
            building: false,
        }
    }

    /// The text in quotes at `i` is a name, or what is written as one.
    fn is_name(&mut self, i: usize, how: Used) {
        let written = self.signs.written(i);
        let (name, signs, behind) = match self.signs.kind(i) {
            Some(Kind::Text(name)) => (name, 1, 1),
            Some(Kind::Name(name)) if written.starts_with("#[[") => (name, 3, 2),
            Some(Kind::Name(name)) if written.starts_with('#') => (name, 1, 0),
            Some(Kind::Name(name)) => (name, 2, 2),
            _ => return,
        };
        if !written.contains("<%") {
            let at = self.signs.place(i);
            self.names.push(Link { name: name.trim().to_owned(), how, at: at.start + signs..at.end - behind });
        }
    }

    /// Conditions with `or` between.
    fn any(&mut self, of: Of, depth: usize) -> Found {
        self.group(of, depth, Connect::Any)
    }

    fn group(&mut self, of: Of, depth: usize, join: Connect) -> Found {
        let start = self.start();
        let mut these = Vec::new();
        let mut between = Vec::new();
        let any = join == Connect::Any;
        loop {
            if any {
                these.extend(self.group(of, depth, Connect::All)?);
            } else {
                these.extend(self.one(of, depth)?);
                self.skip_off();
            }
            if !self.signs.take(if any { "or" } else { "and" }) {
                let result = joined(these, if any { Condition::Any } else { Condition::All });
                if let Some(rows) = &mut self.rows
                    && !between.is_empty()
                {
                    let at = rows.nodes[start].at.start..rows.nodes.last().unwrap().at.end;
                    rows.push(start, at, Some(join), None, result.as_ref()).between = between;
                }
                return Ok(result);
            }
            if self.rows.is_some() {
                between.push(self.signs.place(self.signs.at - 1));
            }
        }
    }

    fn start(&self) -> usize {
        self.rows.as_ref().map_or(0, |r| r.nodes.len())
    }

    fn one(&mut self, of: Of, depth: usize) -> Found {
        let before = self.signs.at;
        if self.skip_off() && self.signs.nothing_comes() {
            if let Some(rows) = &mut self.rows {
                let at = self.signs.place(before).start..self.signs.place(self.signs.at - 1).end;
                let node = rows.push(rows.nodes.len(), at, None, None, None);
                if self.signs.kind(before) != Some(&Kind::Comment)
                    && self.signs.closing(before + 1) + 1 == self.signs.at
                {
                    node.off = Some(self.signs.place(before + 1).end..self.signs.place(self.signs.at - 1).start);
                }
            }
            return Ok(None);
        }
        let i = self.signs.at;
        let start = self.start();
        let negated = self.signs.is(0, "not");
        let bracket = self.signs.ahead(0) == Some(&Kind::Open);
        let left_out = self.left_out.len();
        let saved = (!negated && !bracket).then(|| self.rows.take());
        let found = self.atom(of, depth)?;
        if let Some(saved) = saved {
            self.rows = saved;
        }
        if let Some(rows) = &mut self.rows {
            let at = self.signs.place(i).start..self.signs.place(self.signs.at - 1).end;
            if bracket {
                if rows.nodes[start].join.is_some() {
                    rows.nodes[start].at = at;
                } else {
                    rows.push(start, at, Some(Connect::All), None, found.as_ref());
                }
            } else {
                let join = negated.then_some(Connect::NotAll);
                let line = self.line.take().or_else(|| found.as_ref().and_then(Predicate::link));
                // An off(...) inside a function argument belongs to the text too.
                let line = line.filter(|_| left_out == self.left_out.len());
                let row = rows.push(start, at, join, line, found.as_ref());
                row.wrong = self.wrong.take();
                row.negated = negated.then_some(row.at.clone());
                // `not (a and b)` is one group
                if negated && row.children.len() == 1 && row.children[0].join == Some(Connect::All) {
                    let inside = row.children.remove(0);
                    (row.children, row.between) = (inside.children, inside.between);
                }
            }
        }
        Ok(found)
    }

    fn atom(&mut self, of: Of, depth: usize) -> Found {
        let i = self.signs.at;
        if self.signs.take("not") {
            let depth = self.deeper(i, depth)?;
            return Ok(self.one(of, depth)?.map(not));
        }
        match self.signs.ahead(0).cloned() {
            None | Some(Kind::Close | Kind::Comma) => Err(self.missing()),
            Some(Kind::Open) => {
                let depth = self.deeper(i, depth)?;
                self.signs.at += 1;
                let inside = self.any(of, depth)?;
                if self.signs.pass(&Kind::Close) { Ok(inside) } else { Err(self.wrong(self.signs.at)) }
            }
            Some(Kind::Name(_) | Kind::Here) => {
                self.fits(i, of == Of::Block)?;
                Ok(Some(Condition::Is(Fact::Links(self.page_named()?))))
            }
            Some(Kind::Word(word)) if self.signs.ahead(1) == Some(&Kind::Open) => {
                self.signs.at += 2;
                let found = self.call(&word, Call { head: i, open: i + 1 }, of, depth);
                if !matches!(word.as_str(), "prop" | "page_prop") {
                    self.line = None;
                }
                found
            }
            Some(Kind::Word(word)) => {
                let Some((field, needs)) = fields::named(&word) else { return Err(self.wrong(i)) };
                self.fits(i, of == needs)?;
                self.signs.at += 1;
                self.compared(&field, i)
            }
            Some(_) => Err(self.wrong(i)),
        }
    }

    /// A function; its `(` is read.
    fn call(&mut self, name: &str, call: Call, of: Of, depth: usize) -> Found {
        let fact = match name {
            "ref" | "direct_ref" | "tag" | "page_tag" => {
                self.fits(call.head, of == Of::Block || name == "page_tag" && of == Of::Page)?;
                let said = self.name_argument(call)?;
                self.close(call)?;
                match name {
                    "ref" => Fact::Links(said),
                    "direct_ref" => Fact::LinksItself(said),
                    "tag" => Fact::Tag(said),
                    _ => Fact::Tagged(vec![said]),
                }
            }
            "prop" | "page_prop" => {
                let field = self.property(name, call, of)?;
                return self.compared(&field, call.head);
            }
            "any" | "every" | "none" => return self.quantified(name, call, of, depth),
            "near" => return self.near(call, of, depth),
            "raw_hex" => return Err(self.raw_hex(call)),
            _ => return Err(self.wrong(call.head)),
        };
        Ok(Some(Condition::Is(fact)))
    }

    /// `prop('k')`, its `(` read.
    fn property(&mut self, name: &str, call: Call, of: Of) -> Read<Subject> {
        let its = if name == "prop" { Of::Block } else { Of::Page };
        self.fits(call.head, of == its || (its, of) == (Of::Page, Of::Block))?;
        let (i, key) = self.text_argument(call)?;
        self.is_name(i, Used::QueryKey);
        let key = PropertyName::of(&self.name(i, &key)?);
        self.close(call)?;
        Ok(if its == Of::Block { Subject::Property(key) } else { Subject::PageProperty(key) })
    }

    /// `any(rel, c)`, `every`, `none`.
    fn quantified(&mut self, name: &str, call: Call, of: Of, depth: usize) -> Found {
        let depth = self.deeper(call.head, depth)?;
        let i = self.argument(call)?;
        let Some(Kind::Word(relation)) = self.signs.ahead(0).cloned() else { return Err(self.wrong(i)) };
        let mut has_names = None;
        let (around, from, to) = match relation.as_str() {
            "children" => (Around::Children, Of::Block, Of::Block),
            "parent" => (Around::Parent, Of::Block, Of::Block),
            "ancestors" => (Around::Above, Of::Block, Of::Block),
            "descendants" => (Around::Below, Of::Block, Of::Block),
            "direct_refs" => (Around::PagesItLinksTo, Of::Block, Of::Page),
            "blocks" => (Around::Blocks, Of::Page, Of::Block),
            "links" => (Around::LinksTo, Of::Page, Of::Page),
            "linked_by" => (Around::LinkedFrom, Of::Page, Of::Page),
            "prop" | "page_prop" if self.signs.ahead(1) == Some(&Kind::Open) => {
                self.signs.at += 2;
                let around = match self.property(&relation, Call { head: i, open: i + 1 }, of)? {
                    Subject::Property(key) => Around::Values(key),
                    Subject::PageProperty(key) => Around::ValuesOfPage(key),
                    _ => return Err(self.wrong(i)),
                };
                if let Around::Values(key) | Around::ValuesOfPage(key) = &around {
                    has_names = values_of(key, &self.asked.settings.properties);
                }
                (around, of, Of::Value)
            }
            _ => return Err(self.wrong(i)),
        };
        self.fits(i, of == from)?;
        self.signs.at += usize::from(to != Of::Value);
        self.comma(call)?;
        let outer = std::mem::replace(&mut self.values_are_names, has_names);
        let inside = self.any(to, depth);
        self.values_are_names = outer;
        let inside = inside?;
        self.close(call)?;
        let some = |this: Condition| Condition::Some(around.clone(), Box::new(this));
        Ok(inside.map(|inside| match name {
            "any" => some(inside),
            "none" => not(some(inside)),
            _ => not(some(not(inside))),
        }))
    }

    /// `near(seed, k)`, `near(seed, k, 'out')`.
    fn near(&mut self, call: Call, of: Of, depth: usize) -> Found {
        self.fits(call.head, of == Of::Page)?;
        let depth = self.deeper(call.head, depth)?;
        let is_off = self.skip_off();
        let seed = match self.signs.ahead(0) {
            Some(Kind::Text(_) | Kind::Name(_) | Kind::Here) => {
                Some(Condition::Is(Fact::Name(Compared::Is(self.name_argument(call)?))))
            }
            Some(Kind::Open) => self.one(Of::Page, depth)?,
            Some(Kind::Comma) if is_off => None,
            _ => {
                let i = self.argument(call)?;
                return Err(self.wrong(i));
            }
        };
        self.comma(call)?;
        let i = self.argument(call)?;
        let steps = self.signs.written(i);
        let steps = steps.parse().ok().filter(|k| *k <= FARTHEST && steps.bytes().all(|b| b.is_ascii_digit()));
        let steps = steps.ok_or_else(|| self.refused(i, WhyNotRun::DoesNotFit))?;
        self.signs.at += 1;
        let mut way = Way::Both;
        if self.signs.pass(&Kind::Comma) {
            let (i, said) = self.text_argument(call)?;
            way = match said.to_lowercase().as_str() {
                "out" => Way::Out,
                "in" => Way::In,
                _ => return Err(self.refused(i, WhyNotRun::NotKnown)),
            };
        }
        self.close(call)?;
        Ok(seed.map(|seed| Condition::Some(Around::Within(steps, way), Box::new(seed))))
    }

    /// `raw_hex('<kind>', '<hex>')`: a part that the braces could not hold. It refuses the query.
    fn raw_hex(&mut self, call: Call) -> NotRun {
        match self.coded(call) {
            Ok(part) => part,
            Err(wrong) => wrong,
        }
    }

    fn coded(&mut self, call: Call) -> Read<NotRun> {
        let (kind, said) = self.text_argument(call)?;
        let why = match said.as_str() {
            "syntax" => WhyNotRun::NotWhole,
            "unknown_head" | "unknown_ident" => WhyNotRun::NotKnown,
            "not_applicable" => WhyNotRun::DoesNotFit,
            "depth" | "size" => WhyNotRun::TooDeep,
            _ => return Err(self.refused(kind, WhyNotRun::NotKnown)),
        };
        self.comma(call)?;
        let (hex, code) = self.text_argument(call)?;
        self.close(call)?;
        let part = decoded(&code).ok_or_else(|| self.refused(hex, WhyNotRun::DoesNotFit))?;
        Ok(NotRun { part: excerpt(&part), why })
    }

    /// What is said of a field, which begins at `head`.
    fn compared(&mut self, field: &Subject, head: usize) -> Found {
        let from = self.signs.at;
        // `not` stands round the whole, so what has no such field fits
        let negated =
            self.signs.is(0, "not") && ["in", "like", "between", "regexp"].iter().any(|op| self.signs.is(1, op));
        self.signs.at += usize::from(negated);
        let test = self.test()?;
        if self.building {
            use TestAs::*;
            // of a state or a priority there may be several
            let has_words = matches!(field, Subject::Task | Subject::Priority);
            let one = match &test {
                Test::In(all) if all.len() == 1 || has_words && !all.is_empty() => {
                    Some(all.iter().map(|value| value.word.as_str()).collect::<Vec<_>>().join(" "))
                }
                _ => None,
            };
            let pair = match &test {
                Test::In(_) if negated && one.is_some() => Some((Different, one.as_deref().unwrap_or_default())),
                _ if negated => None,
                Test::Null => Some((Missing, "")),
                Test::NotNull => Some((Set, "")),
                Test::Alone if matches!(field, Subject::Property(_) | Subject::PageProperty(_)) => Some((Set, "")),
                Test::Alone => Some((Equal, "true")),
                Test::In(_) if one.is_some() => Some((Equal, one.as_deref().unwrap_or_default())),
                Test::Not(v) => Some((Different, v.word.as_str())),
                Test::Order(way, same, v) => Some((
                    match (way, same) {
                        (Ordering::Less, false) => Less,
                        (Ordering::Less, true) => AtMost,
                        (_, true) => AtLeast,
                        _ => More,
                    },
                    v.word.as_str(),
                )),
                Test::Like(v) => Some((Like, v.word.as_str())),
                Test::Match(v) => Some((Matches, v.word.as_str())),
                Test::Regexp(v) => Some((Regexp, v.word.as_str())),
                Test::Between(v, _) => Some((Between, v.word.as_str())),
                _ => None,
            };
            self.line = pair.map(|(op, value)| {
                let mut line = Predicate::new(field.clone(), op, value);
                if let Test::Between(_, to) = &test {
                    line.to = to.word.clone();
                }
                line
            });
        }
        let may_be_alone =
            matches!(field, Subject::Property(_) | Subject::PageProperty(_) | Subject::Journal | Subject::UsedAsTag);
        if matches!(test, Test::Alone) && !may_be_alone {
            let is_missing = self.signs.nothing_comes();
            return Err(if is_missing { self.refused(head, WhyNotRun::NotWhole) } else { self.wrong(from) });
        }
        let is_named = match field {
            Subject::Name | Subject::Namespace => Some(Used::Query),
            Subject::Property(key) | Subject::PageProperty(key) => values_of(key, &self.asked.settings.properties),
            Subject::Value => self.values_are_names,
            _ => None,
        };
        let values = match &test {
            Test::In(values) => values.as_slice(),
            Test::Not(value) => std::slice::from_ref(value),
            _ => &[],
        };
        if let Some(how) = is_named {
            values.iter().for_each(|value| self.is_name(value.at, how));
        }
        let condition = match fields::condition(field, &test, self.signs.written(from), self.asked) {
            Err(why) if self.building => {
                self.wrong.get_or_insert(why);
                return Ok(None);
            }
            found => found?,
        };
        Ok(Some(if negated { not(condition) } else { condition }))
    }

    /// The comparison that comes next, if one does.
    fn test(&mut self) -> Read<Test<'a>> {
        let i = self.signs.at;
        let word = match self.signs.ahead(0) {
            Some(Kind::Sign) => self.signs.written(i).to_owned(),
            Some(Kind::Word(word)) => word.clone(),
            _ => return Ok(Test::Alone),
        };
        self.signs.at += 1;
        let order = |way, or_same, than| Test::Order(way, or_same, than);
        Ok(match word.as_str() {
            "=" | "==" => Test::In(vec![self.value()?]),
            "!=" | "<>" => Test::Not(self.value()?),
            "<" => order(Ordering::Less, false, self.value()?),
            "<=" => order(Ordering::Less, true, self.value()?),
            ">" => order(Ordering::Greater, false, self.value()?),
            ">=" => order(Ordering::Greater, true, self.value()?),
            "in" => Test::In(self.list()?),
            "not" if self.signs.is(0, "match") => {
                return Err(NotRun { part: excerpt(self.signs.between(i, i + 1)), why: WhyNotRun::NotKnown });
            }
            "like" => Test::Like(self.value()?),
            "match" => Test::Match(self.value()?),
            "regexp" => Test::Regexp(self.value()?),
            "between" => {
                let from = self.value()?;
                if !self.signs.take("and") {
                    return Err(self.missing_or_wrong());
                }
                Test::Between(from, self.value()?)
            }
            "is" => {
                let is_not = self.signs.take("not");
                if !self.signs.take("null") {
                    return Err(self.missing_or_wrong());
                }
                if is_not { Test::NotNull } else { Test::Null }
            }
            _ => {
                self.signs.at = i;
                Test::Alone
            }
        })
    }

    fn value(&mut self) -> Read<Value<'a>> {
        let i = self.signs.at;
        let written = self.signs.written(i);
        let (word, how) = match self.signs.ahead(0).cloned() {
            Some(Kind::Text(text)) => (self.put_in(&text), How::Quoted),
            Some(Kind::Name(name)) => (self.name(i, &name)?, How::Link),
            Some(Kind::Here) => (current_page(self.asked), How::Link),
            Some(Kind::Numeral) => {
                if page::number(written).is_none() && super::boundary(written, self.asked).is_none() {
                    return Err(self.refused(i, WhyNotRun::NotKnown));
                }
                (written.to_owned(), How::Bare)
            }
            Some(Kind::Word(word)) if ["today", "yesterday", "tomorrow", "true", "false"].contains(&word.as_str()) => {
                (word, How::Bare)
            }
            Some(Kind::Word(word)) if word == "raw_hex" && self.signs.ahead(1) == Some(&Kind::Open) => {
                self.signs.at += 2;
                return Err(self.raw_hex(Call { head: i, open: i + 1 }));
            }
            _ => return Err(self.missing_or_wrong()),
        };
        self.signs.at += 1;
        Ok(Value { word, how, written, at: i })
    }

    /// `('a', 'b')`
    fn list(&mut self) -> Read<Vec<Value<'a>>> {
        if self.signs.ahead(0) != Some(&Kind::Open) {
            return Err(self.missing_or_wrong());
        }
        self.signs.at += 1;
        let mut values = Vec::new();
        while self.signs.ahead(0) != Some(&Kind::Close) {
            values.push(self.value()?);
            if self.signs.pass(&Kind::Comma) {
                if self.signs.ahead(0) == Some(&Kind::Close) {
                    return Err(self.missing());
                }
            } else if self.signs.ahead(0) != Some(&Kind::Close) {
                return Err(self.wrong(self.signs.at));
            }
        }
        self.signs.at += 1;
        Ok(values)
    }

    /// Goes past what is switched off, and marks it.
    fn skip_off(&mut self) -> bool {
        let from = self.signs.at;
        loop {
            let i = self.signs.at;
            let part = if self.signs.ahead(0) == Some(&Kind::Comment) {
                self.signs.at += 1;
                self.signs.written(i).trim_start_matches("--")
            } else if !self.for_names && self.signs.is(0, "off") && self.signs.ahead(1) == Some(&Kind::Open) {
                let close = self.signs.closing(i + 1);
                self.signs.at = close + 1;
                let all = self.signs.between(i + 1, close);
                all.get(1..all.len().saturating_sub(1)).unwrap_or_default()
            } else {
                return i > from;
            };
            self.left_out.push(LeftOut { part: excerpt(part.trim()), why: WhyLeftOut::SwitchedOff });
        }
    }

    /// The next argument of a function is there.
    fn argument(&mut self, call: Call) -> Read<usize> {
        self.skip_off();
        match self.signs.ahead(0) {
            None | Some(Kind::Close | Kind::Comma) => Err(self.wrong_number(call)),
            Some(_) => Ok(self.signs.at),
        }
    }

    /// An argument in quotes: where it stands, and what it says.
    fn text_argument(&mut self, call: Call) -> Read<(usize, String)> {
        let i = self.argument(call)?;
        let Some(Kind::Text(said)) = self.signs.ahead(0).cloned() else { return Err(self.wrong(i)) };
        self.signs.at += 1;
        Ok((i, said))
    }

    /// An argument that names a page or a tag.
    fn name_argument(&mut self, call: Call) -> Read<String> {
        self.argument(call)?;
        self.page_named()
    }

    /// `'x'`, `[[x]]`, `<% current page %>`.
    fn page_named(&mut self) -> Read<String> {
        let i = self.signs.at;
        let name = match self.signs.ahead(0).cloned() {
            Some(Kind::Text(name) | Kind::Name(name)) => {
                self.is_name(i, Used::Query);
                self.name(i, &name)?
            }
            Some(Kind::Here) => current_page(self.asked),
            _ => return Err(self.wrong(i)),
        };
        self.signs.at += 1;
        Ok(name)
    }

    fn comma(&mut self, call: Call) -> Read<()> {
        self.expect(call, &Kind::Comma, &Kind::Close)
    }

    fn close(&mut self, call: Call) -> Read<()> {
        self.expect(call, &Kind::Close, &Kind::Comma)
    }

    /// `other`: what stands there if the number of arguments is wrong.
    fn expect(&mut self, call: Call, wanted: &Kind, other: &Kind) -> Read<()> {
        self.skip_off();
        if self.signs.pass(wanted) {
            Ok(())
        } else if self.signs.ahead(0) == Some(other) {
            Err(self.wrong_number(call))
        } else {
            Err(self.wrong(self.signs.at))
        }
    }

    /// Without what stands for the page in view.
    fn put_in(&self, text: &str) -> String {
        let (mut whole, mut rest) = (String::new(), text);
        while let Some((before, (inside, after))) =
            rest.split_once("<%").and_then(|(before, behind)| Some((before, behind.split_once("%>")?)))
        {
            whole.push_str(before);
            if inside.trim().eq_ignore_ascii_case("current page") {
                whole.push_str(&current_page(self.asked));
            } else {
                whole.extend(["<%", inside, "%>"]);
            }
            rest = after;
        }
        whole + rest
    }

    /// A name that stands at `i`; it must not be empty.
    fn name(&self, i: usize, said: &str) -> Read<String> {
        let name = self.put_in(said);
        if name.trim().is_empty() { Err(self.refused(i, WhyNotRun::DoesNotFit)) } else { Ok(name) }
    }

    fn deeper(&self, i: usize, depth: usize) -> Read<usize> {
        if depth < DEEPEST { Ok(depth + 1) } else { Err(self.refused(i, WhyNotRun::TooDeep)) }
    }

    fn fits(&self, i: usize, fits: bool) -> Read<()> {
        if fits || self.for_names { Ok(()) } else { Err(self.refused(i, WhyNotRun::DoesNotFit)) }
    }

    fn refused(&self, i: usize, why: WhyNotRun) -> NotRun {
        NotRun { part: excerpt(self.signs.written(i)), why }
    }

    fn wrong_number(&self, call: Call) -> NotRun {
        let all = self.signs.between(call.head, self.signs.closing(call.open));
        NotRun { part: excerpt(all), why: WhyNotRun::DoesNotFit }
    }

    /// Something has to follow and doesn't.
    fn missing(&self) -> NotRun {
        let here = self.signs.at.min(self.signs.len().saturating_sub(1));
        self.refused(here, WhyNotRun::NotWhole)
    }

    fn missing_or_wrong(&self) -> NotRun {
        match self.signs.ahead(0) {
            None | Some(Kind::Close | Kind::Comma) => self.missing(),
            Some(_) => self.wrong(self.signs.at),
        }
    }

    /// The part at `i` can't stand where it does: the language has it, or has not.
    fn wrong(&self, i: usize) -> NotRun {
        let written = self.signs.written(i).to_lowercase();
        let is_known = match self.signs.kind(i) {
            None => return self.missing(),
            Some(Kind::Word(_)) => {
                fields::named(&written).is_some() || WORDS.split_whitespace().any(|word| word == written)
            }
            Some(Kind::Sign) => ["=", "!=", "<", "<=", ">", ">="].contains(&written.as_str()),
            Some(_) => true,
        };
        self.refused(i, if is_known { WhyNotRun::DoesNotFit } else { WhyNotRun::NotKnown })
    }
}

/// The words of the language that are no fields.
const WORDS: &str = "@block @page and or not in like is null between match regexp true false today yesterday tomorrow ref \
    direct_ref tag page_tag prop page_prop any every none near off raw_hex children parent ancestors descendants \
    direct_refs blocks links linked_by";

/// None, the one, or all.
fn joined(mut these: Vec<Condition>, all: fn(Vec<Condition>) -> Condition) -> Option<Condition> {
    if these.len() < 2 { these.pop() } else { Some(all(these)) }
}

/// The text that is written in hexadecimal digits.
fn decoded(hex: &str) -> Option<String> {
    let digit = |byte: u8| char::from(byte).to_digit(16);
    let pair = |two: &[u8]| match two {
        [a, b] => u8::try_from(digit(*a)? * 16 + digit(*b)?).ok(),
        _ => None,
    };
    let bytes = hex.as_bytes().chunks(2).map(pair).collect::<Option<Vec<_>>>()?;
    String::from_utf8(bytes).ok()
}

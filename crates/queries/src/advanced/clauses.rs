//! The clauses under `:where`, each as what it says of its variables. Every list of clauses is put in the order of its text
//! first, so that the order they are written in changes neither the answer nor what is refused.
use super::days::days;
use super::parts::{Form, Part, refused};
use crate::{Compared, Condition, Fact, NotRun, WhyNotRun};
use page::Priority;
use page::{PropertyName, State};

type Read<T> = Result<T, NotRun>;

/// A variable, by its number.
pub(super) type Var = usize;
/// Variables, a bit for each.
pub(super) type Vars = u128;

pub(super) const MOST_VARS: usize = 100;
const MOST_CLAUSES: usize = 200;
/// Also of those that `or` copies, and of the values in sets.
pub(super) const MOST_CONDITIONS: usize = 2_000;

pub(super) fn bit(var: Var) -> Vars {
    1 << var
}

/// What a literal or an input says.
#[derive(Clone, PartialEq)]
pub(super) enum Value {
    Number(f64),
    Text(String),
    Bool(bool),
    Many(Vec<Value>),
    Block(crate::BlockInput),
}

impl Value {
    /// As a property would have it written.
    pub(super) fn text(&self) -> String {
        match self {
            Value::Text(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            Value::Bool(yes) => yes.to_string(),
            Value::Many(_) | Value::Block(_) => String::new(),
        }
    }

    /// Itself, or those in the set or vector.
    fn all(&self) -> &[Value] {
        if let Value::Many(all) = self { all } else { std::slice::from_ref(self) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Attr<'a> {
    Page,
    Parent,
    Refs,
    PathRefs,
    Tags,
    Namespace,
    Marker,
    Priority,
    Scheduled,
    Deadline,
    Content,
    Name,
    Journal,
    JournalDay,
    Properties,
    /// What `get` takes out of the properties.
    Property(&'a str),
}

const ATTRS: [(&str, Attr); 18] = [
    ("parent", Attr::Parent),
    ("page", Attr::Page),
    ("refs", Attr::Refs),
    ("ref-pages", Attr::Refs), // as Logseq reads older queries
    ("ref-blocks", Attr::Refs),
    ("path-refs", Attr::PathRefs),
    ("tags", Attr::Tags),
    ("namespace", Attr::Namespace),
    ("marker", Attr::Marker),
    ("priority", Attr::Priority),
    ("scheduled", Attr::Scheduled),
    ("deadline", Attr::Deadline),
    ("content", Attr::Content),
    ("name", Attr::Name),
    ("original-name", Attr::Name),
    ("journal?", Attr::Journal),
    ("journal-day", Attr::JournalDay),
    ("properties", Attr::Properties),
];

impl Attr<'_> {
    /// Is it of pages (`Some(true)`), of blocks, or of both?
    pub(super) fn of_page(self) -> Option<bool> {
        use Attr::{Content, Deadline, Marker, Page, PathRefs, Priority, Properties, Property, Refs, Scheduled};
        match self {
            Page | Attr::Parent | Refs | PathRefs | Marker | Priority | Scheduled | Deadline | Content => Some(false),
            Properties | Property(_) => None,
            _ => Some(true),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

const OPS: [(&str, Op); 8] = [
    ("=", Op::Eq),
    ("==", Op::Eq),
    ("not=", Op::Ne),
    ("!=", Op::Ne),
    ("<", Op::Lt),
    ("<=", Op::Le),
    (">", Op::Gt),
    (">=", Op::Ge),
];

/// What a predicate says of one variable.
pub(super) enum Test<'a> {
    Compare(Op, Value),
    /// `(contains? #{…} ?x)`
    In(Vec<Value>),
    /// `(contains? ?x "a")`
    Contains(Value),
    Includes(String),
    StartsWith(String),
    Missing(Attr<'a>),
}

/// What stands behind the attribute.
pub(super) enum To {
    Var(Var),
    Value(Value),
    /// `_`, or nothing.
    Any,
}

pub(super) enum What<'a> {
    Bind {
        of: Var,
        attr: Attr<'a>,
        to: To,
    },
    Test {
        var: Var,
        test: Test<'a>,
    },
    /// A rule of Logseq's: of blocks, or of pages.
    Rule {
        of: Var,
        of_page: bool,
        condition: Condition,
    },
    /// With the variables of a `not-join`.
    Not(Vec<Clause<'a>>, Option<Vars>),
    Or(Vec<Vec<Clause<'a>>>, Option<Vars>),
}

pub(super) struct Clause<'a> {
    pub(super) said: &'a str,
    pub(super) number: usize,
    /// All in it, and those that it can give a value.
    pub(super) mentions: Vars,
    pub(super) binds: Vars,
    /// How many conditions it can become.
    pub(super) weight: usize,
    pub(super) what: What<'a>,
}

pub(super) struct Clauses<'a> {
    names: Vec<&'a str>,
    inputs: Vec<(&'a str, Value)>,
    /// So many have been read, the ones inside others too.
    pub(super) count: usize,
    conditions: usize,
}

impl<'a> Clauses<'a> {
    pub(super) fn new(inputs: Vec<(&'a str, Value)>) -> Self {
        Clauses { names: vec![], inputs, count: 0, conditions: 0 }
    }

    pub(super) fn name(&self, var: Var) -> &'a str {
        self.names.get(var).copied().unwrap_or_default()
    }

    pub(super) fn var(&mut self, part: &Part<'a>) -> Read<Var> {
        let name = part.word().filter(|word| word.starts_with('?') && !self.inputs.iter().any(|(n, _)| n == word));
        let name = name.ok_or_else(|| part.refuse(WhyNotRun::DoesNotFit))?;
        if let Some(var) = self.names.iter().position(|n| *n == name) {
            return Ok(var);
        }
        if self.names.len() == MOST_VARS {
            return Err(part.refuse(WhyNotRun::TooDeep));
        }
        self.names.push(name);
        Ok(self.names.len() - 1)
    }

    /// A literal or an input; `None` for another variable.
    fn value(&self, part: &Part) -> Read<Option<Value>> {
        let one = |part: &Part| match &part.form {
            Form::Text(text) => Some(Value::Text(text.clone())),
            Form::Word("true") => Some(Value::Bool(true)),
            Form::Word("false") => Some(Value::Bool(false)),
            Form::Word(word) => word.parse().ok().filter(|n: &f64| n.is_finite()).map(Value::Number),
            _ => None,
        };
        if let Some(word) = part.word().filter(|word| word.starts_with('?')) {
            return Ok(self.inputs.iter().find(|(n, _)| *n == word).map(|(_, v)| v.clone()));
        }
        let value = match &part.form {
            Form::Set(all) | Form::Vector(all) => all.iter().map(one).collect::<Option<_>>().map(Value::Many),
            _ => one(part),
        };
        value.map(Some).ok_or_else(|| part.refuse(WhyNotRun::DoesNotFit))
    }

    /// All of one list, `and` taken apart.
    pub(super) fn all(&mut self, parts: &'a [Part<'a>]) -> Read<Vec<Clause<'a>>> {
        let mut found = Vec::new();
        for part in in_order(parts) {
            match part.list().and_then(<[_]>::split_first) {
                Some((head, [])) if head.word() == Some("and") => return Err(part.refuse(WhyNotRun::NotWhole)),
                Some((head, rest)) if head.word() == Some("and") => found.extend(self.all(rest)?),
                _ => found.push(self.clause(part)?),
            }
        }
        Ok(found)
    }

    fn clause(&mut self, part: &'a Part<'a>) -> Read<Clause<'a>> {
        self.count += 1;
        let number = self.count - 1;
        if self.count > MOST_CLAUSES {
            return Err(part.refuse(WhyNotRun::TooDeep));
        }
        let (what, values) = match &part.form {
            Form::Vector(all) => match all.first().and_then(Part::list) {
                Some(call) => self.call(part, call, &all[1..])?,
                None => (self.pattern(part, all)?, 0),
            },
            Form::List(all) => self.form(part, all)?,
            _ => return Err(part.refuse(WhyNotRun::DoesNotFit)),
        };
        let (mentions, binds, inside) = match &what {
            What::Bind { of, to: To::Var(to), .. } => (bit(*of) | bit(*to), bit(*of) | bit(*to), 0),
            What::Bind { of, .. } | What::Rule { of, .. } => (bit(*of), bit(*of), 0),
            What::Test { var, .. } => (bit(*var), 0, 0),
            What::Not(body, join) => (join.unwrap_or_else(|| mentioned(body)), 0, weight(body)),
            What::Or(branches, join) => {
                let mentions = branches.iter().fold(0, |all, branch| all | mentioned(branch));
                let binds = branches.iter().fold(!0, |all, branch| all & bound(branch));
                let inside = branches.iter().map(|branch| weight(branch)).sum();
                (join.unwrap_or(mentions), binds & join.unwrap_or(!0), inside)
            }
        };
        self.grow(part.said, 1 + values)?;
        Ok(Clause { said: part.said, number, mentions, binds, weight: 1 + values + inside, what })
    }

    /// So many more conditions; refused before they are built.
    pub(super) fn grow(&mut self, said: &str, more: usize) -> Read<()> {
        self.conditions = self.conditions.saturating_add(more);
        if self.conditions > MOST_CONDITIONS { Err(refused(said, WhyNotRun::TooDeep)) } else { Ok(()) }
    }

    /// `[?b :block/marker ?m]`
    fn pattern(&mut self, whole: &'a Part<'a>, all: &'a [Part<'a>]) -> Read<What<'a>> {
        let (of, attr, to) = match all {
            [of, attr] => (of, attr, None),
            [of, attr, to] => (of, attr, Some(to)),
            _ => return Err(whole.refuse(WhyNotRun::DoesNotFit)),
        };
        let of = self.var(of)?;
        let attr = attribute(attr)?;
        let to = match to {
            None => To::Any,
            Some(to) if to.word() == Some("_") => To::Any,
            Some(to) => match self.value(to)? {
                Some(value) => To::Value(value),
                None => To::Var(self.var(to)?),
            },
        };
        Ok(What::Bind { of, attr, to })
    }

    /// `[(< ?d ?today)]`, `[(get ?props :key) ?v]`
    fn call(&mut self, whole: &'a Part<'a>, call: &'a [Part<'a>], out: &'a [Part<'a>]) -> Read<(What<'a>, usize)> {
        let wrong = || whole.refuse(WhyNotRun::DoesNotFit);
        let (head, args) = call.split_first().ok_or_else(|| whole.refuse(WhyNotRun::NotWhole))?;
        let name = head.word().ok_or_else(wrong)?;
        if name == "get" || name == "get-in" {
            return Ok((self.get(whole, name, args, out)?, 0));
        }
        let op = OPS.iter().find(|(word, _)| *word == name).map(|(_, op)| *op);
        let known = ["contains?", "clojure.string/includes?", "clojure.string/starts-with?", "missing?"];
        if op.is_none() && !known.contains(&name) {
            return Err(head.refuse(WhyNotRun::NotKnown));
        }
        if !out.is_empty() {
            return Err(wrong());
        }
        if name == "missing?" {
            let [source, var, attr] = args else { return Err(wrong()) };
            if source.word() != Some("$") {
                return Err(wrong());
            }
            let (var, attr) = (self.var(var)?, attribute(attr)?);
            return Ok((What::Test { var, test: Test::Missing(attr) }, 0));
        }
        let [a, b] = args else { return Err(wrong()) };
        // one side is a variable, the other a value: two fields are not compared
        let (var, value, turned) = match (self.value(a)?, self.value(b)?) {
            (None, Some(value)) => (self.var(a)?, value, false),
            (Some(value), None) => (self.var(b)?, value, true),
            _ => return Err(wrong()),
        };
        let values = value.all().len();
        let is_one = !matches!(value, Value::Many(_));
        let test = match (name, op, value) {
            (_, Some(op), value) if is_one => Test::Compare(if turned { turn(op) } else { op }, value),
            ("contains?", _, Value::Many(all)) if turned => Test::In(all),
            ("contains?", _, value) if !turned && is_one => Test::Contains(value),
            ("clojure.string/includes?", _, Value::Text(text)) if !turned => Test::Includes(text),
            ("clojure.string/starts-with?", _, Value::Text(text)) if !turned => Test::StartsWith(text),
            _ => return Err(wrong()),
        };
        Ok((What::Test { var, test }, values))
    }

    /// `(get ?props :key)`, `(get-in ?props [:key])`
    fn get(&mut self, whole: &'a Part<'a>, name: &str, args: &'a [Part<'a>], out: &'a [Part<'a>]) -> Read<What<'a>> {
        let wrong = || whole.refuse(WhyNotRun::DoesNotFit);
        let [props, key] = args else { return Err(wrong()) };
        let key = match key.vector() {
            Some([key]) if name == "get-in" => key,
            None if name == "get" => key,
            _ => return Err(wrong()),
        };
        let key = key.word().and_then(|k| k.strip_prefix(':')).ok_or_else(wrong)?;
        let of = self.var(props)?;
        let to = match out {
            [] => To::Any,
            [out] if out.word() == Some("_") => To::Any,
            [out] => To::Var(self.var(out)?),
            _ => return Err(wrong()),
        };
        Ok(What::Bind { of, attr: Attr::Property(key), to })
    }

    /// `(not …)`, `(or …)`, their joins, and the rules.
    fn form(&mut self, whole: &'a Part<'a>, all: &'a [Part<'a>]) -> Read<(What<'a>, usize)> {
        let (head, args) = all.split_first().ok_or_else(|| whole.refuse(WhyNotRun::NotWhole))?;
        let name = head.word().ok_or_else(|| whole.refuse(WhyNotRun::DoesNotFit))?;
        let (join, body) = if name.ends_with("-join") && ["not-join", "or-join"].contains(&name) {
            let (vars, body) = args.split_first().ok_or_else(|| whole.refuse(WhyNotRun::NotWhole))?;
            let vars = vars.vector().ok_or_else(|| vars.refuse(WhyNotRun::DoesNotFit))?;
            let join = vars.iter().try_fold(0, |all, var| Ok::<_, NotRun>(all | bit(self.var(var)?)))?;
            (Some(join), body)
        } else {
            (None, args)
        };
        let what = match name {
            "not" | "not-join" | "or" | "or-join" if body.is_empty() => return Err(whole.refuse(WhyNotRun::NotWhole)),
            "not" | "not-join" => What::Not(self.all(body)?, join),
            "or" | "or-join" => {
                let mut branches = Vec::new();
                for part in in_order(body) {
                    // an `and` is taken apart here; anything else is a branch of one
                    branches.push(self.all(std::slice::from_ref(part))?);
                }
                What::Or(branches, join)
            }
            _ => return self.rule(whole, head, args),
        };
        Ok((what, 0))
    }

    fn rule(&mut self, whole: &'a Part<'a>, head: &'a Part<'a>, args: &'a [Part<'a>]) -> Read<(What<'a>, usize)> {
        let takes = match head.word() {
            Some("all-page-tags") => 1,
            Some("task" | "priority" | "has-property" | "has-page-property" | "page-ref") => 2,
            Some("page" | "namespace" | "page-tags" | "block-content") => 2,
            Some("property" | "page-property" | "between") => 3,
            _ => return Err(head.refuse(WhyNotRun::NotKnown)),
        };
        if args.len() != takes {
            let why = if args.len() < takes { WhyNotRun::NotWhole } else { WhyNotRun::DoesNotFit };
            return Err(whole.refuse(why));
        }
        let of = self.var(&args[0])?;
        // the others are literals or inputs
        let mut values = Vec::new();
        for part in &args[1..] {
            let is_key = part.word().is_some_and(|word| word.starts_with(':'));
            let value = if is_key { part.word().map(|k| Value::Text(k[1..].to_owned())) } else { self.value(part)? };
            values.push((part, value.ok_or_else(|| part.refuse(WhyNotRun::DoesNotFit))?));
        }
        let count = values.iter().map(|(_, value)| value.all().len()).sum();
        let (of_page, condition) = of_rule(head.word().unwrap_or_default(), &values)?;
        Ok((What::Rule { of, of_page, condition }, count))
    }
}

/// The condition that a rule of Logseq's is, and whether it is of pages.
fn of_rule(name: &str, values: &[(&Part, Value)]) -> Read<(bool, Condition)> {
    let text = |at: usize| match values.get(at) {
        Some((_, Value::Text(text))) => Ok(text.clone()),
        // the value of a property may be written as a number
        Some((_, value @ (Value::Number(_) | Value::Bool(_)))) if name.ends_with("property") => Ok(value.text()),
        Some((part, _)) => Err(part.refuse(WhyNotRun::DoesNotFit)),
        None => Err(refused(name, WhyNotRun::NotWhole)),
    };
    let key = || Ok::<_, NotRun>(PropertyName::of(&text(0)?));
    let page = || text(0).map(|name| page_name(&name).to_owned());
    let words = || -> Read<Vec<(&Part, String)>> {
        let Some((part, value)) = values.first() else { return Ok(vec![]) };
        let word = |one: &Value| match one {
            Value::Text(word) => Ok((*part, word.clone())),
            _ => Err(part.refuse(WhyNotRun::DoesNotFit)),
        };
        value.all().iter().map(word).collect()
    };
    let unknown = |word: &str| refused(word, WhyNotRun::NotKnown);
    let (of_page, fact) = match name {
        "task" => {
            let state = |(_, word): (&Part, String)| State::of_word(&word).ok_or_else(|| unknown(&word));
            (false, Fact::State(words()?.into_iter().map(state).collect::<Read<_>>()?))
        }
        "priority" => {
            let priority = |(_, w): (&Part, String)| Priority::of(&format!("[#{w}]")).ok_or_else(|| unknown(&w));
            (false, Fact::Priority(words()?.into_iter().map(priority).collect::<Read<_>>()?))
        }
        "property" => (false, Fact::Says(key()?, Compared::Is(text(1)?))),
        "has-property" => (false, Fact::Has(key()?)),
        "page-property" => (true, Fact::PageSays(key()?, Compared::Is(text(1)?))),
        "has-page-property" => (true, Fact::PageHas(key()?)),
        "page-ref" => (false, Fact::Links(page()?)),
        "page" => (false, Fact::Name(Compared::Is(page()?))),
        "namespace" => (true, Fact::Under(page()?)),
        "page-tags" => (true, Fact::Tagged(words()?.into_iter().map(|(_, w)| page_name(&w).to_owned()).collect())),
        "all-page-tags" => (true, Fact::IsTag),
        "block-content" => (false, Fact::Holds(text(0)?)),
        _ => {
            let [(a, from), (b, to)] = values else { return Err(refused(name, WhyNotRun::NotWhole)) };
            let number = |part: &Part, value: &Value| match value {
                Value::Number(n) if n.fract() == 0.0 => Ok(*n as i64),
                _ => Err(part.refuse(WhyNotRun::DoesNotFit)),
            };
            let (from, _) = days(Op::Ge, number(a, from)?);
            let (_, to) = days(Op::Le, number(b, to)?);
            (false, Fact::IsDay(from, to))
        }
    };
    Ok((of_page, Condition::Is(fact)))
}

/// `[[Name]]` in a text is the name, as Logseq reads it.
pub(super) fn page_name(text: &str) -> &str {
    text.strip_prefix("[[").and_then(|t| t.strip_suffix("]]")).unwrap_or(text)
}

pub(super) fn attribute<'a>(part: &Part<'a>) -> Read<Attr<'a>> {
    let word = part.word().filter(|word| word.starts_with(':'));
    let word = word.ok_or_else(|| part.refuse(WhyNotRun::DoesNotFit))?;
    let name = word.strip_prefix(":block/").or_else(|| word.strip_prefix(":page/"));
    let found = ATTRS.iter().find(|(known, _)| Some(*known) == name);
    found.map(|(_, attr)| *attr).ok_or_else(|| part.refuse(WhyNotRun::NotKnown))
}

/// `(< 1 ?x)` is `(> ?x 1)`.
fn turn(op: Op) -> Op {
    match op {
        Op::Lt => Op::Gt,
        Op::Le => Op::Ge,
        Op::Gt => Op::Lt,
        Op::Ge => Op::Le,
        same => same,
    }
}

/// In the order of their texts, so that nothing depends on the order they are written in.
fn in_order<'p, 'a>(parts: &'p [Part<'a>]) -> Vec<&'p Part<'a>> {
    let mut sorted: Vec<_> = parts.iter().map(|part| (key(part), part)).collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    sorted.into_iter().map(|(_, part)| part).collect()
}

/// The same for two clauses that differ only in blanks, or in the order of the clauses in them.
fn key(part: &Part) -> String {
    let (begin, all, end) = match &part.form {
        Form::List(all) => ('(', all, ')'),
        Form::Vector(all) => ('[', all, ']'),
        Form::Set(all) => ('#', all, '}'),
        Form::Map(all) => ('{', all, '}'),
        _ => return part.said.to_owned(),
    };
    let mut keys: Vec<String> = all.iter().map(key).collect();
    let head = all.first().and_then(Part::word);
    if begin == '(' && matches!(head, Some("and" | "or" | "not")) {
        keys[1..].sort();
    } else if begin == '('
        && matches!(head, Some("or-join" | "not-join"))
        && let Some(clauses) = keys.get_mut(2..)
    {
        clauses.sort();
    }
    format!("{begin}{}{end}", keys.join(" "))
}

pub(super) fn mentioned(clauses: &[Clause]) -> Vars {
    clauses.iter().fold(0, |all, clause| all | clause.mentions)
}

pub(super) fn bound(clauses: &[Clause]) -> Vars {
    clauses.iter().fold(0, |all, clause| all | clause.binds)
}

fn weight(clauses: &[Clause]) -> usize {
    clauses.iter().map(|clause| clause.weight).sum()
}

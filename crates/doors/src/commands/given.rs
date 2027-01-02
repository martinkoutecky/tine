//! The words of a call, and how each field of a command is read from them (O6).
use super::desk::{Beside, How, PageWanted};
use page::Language;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::Read;
use std::path::PathBuf;

/// Whose blocks are new, if nobody is named.
const AUTHOR: &str = "agent";

/// The words of the call that have not been understood yet.
#[derive(Clone, Default)]
pub(crate) struct Words {
    plain: VecDeque<String>,
    options: Vec<(String, Option<String>)>,
    /// These options carry a value, also as the next word; all others only behind `=`. So a word is never taken for the name
    /// of a page that belongs to an option, wherever that stands.
    with_value: Vec<String>,
    /// The graph, where a command names it by itself.
    pub graph: Option<String>,
}

impl Words {
    /// `--` ends the options.
    pub(crate) fn new(arguments: Vec<String>, with_value: Vec<String>) -> Self {
        let mut words = Words { with_value, ..Words::default() };
        let mut line = arguments.into_iter();
        while let Some(word) = line.next() {
            if word == "--" {
                words.plain.extend(line.by_ref());
            } else if !Self::is_option(&word) {
                words.plain.push_back(word);
            } else if let Some((name, value)) = word.split_once('=') {
                words.options.push((name.into(), Some(value.into())));
            } else {
                let value = if words.with_value.contains(&word) { line.next() } else { None };
                words.options.push((word, value));
            }
        }
        words
    }

    fn is_option(word: &str) -> bool {
        word.strip_prefix('-').is_some_and(|rest| rest.starts_with(|c: char| c == '-' || c.is_ascii_alphabetic()))
    }

    pub(crate) fn next(&mut self) -> Option<String> {
        if let Some(word) = self.plain.pop_front() {
            return Some(word);
        }
        let is_command = |(name, _): &(String, _)| ["-v", "--version", "--capture"].contains(&name.as_str());
        self.options.first().is_some_and(is_command).then(|| self.options.remove(0).0)
    }

    pub(crate) fn need(&mut self, what: &str) -> Result<String, String> {
        self.next().ok_or(format!("{what} is missing"))
    }

    fn option(&mut self, names: &[&str]) -> Option<(String, Option<String>)> {
        let at = self.options.iter().position(|(name, _)| names.contains(&name.as_str()))?;
        Some(self.options.remove(at))
    }

    pub(crate) fn flag(&mut self, names: &[&str]) -> bool {
        let is_it = |(name, value): &(String, Option<String>)| value.is_none() && names.contains(&name.as_str());
        let at = self.options.iter().position(is_it);
        at.map(|at| self.options.remove(at)).is_some()
    }

    /// `--name=value`, or `--name value`.
    pub(crate) fn value(&mut self, names: &[&str]) -> Result<Option<String>, String> {
        debug_assert!(names.iter().all(|name| self.with_value.iter().any(|known| known == name)), "{names:?}");
        let Some((name, value)) = self.option(names) else { return Ok(None) };
        value.map(Some).ok_or(format!("{name} needs a value"))
    }

    /// `--name` alone, or `--name=value`.
    fn either(&mut self, name: &str) -> Option<Option<String>> {
        self.option(&[name]).map(|(_, value)| value)
    }

    pub(crate) fn end(mut self) -> Result<(), String> {
        let word = self.next().or_else(|| self.options.pop().map(|(name, _)| name));
        word.map_or(Ok(()), |word| Err(format!("`{word}` means nothing here")))
    }
}

/// How a field of a command is read. `field`: its name; `what` is said to be missing if it is not there.
pub(crate) trait Given: Sized {
    /// Its options that have their value as the next word.
    fn with_value(_field: &str) -> Vec<String> {
        vec![]
    }
    fn read(field: &str, what: &str, words: &mut Words) -> Result<Self, String>;
}

/// What stands by its position.
impl Given for String {
    fn read(_: &str, what: &str, words: &mut Words) -> Result<Self, String> {
        words.need(what)
    }
}
/// One at least, and all that follow.
impl Given for Vec<String> {
    fn read(_: &str, what: &str, words: &mut Words) -> Result<Self, String> {
        let first = words.need(what)?;
        Ok([first].into_iter().chain(std::iter::from_fn(|| words.next())).collect())
    }
}
/// `--field VALUE`.
impl Given for Option<String> {
    fn with_value(field: &str) -> Vec<String> {
        vec![format!("--{field}")]
    }
    fn read(field: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        words.value(&[&format!("--{field}")])
    }
}
/// `--field`.
impl Given for bool {
    fn read(field: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        Ok(words.flag(&[&format!("--{field}")]))
    }
}

/// `--field`, which only a user or his script may say, and nobody who reaches a command another way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OnlyHere(pub bool);
impl Given for OnlyHere {
    fn read(field: &str, what: &str, words: &mut Words) -> Result<Self, String> {
        bool::read(field, what, words).map(OnlyHere)
    }
}

/// `--yes`, or `--force`: whoever commands knows what goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Yes(pub bool);
impl Given for Yes {
    fn read(_: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        Ok(Yes(words.flag(&["--yes", "--force"])))
    }
}

/// `--field N`, else this many.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Most<const USUAL: usize>(pub usize);
impl<const USUAL: usize> Given for Most<USUAL> {
    fn with_value(field: &str) -> Vec<String> {
        vec![format!("--{field}")]
    }
    fn read(field: &str, what: &str, words: &mut Words) -> Result<Self, String> {
        let Some(n) = Option::<String>::read(field, what, words)? else { return Ok(Most(USUAL)) };
        n.parse().map(Most).map_err(|_| format!("--{field} needs a number, not `{n}`"))
    }
}

/// A text by its position; `-` is standard input, without its last line break.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Text(pub String);
impl Given for Text {
    fn read(_: &str, what: &str, words: &mut Words) -> Result<Self, String> {
        let text = words.need(what)?;
        if text != "-" {
            return Ok(Text(text));
        }
        let mut piped = String::new();
        std::io::stdin().read_to_string(&mut piped).map_err(|e| format!("standard input: {e}"))?;
        Ok(Text(piped.strip_suffix('\n').map(str::to_owned).unwrap_or(piped)))
    }
}

/// The language of a query: Logseq's, or with `--tql` Tine's.
impl Given for Language {
    fn read(_: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        Ok(if words.flag(&["--tql"]) { Language::Tine } else { Language::Logseq })
    }
}

/// The graph may be named as the next word, too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GraphNext;
impl Given for GraphNext {
    fn read(_: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        words.graph = words.next().or(words.graph.take());
        Ok(GraphNext)
    }
}

/// `-m MESSAGE`; an empty one is none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Message(pub Option<String>);
impl Given for Message {
    fn with_value(_: &str) -> Vec<String> {
        vec!["-m".into(), "--message".into()]
    }
    fn read(_: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        Ok(Message(words.value(&["-m", "--message"])?.filter(|message| !message.trim().is_empty())))
    }
}

// --- what is published, and where

/// A folder, as whoever calls sees it: the command may be carried out by another process, which stands elsewhere.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Folder(pub PathBuf);
impl Given for Folder {
    fn with_value(field: &str) -> Vec<String> {
        vec![format!("--{field}")]
    }
    fn read(field: &str, what: &str, words: &mut Words) -> Result<Self, String> {
        let folder = Option::<String>::read(field, what, words)?.ok_or(what)?;
        std::path::absolute(folder).map(Folder).map_err(|e| e.to_string())
    }
}

/// `--all-pages`: all that are not marked as private.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AllPages(pub bool);
impl Given for AllPages {
    fn read(_: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        Ok(AllPages(words.flag(&["--all-pages"])))
    }
}

/// `--no-comments`: what stands in the margin stays at home.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NoComments(pub bool);
impl Given for NoComments {
    fn read(_: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        Ok(NoComments(words.flag(&["--no-comments"])))
    }
}

/// `--show-query`: readers see by what the pages were found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ShowQuery(pub bool);
impl Given for ShowQuery {
    fn read(_: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        Ok(ShowQuery(words.flag(&["--show-query"])))
    }
}

/// `--attachment-limit-mib N`: no site whose files are larger together; else `USUAL_MOST`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LimitMib(pub Option<u64>);
impl Given for LimitMib {
    fn with_value(_: &str) -> Vec<String> {
        vec!["--attachment-limit-mib".into()]
    }
    fn read(_: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        let Some(n) = words.value(&["--attachment-limit-mib"])? else { return Ok(LimitMib(None)) };
        let most = n.parse().ok().filter(|n| *n <= u64::MAX >> 20);
        most.map(|n| LimitMib(Some(n))).ok_or(format!("--attachment-limit-mib needs a number, not `{n}`"))
    }
}

/// `((ID))`, `--query TEXT` or `--page PAGE`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Selecting {
    /// By its `id::`: the query that stands in it.
    Block(String),
    Query(String),
    Page(String),
}
impl Given for Selecting {
    fn with_value(_: &str) -> Vec<String> {
        vec!["--query".into(), "--page".into()]
    }
    fn read(_: &str, what: &str, words: &mut Words) -> Result<Self, String> {
        // the graph may be left out, and then the block was taken for it
        let id = |word: &String| page::id_in_name(word).map(str::to_owned);
        let as_graph = words.graph.as_ref().and_then(id);
        let block = match as_graph {
            Some(id) => {
                words.graph = None;
                Some(id)
            }
            None => words.next().map(|word| id(&word).ok_or(what)).transpose()?,
        };
        let (query, page) = (words.value(&["--query"])?, words.value(&["--page"])?);
        match (block, query, page) {
            (Some(id), None, None) => Ok(Selecting::Block(id)),
            (None, Some(text), None) => Ok(Selecting::Query(text)),
            (None, None, Some(page)) => Ok(Selecting::Page(page)),
            _ => Err(what.into()),
        }
    }
}

// --- who writes

/// `--author NAME`, or TINE_AUTHOR, or `agent`: who commands, for Git.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Agent(pub String);
impl Given for Agent {
    fn with_value(_: &str) -> Vec<String> {
        vec!["--author".into()]
    }
    fn read(_: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        let named = words.value(&["--author"])?.or_else(|| variable("TINE_AUTHOR"));
        with_name(named.unwrap_or(AUTHOR.into())).map(Agent)
    }
}

/// The same for new blocks, which carry his name; with `--no-author` nobody's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Author(pub Option<String>);
impl Given for Author {
    fn with_value(field: &str) -> Vec<String> {
        Agent::with_value(field)
    }
    fn read(field: &str, what: &str, words: &mut Words) -> Result<Self, String> {
        if !words.flag(&["--no-author"]) {
            return Ok(Author(Some(Agent::read(field, what, words)?.0)));
        }
        match words.value(&["--author"])? {
            Some(_) => Err("--author or --no-author, not both".into()),
            None => Ok(Author(None)),
        }
    }
}

/// Only `--author NAME` itself: TINE_AUTHOR alone does not sign a block that is there already.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Signs(pub Option<String>);
impl Given for Signs {
    fn with_value(field: &str) -> Vec<String> {
        Agent::with_value(field)
    }
    fn read(_: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        words.value(&["--author"])?.map(with_name).transpose().map(Signs)
    }
}

/// A write that no run can hold: `--run` and TINE_RUN are refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NoRun;
impl Given for NoRun {
    fn read(_: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        match run(words)? {
            Some(_) => {
                Err("a rename touches many files and can't belong to a run; do it without --run and TINE_RUN".into())
            }
            None => Ok(NoRun),
        }
    }
}

/// In which run a write stands.
pub(crate) fn run(words: &mut Words) -> Result<Option<String>, String> {
    Ok(words.value(&["--run"])?.or_else(|| variable("TINE_RUN")))
}

fn with_name(author: String) -> Result<String, String> {
    if author.trim().is_empty() { Err("the author has no name".into()) } else { Ok(author) }
}

/// An empty one is none.
pub(crate) fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

// --- where

/// A day, by its position or as `--journal=DATE`; else today.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DayWanted(pub PageWanted);
impl Given for DayWanted {
    fn read(_: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        let day = words.either("--journal").flatten().or_else(|| words.next());
        Ok(DayWanted(day_wanted(day.as_deref().unwrap_or("today"))))
    }
}

/// `--under BLOCK`, `--after BLOCK` or `--before BLOCK`.
impl Given for Option<Beside> {
    fn with_value(_: &str) -> Vec<String> {
        SIDES.iter().map(|(option, _)| (*option).to_owned()).collect()
    }
    fn read(_: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        let mut found = None;
        for (option, how) in SIDES {
            if let Some(block) = words.value(&[option])? {
                if found.is_some() {
                    return Err("only one of --under, --after, --before".into());
                }
                found = Some(Beside { how, block });
            }
        }
        Ok(found)
    }
}
const SIDES: [(&str, How); 3] = [("--under", How::Under), ("--after", How::After), ("--before", How::Before)];

impl Given for Beside {
    fn with_value(field: &str) -> Vec<String> {
        Option::<Beside>::with_value(field)
    }
    fn read(field: &str, what: &str, words: &mut Words) -> Result<Self, String> {
        let beside = Option::<Beside>::read(field, what, words)?;
        beside.ok_or("where to? One of --under, --after, --before".into())
    }
}

/// `--page NAME` or `--journal[=DATE]`.
impl Given for Option<PageWanted> {
    fn with_value(_: &str) -> Vec<String> {
        vec!["--page".into()]
    }
    fn read(_: &str, _: &str, words: &mut Words) -> Result<Self, String> {
        let page = words.value(&["--page"])?.map(PageWanted::Named);
        let day = words.either("--journal").map(|day| day_wanted(day.as_deref().unwrap_or("today")));
        if page.is_some() && day.is_some() { Err("--page or --journal, not both".into()) } else { Ok(page.or(day)) }
    }
}

/// Where new blocks go.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Destination {
    /// As the last on the page.
    Page(PageWanted),
    Beside(Beside),
}
impl Given for Destination {
    fn with_value(field: &str) -> Vec<String> {
        [Option::<PageWanted>::with_value(field), Beside::with_value(field)].concat()
    }
    fn read(field: &str, what: &str, words: &mut Words) -> Result<Self, String> {
        match (Option::<PageWanted>::read(field, what, words)?, Option::<Beside>::read(field, what, words)?) {
            (Some(page), None) => Ok(Destination::Page(page)),
            (None, Some(beside)) => Ok(Destination::Beside(beside)),
            _ => Err("where to? One of --page, --journal, --under, --after, --before".into()),
        }
    }
}

/// Whose property it is: a block's, by its position, or that of a page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Owner {
    Block(String),
    Page(PageWanted),
}
impl Given for Owner {
    fn with_value(field: &str) -> Vec<String> {
        Option::<PageWanted>::with_value(field)
    }
    fn read(field: &str, what: &str, words: &mut Words) -> Result<Self, String> {
        match Option::<PageWanted>::read(field, what, words)? {
            Some(page) => Ok(Owner::Page(page)),
            None => words.need("a block, --page or --journal").map(Owner::Block),
        }
    }
}

/// What is no date may be the title of a day, which is a page's name.
fn day_wanted(day: &str) -> PageWanted {
    let offset = |d: &str| d.strip_suffix('d')?.parse().ok().filter(|_| d.starts_with(['-', '+']));
    let date = |d: &str| {
        let mut parts = d.split('-');
        let date = PageWanted::Date {
            year: parts.next()?.parse().ok()?,
            month: parts.next()?.parse().ok()?,
            day: parts.next()?.parse().ok()?,
        };
        parts.next().is_none().then_some(date)
    };
    match day {
        "today" => PageWanted::Day(0),
        "yesterday" => PageWanted::Day(-1),
        _ => offset(day).map(PageWanted::Day).or_else(|| date(day)).unwrap_or(PageWanted::Named(day.into())),
    }
}

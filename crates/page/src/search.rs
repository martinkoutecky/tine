//! A search that is kept (chapter 07, "Keep a search and work through it"): what it asks, as a query says it, and as a block
//! that holds it.
use crate::{AnswerLook, Language, LookChange, Looks, QueryText, View};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Search {
    pub asks: SearchFor,
    /// How what it finds is shown, and whether pages are found beside the blocks.
    pub looks: Looks,
    /// The page it was begun on, for a query that speaks of the page in view.
    #[ts(as = "Option<crate::PageName>")]
    pub here: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum SearchFor {
    Words(Refined),
    Query { text: String, language: Language },
}

/// All of these must fit; what is empty asks for nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Refined {
    /// As it is typed in the search box, with all its forms.
    pub all: String,
    /// One of these words.
    pub any: String,
    /// These just so, one after the other.
    pub phrase: String,
    /// None of these words.
    pub none: String,
}

const BEGIN: &str = "@block and content match '";
const AND: &str = "' and content match '";

impl Refined {
    /// The query in Tine's own language that asks the same.
    pub fn query(&self) -> String {
        let words = |typed: &str| -> Vec<String> {
            let sought = |(piece, _): (&str, bool)| piece.trim_start_matches('-').to_owned();
            search_pieces(typed).into_iter().map(sought).filter(|piece| !piece.is_empty() && piece != "OR").collect()
        };
        let phrase = self.phrase.replace('"', " ");
        let parts = [
            self.all.trim().to_owned(),
            words(&self.any).join(" OR "),
            if phrase.trim().is_empty() { String::new() } else { format!("\"{}\"", phrase.trim()) },
            words(&self.none).into_iter().map(|word| format!("-{word}")).collect::<Vec<_>>().join(" "),
        ];
        let asked: Vec<String> =
            parts.iter().filter(|part| !part.is_empty()).map(|part| part.replace('\'', "''")).collect();
        format!("{BEGIN}{}'", asked.join(AND))
    }
}

/// Would a bracket round this text end where it ends?
fn stays_within(text: &str) -> bool {
    let (mut depth, mut quoted) = (0, false);
    text.chars().all(|c| {
        match c {
            '\'' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth -= 1,
            _ => {}
        }
        depth >= 0 && !matches!(c, '{' | '}' | '"')
    }) && depth == 0
        && !quoted
        && text.matches("[[").count() == text.matches("]]").count()
        && !text.replace("[[", "").replace("]]", "").contains(['[', ']'])
}

/// A disabled line cannot close its own off(...) and start a live condition.
fn one_line(line: &str) -> String {
    let line = line.trim();
    let Some(rest) = line.strip_prefix("--").filter(|s| s.is_empty() || s.starts_with(char::is_whitespace)) else {
        return line.to_owned();
    };
    let part = rest.trim();
    if !stays_within(part) {
        use std::fmt::Write;
        let mut hex = String::new();
        for byte in part.bytes() {
            let _ = write!(hex, "{byte:02x}");
        }
        format!("off(raw_hex('syntax', '{hex}'))")
    } else {
        format!("off({part})")
    }
}

impl SearchFor {
    pub fn query(&self) -> (String, Language) {
        match self {
            SearchFor::Words(refined) => (refined.query(), Language::Tine),
            SearchFor::Query { text, language } => (text.clone(), *language),
        }
    }

    /// The block that asks this. `None`: with these signs round it the text would be another query, as its own have no end.
    pub fn as_text(&self) -> Option<String> {
        let (mut text, language) = self.query();
        if language == Language::Tine && text.contains('\n') {
            text = text.lines().map(one_line).collect::<Vec<_>>().join(" ");
        }
        let sign = if language == Language::Tine { "tine-query" } else { "query" };
        let written = format!("{{{{{sign} {}}}}}", text.trim());
        let read = QueryText::alone(&written, language);
        (read.part == (0..written.len()) && read.text == text.trim() && read.language == language).then_some(written)
    }

    /// A query that asks only for words is those words again, each of its parts in the field that says it.
    pub fn of(text: &str, language: Language) -> Self {
        let words = || {
            let inner = text.trim().strip_prefix(BEGIN)?.strip_suffix('\'')?;
            let split: Vec<&str> = inner.split(AND).collect();
            // a quote may stand among the words, so that they only look like two parts
            let mut all = [vec![inner], split].into_iter().flat_map(|parts| Refined::all_of(&parts));
            all.find(|refined| language == Language::Tine && refined.query() == text.trim())
        };
        words().map_or_else(|| SearchFor::Query { text: text.to_owned(), language }, SearchFor::Words)
    }
}

impl Refined {
    /// These parts of a query in as many of the fields, in every way there is.
    fn all_of(parts: &[&str]) -> Vec<Self> {
        let plain = |part: &str| part.replace("''", "'");
        let bare = |part: &str, cut: &str| -> String {
            let pieces = search_pieces(part).into_iter().map(|(piece, _)| piece.strip_prefix(cut).unwrap_or(piece));
            pieces.filter(|piece| *piece != "OR").collect::<Vec<_>>().join(" ")
        };
        let one = |fields: u8| {
            let mut parts = parts.iter().map(|part| plain(part));
            let mut next = |field: u8| if fields & field == 0 { Some(String::new()) } else { parts.next() };
            let (all, any, phrase, none) = (next(8)?, next(4)?, next(2)?, next(1)?);
            let phrase = phrase.trim_matches('"').to_owned();
            parts.next().is_none().then(|| Refined { all, any: bare(&any, ""), phrase, none: bare(&none, "-") })
        };
        (0..16).rev().filter_map(one).collect()
    }
}

impl Looks {
    /// What makes a block that says nothing of it say this: each for the blocks or, `true`, for the pages.
    pub fn changes(&self) -> Vec<(bool, LookChange)> {
        // taken apart, so that whatever is added has to be thought of here
        let Looks { blocks, pages, logseq, pages_too, expressions, declared: _ } = self;
        let mut all = vec![(false, LookChange::PagesToo(*pages_too))];
        all.extend(expressions.iter().map(|e| {
            (false, LookChange::Expression { name: e.name.clone(), was: None, source: Some(e.source.clone()) })
        }));
        for (of_pages, look) in [(false, blocks), (true, pages)] {
            // what only Logseq's lines say has to be said by ours
            let view = look.view.or(logseq.view);
            // its order counts in a table alone
            let sort = logseq.sort.clone().filter(|_| view == Some(View::Table));
            let look = look.clone().or(AnswerLook { sort, ..logseq.clone() });
            // `fields` are of no query; of `by_page` no line speaks, only the text of a query, which is kept as it is
            let AnswerLook { view, sort, group, largest_first, sample, columns, fields: _, totals, ways, by_page: _ } =
                look;
            all.extend(view.map(|view| (of_pages, LookChange::View(Some(view)))));
            all.extend(sort.map(|sort| (of_pages, LookChange::Sort(Some(sort)))));
            all.extend(group.map(|group| (of_pages, LookChange::Group(Some(group)))));
            all.extend(largest_first.map(|yes| (of_pages, LookChange::LargestFirst(Some(yes)))));
            all.extend(sample.map(|sample| (of_pages, LookChange::Sample(Some(sample)))));
            let columns = columns.map(|these| LookChange::Columns { these: Some(these), as_logseq: false });
            all.extend(columns.map(|columns| (of_pages, columns)));
            all.extend(totals.map(|totals| (of_pages, LookChange::Totals(Some(totals)))));
            all.extend(ways.map(|ways| (of_pages, LookChange::Ways(Some(ways)))));
        }
        all
    }

    /// The same after this change, for a search that stands in no block.
    #[must_use]
    pub fn with(&self, of_pages: bool, change: &LookChange) -> Self {
        let mut looks = self.clone();
        let look = if of_pages { &mut looks.pages } else { &mut looks.blocks };
        match change.clone() {
            LookChange::Expression { name, source, .. } => {
                looks.expressions.retain(|e| e.name != name);
                looks.expressions.extend(source.map(|source| crate::Expression { name, source }));
            }
            LookChange::View(view) => look.view = view,
            LookChange::Sort(sort) => look.sort = sort,
            LookChange::Group(group) => look.group = group,
            LookChange::LargestFirst(largest) => look.largest_first = largest,
            LookChange::Sample(sample) => look.sample = sample,
            LookChange::Columns { these, .. } => look.columns = these,
            LookChange::Fields(these) => look.fields = Some(these),
            LookChange::Totals(totals) => look.totals = totals,
            LookChange::Ways(ways) => look.ways = ways,
            LookChange::PagesToo(how) => looks.pages_too = how,
        }
        looks
    }
}

/// Between blanks, but what stands in quotes is one piece; `true`: it is not one that begins with them.
pub fn search_pieces(typed: &str) -> Vec<(&str, bool)> {
    let mut pieces = Vec::new();
    let mut rest = typed.trim_start();
    while !rest.is_empty() {
        let signs = usize::from(rest.starts_with('-'));
        let quoted = rest[signs..].starts_with('"').then(|| rest[signs + 1..].find('"')).flatten();
        let end = match quoted {
            Some(at) => signs + 1 + at + 1,
            None => rest.find(char::is_whitespace).unwrap_or(rest.len()),
        };
        pieces.push((&rest[..end], !rest.starts_with('"')));
        rest = rest[end..].trim_start();
    }
    pieces
}

//! The names in the text of a query. The readers of its languages say which of its words are names; what they can't read,
//! and Datalog, which Logseq runs and Tine mostly doesn't, is looked through here word by word.
use crate::reader::name_at;
use crate::{Asked, Key, simple, tine};
use page::{Day, Field, How, Language, Link, Moment, Patch, PropertyLinks, PropertyName, QueryText, Settings};
use std::ops::Range;

/// In the order of the text, each where it stands: without brackets, quotes and `#`.
pub(crate) fn names_in(text: &str, language: Language, properties: &PropertyLinks) -> Vec<Link> {
    let settings = Settings { properties: properties.clone(), ..Settings::default() };
    // neither the day nor the page in view changes what is a name
    let now = Moment { day: Day::MIN, hour: 0, minute: 0, second: 0 };
    let asked = Asked { now, here: None, settings: &settings };
    let mut found = links(text);
    found.extend(match language {
        Language::Tine => tine::names(text, asked),
        Language::Logseq => simple::names(text, asked).unwrap_or_else(|| word_by_word(text, properties)),
        // it has no words
        Language::Under => vec![],
    });
    found.retain(|link| !link.name.trim().is_empty() && !link.name.contains("<%"));
    // a `[[name]]` is found by its signs too, which say less of it
    found.sort_by_key(|link| (link.at.start, link.at.end, link.how == How::Query));
    found.dedup_by(|a, b| a.at == b.at);
    found
}

/// The places in the text of a query where it names this property, each to say the other name. `None`: one of them can't.
pub fn rename_key(
    query: &QueryText,
    old: &PropertyName,
    new: &PropertyName,
    properties: &PropertyLinks,
) -> Option<Vec<Patch>> {
    let keys = |text: &str| -> Vec<(PropertyName, Range<usize>)> {
        let all = names_in(text, query.language, properties).into_iter().filter(|link| link.how == How::QueryKey);
        all.map(|link| (PropertyName::of(&link.name), link.at)).collect()
    };
    let (mut now, mut text) = (keys(&query.text), query.text.clone());
    let mut patches = Vec::new();
    for (name, at) in now.iter_mut().filter(|(name, _)| name == old) {
        name.clone_from(new);
        patches.push(Patch { part: at.clone(), text: new.as_page().to_owned() });
    }
    patches.iter().rev().for_each(|patch| text.replace_range(patch.part.clone(), &patch.text));
    let said = |keys: Vec<(PropertyName, Range<usize>)>| keys.into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    (patches.is_empty() || said(keys(&text)) == said(now)).then_some(patches)
}

/// Each `[[Name]]`, wherever it stands.
fn links(text: &str) -> Vec<Link> {
    let (mut found, mut at) = (Vec::new(), 0);
    while let Some(from) = text[at..].find("[[").map(|i| at + i) {
        let Some(len) = name_at(&text[from..]) else { break };
        at = from + len;
        found.push(link(text, from + 2..at - 2, How::Query));
    }
    found
}

fn link(text: &str, at: Range<usize>, how: How) -> Link {
    Link { name: text[at.clone()].trim().to_owned(), how, at }
}

/// How the values of this property are names, where a query asks for one.
pub(crate) fn values_of(property: &PropertyName, properties: &PropertyLinks) -> Option<How> {
    match properties.names_in(property)? {
        How::Alias => Some(How::QueryAlias),
        _ => Some(How::Query).filter(|_| !properties.without_links.contains(property)),
    }
}

/// What stands behind the first word of a bracket.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Behind {
    /// Names of pages.
    Pages,
    /// The name of a property, and what is asked of it.
    Property,
    /// A property, or a field that is none.
    SortKey,
    Field,
}

/// For Logseq's simple language, and for Datalog.
pub(crate) fn behind(head: &str) -> Option<Behind> {
    Some(match head {
        "page" | "page-ref" | "namespace" | "tag" | "tags" | "page-tags" => Behind::Pages,
        "property" | "page-property" | "has-property" | "has-page-property" => Behind::Property,
        "sort-by" => Behind::SortKey,
        "group-by" => Behind::Field,
        _ => return None,
    })
}

impl Behind {
    /// How this word behind it is used. `None`: it is no name.
    pub(crate) fn uses(self, word: &str) -> Option<How> {
        let is_property = || matches!(Field::named(word), None | Some(Field::Property(_)));
        match self {
            Behind::Pages => Some(How::Query),
            Behind::Property => Some(How::QueryKey),
            Behind::SortKey => {
                matches!(simple::sort_key(PropertyName::of(word)), Key::Property(_)).then_some(How::QueryKey)
            }
            Behind::Field => is_property().then_some(How::QueryKey),
        }
    }
}

const IN_SMALL_LETTERS: &[&str] = &[":block/name", ":page/name"];

fn word_by_word(query: &str, properties: &PropertyLinks) -> Vec<Link> {
    let mut found = Vec::new();
    // for each bracket that is open: what the words in it name
    let mut open: Vec<Option<Names>> = Vec::new();
    // what the next word names, whatever it stands in
    let mut next = None;
    let mut before = Token::End;
    let mut at = 0;
    loop {
        let (token, end) = token(query, at);
        let word = match &token {
            Token::End => return found,
            Token::Link => None, // found already
            Token::Tag(name) => {
                found.push(link(query, name.clone(), How::Query));
                None
            }
            Token::Open => {
                // `(page x)` and `ref('x')`; in a bracket of another kind it goes on
                let head = head(query, &before, end).map(Names::Behind);
                open.push(head.or_else(|| open.last().copied().flatten()));
                None
            }
            Token::Close => {
                open.pop();
                None
            }
            Token::Quoted(word) | Token::Word(word) => Some(word),
        };
        if let Some(word) = word {
            let said = &query[word.clone()];
            let is_head = matches!(before, Token::Open) && matches!(token, Token::Word(_));
            let named = next.take().map(Names::Values).or_else(|| open.last().copied().flatten().filter(|_| !is_head));
            if IN_SMALL_LETTERS.contains(&said) {
                next = Some(How::QueryInSmallLetters);
            } else if said == ":block/original-name" {
                next = Some(How::Query);
            } else if let Some(named) = named.filter(|_| !said.contains("[[") && !said.starts_with(['?', '_'])) {
                let (key, is_keyword) = (said.trim_start_matches(':'), said.starts_with(':'));
                let how = match named {
                    Names::Behind(head) => head.uses(key),
                    Names::Values(how) => Some(how),
                };
                if let Some(how) = how.filter(|how| *how == How::QueryKey || !is_keyword) {
                    found.push(link(query, word.end - key.len()..word.end, how));
                }
                if let Names::Behind(Behind::Property | Behind::SortKey | Behind::Field) = named {
                    // behind the property stands what it says
                    let values = values_of(&PropertyName::of(key), properties)
                        .filter(|_| named == Names::Behind(Behind::Property));
                    open.last_mut().into_iter().for_each(|names| *names = values.map(Names::Values));
                }
            }
        }
        (before, at) = (token, end);
    }
}

/// What the words in a bracket name.
#[derive(Clone, Copy, PartialEq)]
enum Names {
    Behind(Behind),
    Values(How),
}

enum Token {
    /// `[[Name]]`
    Link,
    /// `#name`
    Tag(Range<usize>),
    Quoted(Range<usize>),
    Word(Range<usize>),
    Open,
    Close,
    End,
}

/// What the words in the bracket that ends at `at` name, if its first word says so, or the one before it.
fn head(query: &str, before: &Token, at: usize) -> Option<Behind> {
    if !query[..at].ends_with('(') {
        return None;
    }
    let of = |word: &Range<usize>| behind(&query[word.clone()].to_ascii_lowercase());
    match (before, token(query, at).0) {
        (Token::Word(word), _) if word.end + 1 == at => of(word),
        (_, Token::Word(word)) => of(&word),
        _ => None,
    }
}

fn token(query: &str, at: usize) -> (Token, usize) {
    let at = at + query[at..].len() - query[at..].trim_start().len();
    let rest = &query[at..];
    let Some(first) = rest.chars().next() else { return (Token::End, at) };
    let until = |from: usize, ends: fn(char) -> bool| query[from..].find(ends).map_or(query.len(), |i| from + i);
    let ends_word = |c: char| c.is_whitespace() || "()[]{}\"',#".contains(c);
    match first {
        '[' if rest.starts_with("[[") => match name_at(rest) {
            Some(len) => (Token::Link, at + len),
            None => (Token::Open, at + 1),
        },
        '#' if rest.starts_with("#[[") => token(query, at + 1),
        '#' => {
            let end = until(at + 1, ends_word);
            if end > at + 1 { (Token::Tag(at + 1..end), end) } else { token(query, at + 1) }
        }
        '"' | '\'' => {
            let end = end_of_quotes(&rest[1..], first).map_or(query.len(), |i| at + 1 + i);
            (Token::Quoted(at + 1..end), (end + 1).min(query.len()))
        }
        '(' | '[' | '{' => (Token::Open, at + 1),
        ')' | ']' | '}' => (Token::Close, at + 1),
        ',' => token(query, at + 1),
        // what is put in only when the query runs
        '<' if rest.starts_with("<%") => token(query, rest.find("%>").map_or(query.len(), |end| at + end + 2)),
        _ => {
            let end = until(at, ends_word);
            (Token::Word(at..end), end)
        }
    }
}

fn end_of_quotes(rest: &str, quote: char) -> Option<usize> {
    let mut is_escaped = false;
    rest.char_indices().find_map(|(i, c)| {
        let ends = c == quote && !is_escaped;
        is_escaped = c == '\\' && !is_escaped;
        ends.then_some(i)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str, language: Language) -> Vec<String> {
        let one = |link: Link| {
            let sign = match link.how {
                How::QueryKey => "*",
                How::QueryInSmallLetters => "_",
                How::QueryAlias => "@",
                _ => "",
            };
            format!("{}{sign}", link.name)
        };
        let lists = vec!["owners".into()];
        let properties = PropertyLinks { lists, ..Settings::default().properties };
        names_in(text, language, &properties).into_iter().map(one).collect()
    }

    #[test]
    fn of_logseq() {
        let table: &[(&str, &[&str])] = &[
            ("(and [[Work]] #a #[[two words]])", &["Work", "a", "two words"]),
            ("(and (page \"My Work\") (namespace Work) (page-tags a b))", &["My Work", "Work", "a", "b"]),
            ("(or (tags [a #b]) (foo (page \"c\")) (page d e) (page f))", &["a", "b", "c", "f"]),
            ("(property status open)", &["status*"]),
            ("(property :kind \"[[Work]]\")", &["kind*", "Work"]),
            ("(property tags Work)", &["tags*", "Work"]),
            ("(and (property owners \"Ada\") (page-property :alias [[Work]]))", &["owners*", "Ada", "alias*", "Work@"]),
            (
                "[:find ?b :where (property ?b :owners \"Ada\") (property ?b :kind \"Ada\")]",
                &["owners*", "Ada", "kind*"],
            ),
            (
                "(and (property priority high) (group-by owners) (group-by page) (sort-by state))",
                &["priority*", "owners*", "state*"],
            ),
            ("(task TODO) \"Work\" Work {:title \"Work\"}", &[]),
            ("(and (sort-by status desc) (sort-by page) (aggregate sum cost))", &["status*", "cost*"]),
            ("(between [[Jan 1st, 2026]] today)", &["Jan 1st, 2026"]),
            ("{:title \"Work\" :query (and [[a [[b]]]] (page x))}", &["a [[b]]", "x"]),
            ("[:find (pull ?b [*]) :where (page-ref ?b \"work\") [?p :block/name \"work\"]]", &["work", "work_"]),
            ("[:find ?b :where (property ?b :status \"open\") [?b :block/marker ?m]]", &["status*"]),
            ("(page <% current page %>)", &[]),
            ("(and (page a) (between [[<% today %>]] today) (page b))", &["a", "b"]),
            ("(page \"it's\") \"open", &["it's"]),
            ("(and (page \"it's\") (page x", &["it's", "x"]),
        ];
        for (text, wanted) in table {
            assert_eq!(said(text, Language::Logseq), *wanted, "{text}");
        }
    }

    #[test]
    fn a_property_gets_another_name() {
        let table: &[(Language, &str, Option<&str>)] = &[
            (
                Language::Logseq,
                "(and (property owner Ada) (property :Owner) (sort-by owner) [[owner]] \"owner\")",
                Some("(and (property lead Ada) (property :lead) (sort-by lead) [[owner]] \"owner\")"),
            ),
            (Language::Logseq, "(task TODO)", Some("(task TODO)")),
            (Language::Tine, "@block and prop('owner') = 'owner'", Some("@block and prop('lead') = 'owner'")),
        ];
        for (language, text, wanted) in table {
            let query = QueryText::alone(text, *language);
            let (old, new) = ("owner".into(), "lead".into());
            let patches = rename_key(&query, &old, &new, &Settings::default().properties);
            let other = patches.map(|all| {
                let mut text = query.text.clone();
                all.iter().rev().for_each(|patch| text.replace_range(patch.part.clone(), &patch.text));
                text
            });
            assert_eq!(other.as_deref(), *wanted);
        }
    }

    #[test]
    fn of_tine() {
        let table: &[(&str, &[&str])] = &[
            ("@block and ref('Work') and prop('cost') > 100 and #a and tag('b')", &["Work", "cost*", "a", "b"]),
            ("@block and page.name = 'Work' and page.namespace != \"Shed\"", &["Work", "Shed"]),
            ("@page name in ('Work', [[far]]) or near('x', 2)", &["Work", "far", "x"]),
            ("@page name like 'Work%' and name > 'Work'", &[]),
            ("@block and content = 'Work' and task = 'TODO' and prop('kind') = 'Work'", &["kind*"]),
            ("@page page_prop('tags') = 'a' and any(page_prop('tags'), value = 'b')", &["tags*", "a", "tags*", "b"]),
            (
                "@block and prop('owners') in ('Ada', [[Eve]]) and page_prop('alias') = 'Work'",
                &["owners*", "Ada", "Eve", "alias*", "Work@"],
            ),
            ("@page any(links, name = 'a') and none(blocks, ref('b'))", &["a", "b"]),
            ("@block and off(page.name = 'a') and page.name = 'b'", &["a", "b"]),
            ("@block and page.name = 'it''s'", &["it's"]),
            ("@block and page.name = '<% current page %>'", &[]),
            // not whole, or wrong
            ("@block and nonsense(1) and page.name = 'a' and (page.name = 'b'", &["a", "b"]),
            ("page.name = 'a' {:title \"Work\"}", &["a"]),
            ("@block and page.name = 'a' and page.name = 'b", &["a"]),
        ];
        for (text, wanted) in table {
            assert_eq!(said(text, Language::Tine), *wanted, "{text}");
        }
    }
}

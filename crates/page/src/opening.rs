//! What somebody has begun to write before the cursor and could choose from a list (chapter 02, Completion menus).
use crate::links::{Value, value_of};
use crate::meaning::{Standing, standing};
use crate::{Kind, MarkKind, PropertyLinks, PropertyName, head, meaning, paint};
use lsdoc::Thing;
use rules::Block;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Opens {
    /// `[[`
    Page,
    /// `#`, also `#[[`
    Tag,
    /// `((`
    Block,
    /// Behind the signs that begin a code block, in Org also `#+BEGIN_SRC `.
    Language,
    /// `<` where a line begins.
    Box,
    /// `<%`
    Placeholder,
    /// `::` where a line begins; in Org `:` between `:PROPERTIES:` and `:END:`, and `#+` at the head of a page.
    Property,
    /// Behind `name::`, in Org `:name:` or `#+name:`; one thing of several, if they are names or links.
    Value,
    /// `/` where a word begins: something to do.
    Command,
}

/// Something is open before the cursor. All places are in the block's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    pub what: Opens,
    /// What is chosen comes in place of this: signs, words, and the signs that close it, if they stand there.
    pub whole: Range<usize>,
    /// The words between the signs, also those behind the cursor.
    pub words: Range<usize>,
    /// The property whose value it is.
    pub of: Option<Range<usize>>,
}

/// So far from the cursor, in bytes, nobody is still writing a name.
const LONGEST: usize = 200;

/// How it was opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// As one writes: only where nothing says that these letters are something else.
    Letters,
    /// He has asked for it outright; so what only looks like the beginning of a formula, as `$HOME`, doesn't count.
    Command,
}

/// Is called at each letter, so it reads the text only if the signs are there.
pub fn opening(block: &Block, kind: Kind, at: usize, by: By, properties: &PropertyLinks) -> Option<Opening> {
    let text = block.text();
    let from = text[..at].rfind('\n').map_or(0, |n| n + 1);
    let to = text[at..].find('\n').map_or(text.len(), |n| at + n);
    let line = Line { block, kind, text, from, at, to, properties };
    if let Some(found) = line.source().filter(|_| kind == Kind::Org) {
        let is_within = |c: &crate::Code| c.lines.start < from && from <= c.lines.end;
        return (!meaning(block, kind).code.iter().any(is_within)).then_some(found);
    }
    if let Some(found) = line.language() {
        let begins = |c: &crate::Code| from <= c.lines.start && c.lines.start <= found.whole.start;
        return meaning(block, kind).code.iter().any(begins).then_some(found);
    }
    let links = [line.brackets(), line.block(), line.between("<%", "%>", Opens::Placeholder)];
    let last = links.into_iter().flatten().max_by_key(|found| found.whole.start);
    let found = last
        .or_else(|| line.tag().filter(|f| kind == Kind::Markdown || !text[f.whole.start..].starts_with("#+")))
        .or_else(|| line.boxed())
        .or_else(|| {
            if kind == Kind::Org { line.property_in_org() } else { line.property().or_else(|| line.in_front_matter()) }
        })
        .or_else(|| line.command())?;
    (at - found.whole.start <= LONGEST && may_open(block, kind, at, by)).then_some(found)
}

/// The line with the cursor.
struct Line<'a> {
    block: &'a Block,
    kind: Kind,
    text: &'a str,
    from: usize,
    at: usize,
    to: usize,
    properties: &'a PropertyLinks,
}

impl Line<'_> {
    fn between(&self, open: &str, close: &str, what: Opens) -> Option<Opening> {
        let signs = self.from + self.text[self.from..self.at].rfind(open)?;
        let words = signs + open.len();
        if self.text[words..self.at].contains(close) {
            return None;
        }
        let behind = &self.text[self.at..self.to];
        let end = behind.find(close).filter(|c| !behind[..*c].contains(open)).map(|c| self.at + c);
        let whole = signs..end.map_or(self.at, |end| end + close.len());
        Some(Opening { what, whole, words: words..end.unwrap_or(self.at), of: None })
    }

    fn brackets(&self) -> Option<Opening> {
        let mut found = self.between("[[", "]]", Opens::Page)?;
        if self.text[found.words.clone()].contains("][") {
            return None; // in Org, with words of its own
        }
        let before = &self.text[self.from..found.whole.start];
        if before.ends_with('#') && may_begin_tag(&before[..before.len() - 1]) {
            found.what = Opens::Tag;
            found.whole.start -= 1;
        }
        Some(found)
    }

    /// `((a+b)*c` is none.
    fn block(&self) -> Option<Opening> {
        self.between("((", "))", Opens::Block).filter(|f| !self.text[f.words.start..self.at].contains(')'))
    }

    fn tag(&self) -> Option<Opening> {
        let signs = self.from + self.text[self.from..self.at].rfind('#')?;
        let ends = |c: char| c.is_whitespace() || ",;!?\"'()[]{}".contains(c);
        if !may_begin_tag(&self.text[self.from..signs]) || self.text[signs + 1..self.at].contains(ends) {
            return None;
        }
        let end = self.text[self.at..self.to].find(|c| ends(c) || c == '#').map_or(self.to, |n| self.at + n);
        Some(Opening { what: Opens::Tag, whole: signs..end, words: signs + 1..end, of: None })
    }

    /// Alone in its line, but for blanks.
    fn alone(&self, signs: &str, what: Opens) -> Option<Opening> {
        let line = &self.text[self.from..self.to];
        let whole = self.from + line.len() - line.trim_start().len()..self.from + line.trim_end().len();
        let said = self.text.get(whole.clone())?.strip_prefix(signs)?;
        let words = whole.end - said.len()..whole.end;
        (words.start <= self.at && self.at <= words.end).then_some(Opening { what, whole, words, of: None })
    }

    fn property_in_org(&self) -> Option<Opening> {
        let line = &self.text[self.from..self.to];
        let begins = self.from + line.len() - line.trim_start().len();
        let sign = if self.is_in_drawer() {
            ":"
        } else if self.block.is_head() {
            "#+"
        } else {
            return None;
        };
        let name = begins + sign.len();
        let said = self.text[begins..self.to].strip_prefix(sign).filter(|_| name <= self.at)?;
        let end = name + said.find(|c: char| c == ':' || c.is_whitespace()).unwrap_or(said.len());
        let is_closed = self.text[end..self.to].starts_with(':');
        if is_closed && end < self.at {
            return Some(self.value(name..end, end));
        }
        let is_name = self.at <= end && !["begin_", "end_"].iter().any(|b| said.to_ascii_lowercase().starts_with(b));
        let whole = begins..end + usize::from(is_closed);
        is_name.then_some(Opening { what: Opens::Property, whole, words: name..end, of: None })
    }

    /// Between `:PROPERTIES:` and `:END:`, also while the line is half written and so the parser sees no property there, and
    /// while `:END:` is missing.
    fn is_in_drawer(&self) -> bool {
        let said = meaning(self.block, self.kind);
        let is_named = |s: &Standing| {
            let name = self.text.get(s.span.start..s.body.start).unwrap_or_default();
            s.thing == Thing::Drawer && !s.is_closed && name.trim().eq_ignore_ascii_case(":PROPERTIES:")
        };
        said.drawers
            .iter()
            .chain(&said.broken)
            .any(|d| d.inside(self.from).is_some_and(|inside| inside.start < self.from))
            || standing(self.block, self.kind, self.from, &[Thing::Drawer]).iter().any(is_named)
    }

    fn property(&self) -> Option<Opening> {
        if let Some(found) = self.alone("::", Opens::Property) {
            return (!self.text[found.words.clone()].contains(':')).then_some(found);
        }
        let line = &self.text[self.from..self.to];
        let name = line.find("::").filter(|n| *n > 0 && self.from + n + 2 <= self.at)?;
        // else these are words with `::` in them
        let is_here = |p: &crate::Property| p.line.start <= self.from && self.from <= p.line.end;
        meaning(self.block, self.kind).properties.iter().find(|p| is_here(p))?;
        Some(self.value(self.from..self.from + name, self.from + name + 1))
    }

    /// Behind `name:` between two lines `---`, where a page begins; the second may be missing yet.
    fn in_front_matter(&self) -> Option<Opening> {
        let name = head::name_in_front(self.block, self.at)?;
        Some(self.value(name.clone(), name.end))
    }

    /// Behind the name of a property and this sign.
    fn value(&self, of: Range<usize>, sign: usize) -> Opening {
        let said = sign + 1;
        // of several things only the one with the cursor
        let name = PropertyName::of(self.text[of.clone()].trim());
        let is_list = matches!(value_of(&name, "", self.properties), Value::Names(_));
        let is_link = |before: &str| {
            before.ends_with("]]") || before.rsplit([' ', ',', '，']).next().is_some_and(|w| w.starts_with('#'))
        };
        let ends = |comma: &usize| is_list || is_link(self.text[said..*comma].trim_end());
        let commas = self.text[said..self.to].match_indices([',', '，']).map(|(n, _)| said + n).filter(ends);
        let (mut sign, mut from, mut to) = (sign, said, self.to);
        for comma in commas {
            if comma < self.at {
                sign = comma;
                from = comma + self.text[comma..].chars().next().map_or(1, char::len_utf8);
            } else {
                to = to.min(comma);
            }
        }
        let part = &self.text[from..to];
        let from = (from + part.len() - part.trim_start().len()).min(self.at);
        let to = (from + self.text[from..to].trim_end().len()).max(self.at);
        Opening { what: Opens::Value, whole: sign..to, words: from..to, of: Some(of) }
    }

    /// Its words are those before the cursor alone: what stands behind belongs to the text.
    fn command(&self) -> Option<Opening> {
        let signs = self.from + self.text[self.from..self.at].rfind('/')?;
        let said = &self.text[signs + 1..self.at];
        let may_begin = self.text[self.from..signs].chars().next_back().is_none_or(char::is_whitespace);
        let are_words = said.split(' ').all(|word| !word.is_empty() && word.chars().all(char::is_alphanumeric));
        let found = Opening { what: Opens::Command, whole: signs..self.at, words: signs + 1..self.at, of: None };
        (may_begin && (said.is_empty() || are_words)).then_some(found)
    }

    fn boxed(&self) -> Option<Opening> {
        self.alone("<", Opens::Box).filter(|f| self.text[f.words.clone()].chars().all(char::is_alphabetic))
    }

    fn language(&self) -> Option<Opening> {
        let found = ["```", "~~~"].iter().find_map(|signs| self.alone(signs, Opens::Language))?;
        is_language(&self.text[found.words.clone()]).then_some(found)
    }

    /// Org's own form of the same.
    fn source(&self) -> Option<Opening> {
        const SIGNS: &str = "#+BEGIN_SRC ";
        let line = &self.text[self.from..self.to];
        let begins = self.from + line.len() - line.trim_start().len();
        let words = begins + SIGNS.len();
        let is_begun = self.text.get(begins..words)?.eq_ignore_ascii_case(SIGNS) && words <= self.at;
        let found = Opening { what: Opens::Language, whole: begins..self.to, words: words..self.to, of: None };
        (is_begun && is_language(&self.text[words..self.to])).then_some(found)
    }
}

fn is_language(word: &str) -> bool {
    !word.contains(|c: char| c.is_whitespace() || "`~".contains(c))
}

fn may_begin_tag(before: &str) -> bool {
    before.chars().next_back().is_none_or(|c| c.is_whitespace() || "([{,;\"'".contains(c))
}

/// Not in code, in a formula or in an address.
pub(crate) fn is_plain(block: &Block, kind: Kind, at: usize) -> bool {
    may_open(block, kind, at, By::Letters)
}
fn may_open(block: &Block, kind: Kind, at: usize, by: By) -> bool {
    const BEGUN: &[Thing] = &[Thing::CodeBlock, Thing::Raw, Thing::Formula, Thing::FormulaBlock, Thing::Environment];
    let text = block.text();
    // one of more than that is drawn as it is
    text.len() <= paint::LONGEST
        && !standing(block, kind, at, BEGUN).iter().any(|s| match s.thing {
            Thing::CodeBlock | Thing::Raw | Thing::FormulaBlock | Thing::Environment => true,
            Thing::Code | Thing::Address => s.is_closed,
            Thing::Formula => s.is_closed || by == By::Letters && is_meant(text, s),
            Thing::Box | Thing::Link | Thing::Reference | Thing::Macro | Thing::Comment | Thing::Drawer => false,
        })
}

/// What these signs begin, nothing closes yet, and the same signs are used otherwise: `a = b`, `$5`. So they count only with
/// something right behind them, and no number behind a `$` (Q-UNCLOSED-FORMULA).
fn is_meant(text: &str, begun: &Standing) -> bool {
    let signs = &text[begun.span.start..begun.body.start];
    let behind = text[begun.body.start..].chars().next();
    signs.len() > 1 || behind.is_some_and(|c| !(c.is_whitespace() || signs == "$" && c.is_ascii_digit()))
}

/// The arrow or dash in plain signs that ends here, and the real one, if it stands in running text: not in code, a formula, a
/// name or an address, also in one that is begun and has no end yet.
pub fn sign_typed(block: &Block, kind: Kind, end: usize) -> Option<(Range<usize>, char)> {
    const BEGUN: &[Thing] = &[
        Thing::Code,
        Thing::CodeBlock,
        Thing::Raw,
        Thing::Formula,
        Thing::FormulaBlock,
        Thing::Environment,
        Thing::Link,
        Thing::Address,
        Thing::Macro,
    ];
    let text = block.text();
    let is_typed = |m: &paint::Mark| if let MarkKind::Typed(sign) = m.kind { Some((m.from..m.to, sign)) } else { None };
    let marks = paint::paint(block, kind);
    let (part, sign) = marks.iter().filter(|m| m.to == end).find_map(is_typed)?;
    let around = standing(block, kind, part.start, BEGUN);
    let is_within = |s: &Standing| BEGUN.contains(&s.thing) && (s.is_closed || is_meant(text, s));
    (!around.iter().any(is_within)).then_some((part, sign))
}

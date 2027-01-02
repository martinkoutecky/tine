//! What a place of a text stands in, closed or only begun.
//!
//! A thing that has an opening and a closing sign is always written unclosed first, and then the parser
//! rightly sees none. What is begun is not read by a second grammar: the text up to the place is parsed
//! once more with the missing sign put behind it, and what then begins before the place and ends behind
//! it is begun there. So both answers come from the same rules, and a change of these changes both.

use crate::projection::{Block, Inline, ListItem, Span, Url};
use std::collections::HashSet;

/// A thing with signs around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    /// Within a line.
    Code,
    /// Between two fences, `#+BEGIN_SRC` or `#+BEGIN_EXAMPLE`.
    CodeBlock,
    /// `#+BEGIN_EXPORT`, `#+BEGIN_COMMENT`: written for others, or for nobody.
    Raw,
    /// Within a sentence, whatever its signs are.
    Formula,
    /// `$$` that begins a line.
    FormulaBlock,
    /// `\begin{name}`. The parser lets one that nothing closes go to the end of its input.
    Environment,
    /// Any other `#+BEGIN_NAME`, also a quote.
    Box,
    /// To a page: `[[name]]`, also with words of its own.
    Link,
    /// `((id))`, also with words of its own.
    Reference,
    /// A link to anything else, with its words.
    Address,
    Macro,
    /// `<!-- … -->` that begins a line.
    Comment,
    /// `:NAME:`, also `:PROPERTIES:` with lines in it that are no properties.
    Drawer,
}

impl Thing {
    fn is_within_line(self) -> bool {
        use Thing::{Address, Code, Formula, Link, Macro, Reference};
        matches!(self, Code | Formula | Link | Reference | Address | Macro)
    }
}

/// One that a place stands in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    pub thing: Thing,
    /// From its first sign through its last, without blank lines behind it; to the end of the text if nothing closes it.
    pub span: Span,
    /// Between the signs; of one on lines of its own, its lines between the first and the last.
    pub body: Span,
    pub is_closed: bool,
}

/// What a walk through parsed blocks meets.
#[derive(Clone, Copy)]
pub enum Met<'a> {
    Block(&'a Block),
    /// A part within a line.
    Words(&'a Inline),
}

/// Every block and every part within a line, in the order of the text, also what stands in another: in a
/// list, a quote or a table, in italics, in the words of a link.
pub fn walk<'a>(blocks: &'a [Block], meet: &mut dyn FnMut(Met<'a>)) {
    for block in blocks {
        meet(Met::Block(block));
        match block {
            Block::Paragraph { inline, .. }
            | Block::Heading { inline, .. }
            | Block::Bullet { inline, .. }
            | Block::FootnoteDef { inline, .. } => walk_words(inline, meet),
            Block::Quote { children, .. } | Block::Custom { children, .. } => walk(children, meet),
            Block::List { items, .. } => items.iter().for_each(|item| walk_item(item, meet)),
            Block::Table { header, rows, .. } => {
                header
                    .iter()
                    .chain(rows)
                    .flatten()
                    .for_each(|cell| walk_words(cell, meet));
            }
            _ => {}
        }
    }
}

fn walk_item<'a>(item: &'a ListItem, meet: &mut dyn FnMut(Met<'a>)) {
    walk_words(&item.name, meet);
    walk(&item.content, meet);
    item.items.iter().for_each(|below| walk_item(below, meet));
}

fn walk_words<'a>(words: &'a [Inline], meet: &mut dyn FnMut(Met<'a>)) {
    for inline in words {
        meet(Met::Words(inline));
        match inline {
            Inline::Emphasis { children, .. }
            | Inline::Subscript { children, .. }
            | Inline::Superscript { children, .. } => walk_words(children, meet),
            Inline::Link { label, .. } => walk_words(label, meet),
            _ => {}
        }
    }
}

/// What the place `at` of `input` stands in, the outermost first: behind an opening sign and before the closing one, or the
/// end if there is none. `read`: the blocks of `input`, as [`crate::parse_with_source_parts`] gives them. Of the things in
/// `begun` also one that nothing closes.
///
/// For them a parse for each kind of sign that stands before the place and belongs to nothing closed; none if there is no
/// such sign.
pub fn standing(
    input: &str,
    format: &str,
    at: usize,
    read: &[Block],
    begun: &[Thing],
) -> Vec<Standing> {
    let all = things(input, read);
    let is_around = |s: &Standing| s.span.0 < at && (at < s.span.1 || !s.is_closed);
    let mut found: Vec<Standing> = all.iter().filter(|s| is_around(s)).copied().collect();
    let over: Vec<&Standing> = all
        .iter()
        .filter(|s| s.span.1 <= at && s.is_closed)
        .collect();
    for close in closings(input, at, &over, begun) {
        let tried = [&input[..close.at], &close.signs].concat();
        for new in things(&tried, &crate::parse_with_source_parts(&tried, format)) {
            let is_known = |s: &Standing| s.span.0 == new.span.0 && s.thing == new.thing;
            if close.of.contains(&new.thing)
                && begun.contains(&new.thing)
                && is_around(&new)
                && !found.iter().any(is_known)
            {
                let body = Span(new.body.0.min(input.len()), input.len());
                found.push(Standing {
                    thing: new.thing,
                    span: Span(new.span.0, input.len()),
                    body,
                    is_closed: false,
                });
            }
        }
    }
    // a fence is no sign of code within a line, nor is the second `$` of two; and in code, or in what is closed within a
    // line, nothing else is begun
    let hides = |s: &Standing, new: &Standing| {
        let is_later = s.span.0 < new.span.0 || s.span.0 == new.span.0 && s.body.0 > new.body.0;
        let is_shut = !matches!(s.thing, Thing::Box | Thing::Drawer)
            && (s.is_closed || !s.thing.is_within_line());
        is_later && (new.span.0 < s.body.0 && s.thing != Thing::Address || is_shut)
    };
    let all = found.clone();
    found.retain(|new| new.is_closed || !all.iter().any(|s| hides(s, new)));
    found.sort_by_key(|s| (s.span.0, std::cmp::Reverse(s.span.1)));
    found
}

impl Standing {
    /// The signs that close it, as its line of `input` opens it: for one on lines of its own, and `None` for any other.
    pub fn closes(&self, input: &str) -> Option<String> {
        let said = input.get(self.span.0..)?;
        let name = |end: &[char]| said.split(end).next().unwrap_or_default();
        match self.thing {
            Thing::CodeBlock | Thing::Raw | Thing::Box if said.starts_with("#+") => Some(format!(
                "#+END_{}",
                name(&[' ', '\t', '\n', '\r'])
                    .get(8..)?
                    .to_ascii_uppercase()
            )),
            Thing::CodeBlock => said.get(..3).map(str::to_owned),
            Thing::FormulaBlock => Some("$$".to_owned()),
            Thing::Environment => Some(format!("\\end{{{}}}", name(&['}']).split_once('{')?.1)),
            Thing::Comment => Some("-->".to_owned()),
            Thing::Drawer => Some(":END:".to_owned()),
            _ => None,
        }
    }
}

/// Which places of a text lie in one of these things.
struct Covered(Vec<(usize, usize)>);

impl Covered {
    fn by<'a>(things: impl Iterator<Item = &'a &'a Standing>) -> Self {
        let mut all: Vec<(usize, usize)> = things.map(|s| (s.span.0, s.span.1)).collect();
        all.sort_unstable();
        let mut end = 0;
        for (_, to) in &mut all {
            end = end.max(*to);
            *to = end; // the furthest of all that begin up to here
        }
        Covered(all)
    }
    fn has(&self, place: usize) -> bool {
        let before = self.0.partition_point(|(from, _)| *from <= place);
        before > 0 && place < self.0[before - 1].1
    }
}

/// Signs that would close something, put in the place of all that stands behind `at`.
struct Close {
    at: usize,
    signs: String,
    of: &'static [Thing],
}

/// The signs within a line: what opens, what is put behind the text to close it, and what it is then.
const SIGNS: [(&str, &str, &[Thing]); 13] = [
    ("`", "x`", &[Thing::Code]),
    ("``", "x``", &[Thing::Code]),
    ("~", "x~", &[Thing::Code]),
    ("=", "x=", &[Thing::Code]),
    ("$", "x$", &[Thing::Formula]),
    ("$$", "x$$", &[Thing::Formula, Thing::FormulaBlock]),
    ("\\(", "x\\)", &[Thing::Formula]),
    ("\\[", "x\\]", &[Thing::Formula]),
    (
        "[[",
        "x]]",
        &[Thing::Link, Thing::Reference, Thing::Address],
    ),
    ("((", "x))", &[Thing::Reference]),
    ("{{", "x}}", &[Thing::Macro]),
    ("](", "x)", &[Thing::Address]),
    ("<!--", "-->", &[Thing::Comment]),
];

/// `over`: what is closed before the place.
fn closings(input: &str, at: usize, over: &[&Standing], begun: &[Thing]) -> Vec<Close> {
    let lines = Covered::by(
        over.iter()
            .filter(|s| s.thing != Thing::Box && !s.thing.is_within_line()),
    );
    let words = Covered::by(over.iter().filter(|s| s.thing.is_within_line()));
    let boxes: HashSet<usize> = over
        .iter()
        .filter(|s| s.thing == Thing::Box)
        .map(|s| s.span.0)
        .collect();
    // the signs of a thing that is closed open no other one. But a box may hold one that is begun; and what begins a line can
    // begin something on lines of its own, which comes before all that lies within lines
    let begins_line = |sign: usize| {
        let line = input[..sign].rfind('\n').map_or(0, |end| end + 1);
        !input[line..sign].contains(char::is_alphanumeric)
    };
    let is_free = |sign: usize| {
        !boxes.contains(&sign) && !lines.has(sign) && (!words.has(sign) || begins_line(sign))
    };
    let is_wanted = |of: &[Thing]| of.iter().any(|thing| begun.contains(thing));
    let has = |signs: &str| {
        input[..at]
            .match_indices(signs)
            .any(|(sign, _)| is_free(sign))
    };
    let within = SIGNS
        .iter()
        .filter(|(opens, _, of)| is_wanted(of) && has(opens));
    let mut found: Vec<Close> = within
        .map(|(_, closes, of)| Close {
            at,
            signs: (*closes).to_owned(),
            of,
        })
        .collect();

    // those on lines of their own, each by a line that stands as far in as the one that opens it
    const FENCED: &[Thing] = &[Thing::CodeBlock];
    const NAMED: &[Thing] = &[Thing::CodeBlock, Thing::Raw, Thing::Box];
    const DRAWER: &[Thing] = &[Thing::Drawer];
    if !(is_wanted(NAMED) || is_wanted(DRAWER)) {
        return found;
    }
    let mut begun_lines: Vec<(String, &'static [Thing])> = Vec::new();
    let mut ends: Vec<String> = Vec::new();
    let mut from = 0;
    for line in input[..at].split('\n') {
        let signs = line.find(['`', '~', '#', ':']).unwrap_or(line.len());
        // the bullet of a list and the like stand in the first line alone
        let inset = || {
            line[..signs]
                .chars()
                .map(|c| if matches!(c, '>' | '\t') { c } else { ' ' })
                .collect::<String>()
        };
        let said = &line[signs..];
        if said.is_empty() || !is_free(from + signs) {
        } else if said.starts_with("```") || said.starts_with("~~~") {
            begun_lines.push((format!("\n{}{}", inset(), &said[..3]), FENCED));
        } else if said
            .get(..8)
            .is_some_and(|begins| begins.eq_ignore_ascii_case("#+BEGIN_"))
        {
            let whole = input[from + signs + 8..]
                .split(char::is_whitespace)
                .next()
                .unwrap_or_default();
            ends.push(format!("\n{}#+END_{whole}", inset()));
        } else if said.starts_with(':')
            && said.trim_end().len() > 1
            && said.trim_end().ends_with(':')
        {
            begun_lines.push((format!("\n{}:END:", inset()), DRAWER));
        }
        from += line.len() + 1;
    }
    // all in one, the innermost first: an end that nothing begins is text
    ends.reverse();
    let mut names = HashSet::new();
    ends.retain(|end| names.insert(end.clone()));
    if !ends.is_empty() {
        begun_lines.push((ends.concat(), NAMED));
    }
    // and each alone: one that is a word in the code of another would end what that stands in
    if ends.len() > 1 {
        begun_lines.extend(ends.into_iter().map(|end| (end, NAMED)));
    }
    let end = at + input[at..].find('\n').unwrap_or(input.len() - at);
    for (signs, of) in begun_lines {
        if is_wanted(of) && !found.iter().any(|f| f.signs == signs) {
            found.push(Close { at: end, signs, of });
        }
    }
    found
}

/// All that have signs, in the order of the text.
fn things(input: &str, blocks: &[Block]) -> Vec<Standing> {
    let mut found = Vec::new();
    walk(blocks, &mut |met| match met {
        Met::Words(inline) => found.extend(of_words(input, inline)),
        Met::Block(block) => of_block(input, block, &mut found),
    });
    found
}

fn of_words(input: &str, inline: &Inline) -> Option<Standing> {
    let (thing, span) = match inline {
        Inline::Code { span, .. } | Inline::Verbatim { span, .. } => (Thing::Code, (*span)?),
        Inline::Latex { span, .. } => (Thing::Formula, (*span)?),
        Inline::Macro { span, .. } => (Thing::Macro, (*span)?),
        Inline::NestedLink { span, .. } => (Thing::Link, (*span)?),
        Inline::Link { url, span, .. } => {
            let thing = match url {
                Url::PageRef { .. } => Thing::Link,
                Url::BlockRef { .. } => Thing::Reference,
                Url::Complex {
                    protocol: Some(protocol),
                    ..
                } if protocol == "id" => Thing::Reference,
                // Org's own form, with words or without
                Url::Search { .. } if input.get(span.as_ref()?.0..)?.starts_with("[[") => {
                    Thing::Link
                }
                _ => Thing::Address,
            };
            (thing, (*span)?)
        }
        _ => return None,
    };
    let said = input.get(span.0..span.1)?;
    const OPENS: [&str; 11] = [
        "[[", "((", "{{", "$$", "\\(", "\\[", "``", "`", "$", "~", "=",
    ];
    let opens = OPENS
        .iter()
        .find(|signs| said.starts_with(**signs))
        .map_or(1, |signs| signs.len());
    let body = Span(
        span.0 + opens,
        span.1.saturating_sub(opens.min(2)).max(span.0 + opens),
    );
    Some(Standing {
        thing,
        span,
        body,
        is_closed: true,
    })
}

fn of_block(input: &str, block: &Block, found: &mut Vec<Standing>) {
    let mut add = |thing, span: Span, body: Option<Span>, is_closed| {
        let Some(said) = input.get(span.0..span.1) else {
            return;
        };
        let span = Span(
            span.0 + said.len() - said.trim_start().len(),
            span.0 + said.trim_end().len(),
        );
        // its lines between the first and the last
        let lines = || {
            let said = &input[span.0..span.1.max(span.0)];
            let from = said.find('\n').map_or(span.1, |end| span.0 + end + 1);
            Span(
                from,
                said.rfind('\n')
                    .map_or(from, |end| (span.0 + end + 1).max(from)),
            )
        };
        // what stands in a quote of Org with a drawer has its places counted in that quote: unknown here
        let is_there = match thing {
            Thing::CodeBlock => ["```", "~~~", "#+"]
                .iter()
                .any(|sign| said.trim_start().starts_with(sign)),
            Thing::Raw | Thing::Box => said.trim_start().starts_with("#+"),
            _ => true,
        };
        if is_there && span.0 < span.1 {
            found.push(Standing {
                thing,
                span,
                body: body.unwrap_or_else(lines),
                is_closed,
            });
        }
    };
    match block {
        // Org's lines with a `:` before them are an example without signs around it
        Block::Example {
            span: Some(span), ..
        } if input
            .get(span.0..span.1)
            .is_some_and(|said| !said.trim_start().starts_with("#+")) => {}
        Block::Src {
            span: Some(span),
            literal,
            ..
        }
        | Block::Example {
            span: Some(span),
            literal,
            ..
        } => {
            add(
                Thing::CodeBlock,
                *span,
                literal.as_ref().map(|l| l.body),
                true,
            );
        }
        Block::Export {
            span: Some(span),
            literal,
            ..
        }
        | Block::CommentBlock {
            span: Some(span),
            literal,
            ..
        } => {
            add(Thing::Raw, *span, literal.as_ref().map(|l| l.body), true);
        }
        Block::Custom {
            span: Some(span),
            literal,
            ..
        } => {
            add(Thing::Box, *span, literal.as_ref().map(|l| l.body), true);
        }
        // one with `>` has no signs at its end
        Block::Quote {
            span: Some(span),
            literal,
            ..
        } if input
            .get(span.0..span.1)
            .is_some_and(|said| said.trim_start().starts_with("#+")) =>
        {
            add(Thing::Box, *span, literal.as_ref().map(|l| l.body), true);
        }
        Block::DisplayedMath {
            text,
            span: Some(span),
            literal,
        } => {
            let body = || {
                let from = span.0 + input.get(span.0..span.1)?.find("$$")? + 2;
                Some(Span(from, (from + text.len()).min(span.1)))
            };
            add(
                Thing::FormulaBlock,
                *span,
                literal.as_ref().map(|l| l.body).or_else(body),
                true,
            );
        }
        Block::LatexEnv {
            name,
            span: Some(span),
            ..
        } => {
            let Some(said) = input.get(span.0..span.1).map(str::trim_end) else {
                return;
            };
            let end = format!("\\end{{{name}}}");
            let close = said.len().checked_sub(end.len()).filter(|at| {
                said.get(*at..)
                    .is_some_and(|last| last.eq_ignore_ascii_case(&end))
            });
            let opens = said.find('}').map_or(said.len(), |sign| sign + 1);
            let body = Span(span.0 + opens, close.map_or(span.1, |close| span.0 + close));
            match close {
                Some(_) => add(Thing::Environment, *span, Some(body), true),
                None => add(Thing::Environment, *span, Some(body), false),
            }
        }
        Block::RawHtml {
            span: Some(span), ..
        } => {
            let said = input.get(span.0..span.1).unwrap_or_default();
            if said.trim_start().starts_with("<!--") {
                let (from, to) = (
                    said.find("<!--").map_or(0, |at| at + 4),
                    said.rfind("-->").unwrap_or(said.len()),
                );
                add(
                    Thing::Comment,
                    *span,
                    Some(Span(span.0 + from, span.0 + to.max(from))),
                    true,
                );
            }
        }
        Block::Drawer {
            span: Some(span),
            open: Some(open),
            close: Some(close),
            ..
        } => {
            add(Thing::Drawer, *span, Some(Span(open.1, close.0)), true);
        }
        Block::Properties { drawers, .. } => {
            for drawer in drawers {
                let (open, close) = (drawer.open, drawer.close);
                add(
                    Thing::Drawer,
                    Span(open.0, close.1),
                    Some(Span(open.1, close.0)),
                    true,
                );
            }
        }
        _ => {}
    }
}

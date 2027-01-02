//! A block of a Markdown page as an Org page says it, and the other way (chapter 13).
//!
//! What has a form in the other language gets it: properties, headings, code, lists, tables, formatting, links. What has none
//! stays as it is written; no word is lost.
use crate::format::link_signs;
use crate::lines::is_in_quote;
use crate::meaning::meaning;
use crate::paint::paint;
use crate::reference::id_in_name;
use crate::{Kind, Mark, MarkKind, Patch, PropertyName, is_address, picture_type, set_property};
use rules::{Block, BlockId, Stamp};
use std::ops::Range;

/// Changes to be made one after the other, each list on the text that the one before it has left.
pub fn in_kind(block: &Block, from: Kind, to: Kind) -> Vec<Vec<Patch>> {
    if from == to {
        return vec![];
    }
    let mut now = Rewritten { text: block.text().to_owned(), steps: vec![] };
    let level = meaning(block, from).heading.map(|l| l.to_string());
    let said = meaning(block, from).value(&PropertyName::HEADING).map(str::to_owned);
    let said = said.filter(|l| from == Kind::Org && matches!(l.as_bytes(), [b'1'..=b'6']));
    if said.is_some() {
        now.take(set_property(&now.block(), from, &PropertyName::HEADING, None));
    }
    now.take(patches(&now.block(), from, to));
    if let (Kind::Org, Some(level)) = (to, level) {
        now.take(set_property(&now.block(), to, &PropertyName::HEADING, Some(&level)));
    }
    if let Some(level) = said {
        let signs = "#".repeat(level.parse().unwrap_or(1));
        now.take(vec![put(0, &format!("{signs} "))]);
    }
    now.steps
}

/// The whole text, for a block that is new there.
pub fn text_in_kind(text: &str, from: Kind, to: Kind) -> String {
    let mut now = Rewritten { text: text.to_owned(), steps: vec![] };
    let steps = in_kind(&now.block(), from, to);
    steps.into_iter().for_each(|step| now.take(step));
    now.text
}

struct Rewritten {
    text: String,
    steps: Vec<Vec<Patch>>,
}

impl Rewritten {
    fn block(&self) -> Block {
        Block::new(BlockId(Stamp::new(0, 0)), 0, self.text.clone(), Stamp::new(0, 0))
    }
    fn take(&mut self, step: Vec<Patch>) {
        for patch in step.iter().rev() {
            self.text.replace_range(patch.part.clone(), &patch.text);
        }
        if !step.is_empty() {
            self.steps.push(step);
        }
    }
}

fn patches(block: &Block, from: Kind, to: Kind) -> Vec<Patch> {
    let marks = paint(block, from);
    let here = Here { text: block.text(), marks: &marks, from, to };
    let mut found = here.quotes_end(block); // before the signs of a drawer that begins there
    found.extend(here.properties(block));
    found.extend(here.heading());
    found.extend(marks.iter().flat_map(|m| match &m.kind {
        MarkKind::CodeBlock => here.code_block(m),
        MarkKind::PageLink(_) | MarkKind::BlockLink(_) | MarkKind::Address(_) => here.link(m),
        _ => here.formatted(m),
    }));
    found.extend(here.lines(block));
    in_order(found)
}

/// None over another, and none that touches another: a place where something is put in and something beside it goes is one.
fn in_order(mut patches: Vec<Patch>) -> Vec<Patch> {
    patches.sort_by_key(|p| (p.part.start, p.part.end));
    let mut found: Vec<Patch> = Vec::new();
    for patch in patches {
        match found.last_mut() {
            Some(last) if patch.part.start < last.part.end => {}
            Some(last) if patch.part.start == last.part.end => {
                last.part.end = patch.part.end;
                last.text.push_str(&patch.text);
            }
            _ => found.push(patch),
        }
    }
    found
}

struct Here<'a> {
    text: &'a str,
    marks: &'a [Mark],
    from: Kind,
    to: Kind,
}

impl Here<'_> {
    /// `name:: value` is `:name: value` between `:PROPERTIES:` and `:END:`.
    fn properties(&self, block: &Block) -> Vec<Patch> {
        let said = meaning(block, self.from);
        let mut found = Vec::new();
        for with_signs in &said.drawers {
            let drawer = &with_signs.lines;
            let inside = || said.properties.iter().filter(|p| drawer.start <= p.line.start && p.line.end <= drawer.end);
            let (Some(first), Some(last)) = (inside().next(), inside().next_back()) else { continue };
            if self.to == Kind::Org {
                // a block's first line is its headline, and never a property
                let above = if drawer.start == 0 { "\n" } else { "" };
                let (opens, closes) = (with_signs.opens().is_some(), with_signs.closes().is_some());
                // Markdown may have the signs around some of its properties; those between go, for a drawer has no other within
                let signs = with_signs.signs.iter().flat_map(|(open, close)| [open, close]);
                let between = signs.filter(|s| !(s.start == drawer.start || s.end == drawer.end));
                found.extend(between.map(|s| take(s.start..(s.end + 1).min(drawer.end))));
                let sign = if opens { "" } else { ":PROPERTIES:\n" };
                found.extend((above.len() + sign.len() > 0).then(|| put(drawer.start, &format!("{above}{sign}"))));
                found.extend((!closes).then(|| put(drawer.end, "\n:END:")));
            } else {
                // behind a headline without words it may as well begin the block
                let begin = if drawer.start == 1 { 0 } else { drawer.start };
                found.push(take(begin..first.line.start));
                found.push(take(last.line.end..drawer.end));
            }
            found.extend(inside().flat_map(|p| self.property(&p.line)));
        }
        found
    }

    /// A quote takes in every line up to a blank one; but in Markdown code ends it, and so does the block's `id::`. What is
    /// read below one here is to be read there.
    fn quotes_end(&self, block: &Block) -> Vec<Patch> {
        let said = meaning(block, self.from);
        let code = self.marks.iter().filter(|m| self.to == Kind::Org && m.kind == MarkKind::CodeBlock).map(|m| m.from);
        let own = said.own_ranges().chain(said.dates.iter().map(|d| &d.line)).map(|l| l.start);
        let mut begins: Vec<usize> =
            code.chain(own).map(|at| self.text[..at].rfind('\n').map_or(0, |end| end + 1)).collect();
        begins.sort_unstable();
        // the signs of a heading before a quote go
        let mut above = self.heading().map_or(0, |signs| signs.part.end);
        let mut found = Vec::new();
        for at in begins.into_iter().filter(|at| !self.text[*at..].trim_start().starts_with('>')) {
            if at > above && is_in_quote(&self.text[above..at]) {
                found.push(put(at, "\n"));
                above = at;
            }
        }
        found
    }

    fn property(&self, line: &Range<usize>) -> Vec<Patch> {
        let said = &self.text[line.clone()];
        let begin = said.len() - said.trim_start().len();
        if self.to == Kind::Org {
            let Some(colons) = said.find("::") else { return vec![] };
            return vec![put(line.start + begin, ":"), take(line.start + colons..line.start + colons + 1)];
        }
        let name = said[begin..].strip_prefix(':').and_then(|rest| rest.find(':'));
        let Some(colon) = name.map(|n| line.start + begin + 1 + n) else { return vec![] };
        vec![take(line.start + begin..line.start + begin + 1), put(colon, ":")]
    }

    /// The signs go; the level becomes a property.
    fn heading(&self) -> Option<Patch> {
        let heading = self.marks.iter().find(|m| matches!(m.kind, MarkKind::Heading(_)))?;
        let sign = self.marks.iter().find(|m| m.kind == MarkKind::Sign && m.from == heading.from)?;
        (self.to == Kind::Org && self.text[sign.from..sign.to].starts_with('#')).then(|| take(sign.from..sign.to))
    }

    fn code_block(&self, mark: &Mark) -> Vec<Patch> {
        let lines = self.text[mark.from..mark.to].trim_end();
        let (Some(first), Some(last)) = (lines.find('\n'), lines.rfind('\n')) else { return vec![] };
        let begins = mark.from + lines.len() - lines.trim_start().len()..mark.from + first;
        let end = &lines[last + 1..];
        let ends = mark.from + lines.len() - end.trim_start().len()..mark.from + lines.len();
        let opens = &self.text[begins.clone()];
        let is_end = match self.from {
            Kind::Markdown => end.trim().trim_matches(['`', '~']).is_empty(),
            Kind::Org => ["#+END_SRC", "#+END_EXAMPLE"].iter().any(|sign| end.trim().eq_ignore_ascii_case(sign)),
        };
        if !is_end {
            return vec![]; // there are words behind it
        }
        if self.to == Kind::Org {
            let language = opens.trim_start_matches(['`', '~']);
            let is_fence = language.len() + 3 <= opens.len() && end.trim().starts_with(&opens[..3]);
            if !is_fence {
                return vec![];
            }
            let signs = begins.start..begins.end - language.len();
            let blank = if language.is_empty() || language.starts_with(' ') { "" } else { " " };
            return vec![
                Patch { part: signs, text: format!("#+BEGIN_SRC{blank}") },
                Patch { part: ends, text: "#+END_SRC".to_owned() },
            ];
        }
        let word = opens.find(char::is_whitespace).unwrap_or(opens.len());
        if !["#+BEGIN_SRC", "#+BEGIN_EXAMPLE"].iter().any(|sign| opens[..word].eq_ignore_ascii_case(sign)) {
            return vec![];
        }
        let fence = if lines.contains("```") { "~~~" } else { "```" };
        let blanks = opens[word..].len() - opens[word..].trim_start().len();
        vec![
            Patch { part: begins.start..begins.start + word + blanks, text: fence.to_owned() },
            Patch { part: ends, text: fence.to_owned() },
        ]
    }

    /// Between the signs of a mark.
    fn inside(&self, mark: &Mark) -> Option<Range<usize>> {
        let mut signs =
            self.marks.iter().filter(|m| m.kind == MarkKind::Sign && mark.from <= m.from && m.to <= mark.to);
        let from = signs.clone().find(|s| s.from == mark.from)?.to;
        let to = signs.rfind(|s| s.to == mark.to && s.from >= from)?.from;
        Some(from..to)
    }

    fn formatted(&self, mark: &Mark) -> Vec<Patch> {
        let Some(words) = self.inside(mark) else { return vec![] };
        // `***` are the signs of two that have the same place
        let twin = |m: &&Mark| (m.from, m.to) == (mark.from, mark.to) && m.kind != mark.kind;
        match (&mark.kind, self.marks.iter().find(twin).map(|m| &m.kind)) {
            (MarkKind::Bold, Some(MarkKind::Italic)) => return vec![],
            (MarkKind::Italic, Some(MarkKind::Bold)) if self.to == Kind::Org => {
                return self.between(mark, &words, "/*", "*/");
            }
            _ => {}
        }
        let (opens, closes) = match (&mark.kind, self.to) {
            (MarkKind::Bold, Kind::Markdown) => ("**", "**"),
            (MarkKind::Bold, Kind::Org) => ("*", "*"),
            (MarkKind::Italic, Kind::Markdown) => ("*", "*"),
            (MarkKind::Italic, Kind::Org) => ("/", "/"),
            (MarkKind::Strike, Kind::Markdown) => ("~~", "~~"),
            (MarkKind::Strike, Kind::Org) => ("+", "+"),
            (MarkKind::Highlight, Kind::Markdown) => ("==", "=="),
            (MarkKind::Highlight, Kind::Org) => ("^^", "^^"),
            (MarkKind::Underline, Kind::Markdown) => ("<u>", "</u>"),
            (MarkKind::Underline, Kind::Org) => ("_", "_"),
            (MarkKind::Code, _) => match self.code_sign(&self.text[words.clone()]) {
                Some(sign) => (sign, sign),
                None => return vec![],
            },
            _ => return vec![],
        };
        self.between(mark, &words, opens, closes)
    }

    /// One that the code itself doesn't have.
    fn code_sign(&self, code: &str) -> Option<&'static str> {
        let signs: &[&str] = if self.to == Kind::Org { &["~", "="] } else { &["`", "``"] };
        signs.iter().copied().find(|sign| !code.contains(sign) && !code.starts_with('`') && !code.ends_with('`'))
    }

    /// `[words](address)`, `[words]([[Page]])`, `[words](((id)))`; in Org `[[address][words]]`, `[[Page][words]]`,
    /// `[[id:id][words]]`. A link that has only its target is the same in both, but for a block, a file or an address.
    fn link(&self, mark: &Mark) -> Vec<Patch> {
        let said = &self.text[mark.from..mark.to];
        let whole = |text: String| vec![Patch { part: mark.from..mark.to, text }];
        if self.to == Kind::Markdown {
            let Some(link) = said.strip_prefix("[[").and_then(|l| l.strip_suffix("]]")) else { return vec![] };
            let Some((target, words)) = link.split_once("][") else {
                let is_file = ["../", "./", "file:"].iter().any(|begin| link.starts_with(begin));
                let (opens, closes) = link_signs(self.to, link);
                if let Some(id) = id_in_name(link) {
                    return whole(format!("(({id}))"));
                }
                return match link.rsplit('/').next() {
                    _ if is_address(link) => whole(link.to_owned()),
                    Some(_) if is_file && picture_type(link).is_some() => whole(format!("!{opens}{closes}")),
                    Some(name) if is_file => whole(format!("{opens}{name}{closes}")),
                    _ => vec![],
                };
            };
            let id = id_in_name(target);
            let (opens, closes) = match (&mark.kind, id) {
                (_, Some(id)) => ("[".to_owned(), format!("]((({id})))")),
                (MarkKind::PageLink(name), _) => ("[".to_owned(), format!("]([[{name}]])")),
                _ => link_signs(self.to, target),
            };
            let begin = mark.to - "]]".len() - words.len();
            return self.between(mark, &(begin..begin + words.len()), &opens, &closes);
        }
        let is_picture = said.starts_with("![");
        let Some((words, rest)) = said.trim_start_matches('!').strip_prefix('[').and_then(|l| l.rsplit_once("]("))
        else {
            return vec![];
        };
        let Some(target) = rest.strip_suffix(')').filter(|t| !t.contains('"') && (is_picture || !words.is_empty()))
        else {
            return vec![];
        };
        let is_named = |target: &str| target.rsplit('/').next() == Some(words) || words.is_empty();
        if is_picture && is_named(target) {
            return whole(format!("[[{target}]]")); // with words it would be a mere link there
        }
        let target = match &mark.kind {
            MarkKind::PageLink(name) => name.clone(),
            MarkKind::BlockLink(id) => format!("id:{id}"),
            _ => target.to_owned(),
        };
        let begin = mark.from + if is_picture { "![" } else { "[" }.len();
        self.between(mark, &(begin..begin + words.len()), &format!("[[{target}]["), "]]")
    }

    /// The words between other signs.
    fn between(&self, mark: &Mark, words: &Range<usize>, opens: &str, closes: &str) -> Vec<Patch> {
        vec![
            Patch { part: mark.from..words.start, text: opens.to_owned() },
            Patch { part: words.end..mark.to, text: closes.to_owned() },
        ]
    }

    /// What a line begins with: the sign of a list, which would begin a block in the other language; a finished repetition
    /// in the time record. And the line under the head of a table.
    fn lines(&self, block: &Block) -> Vec<Patch> {
        let said = meaning(block, self.from);
        let is_in = |part: &Range<usize>, line: &Range<usize>| part.start <= line.start && line.end <= part.end;
        let code: Vec<Range<usize>> = said.code.iter().map(|c| c.lines.clone()).collect();
        let raw = self.marks.iter().filter(|m| m.kind == MarkKind::CodeBlock).map(|m| m.from..m.to);
        let closed: Vec<Range<usize>> = raw.chain(code).chain(said.drawers.iter().map(|d| d.lines.clone())).collect();
        let mut found = Vec::new();
        let mut above = "";
        for line in crate::lines::lines_of(self.text) {
            let words = self.text[line.clone()].trim_start();
            let at = line.end - words.len();
            let mut sign = |new: &str| found.push(Patch { part: at..at + 1, text: new.to_owned() });
            if said.records.iter().any(|r| is_in(r, &line)) {
                match self.to {
                    Kind::Org if words.starts_with("* State ") => sign("-"),
                    Kind::Markdown if words.starts_with("- State ") => sign("*"),
                    _ => {}
                }
            } else if line.start > 0 && !closed.iter().any(|c| is_in(c, &line)) {
                match self.to {
                    Kind::Org if words.starts_with("* ") => sign("+"),
                    Kind::Markdown if words.starts_with("- ") || words.starts_with("+ ") => sign("*"),
                    _ if above.starts_with('|') && is_under_head(words) => found.extend(self.under_head(at, words)),
                    _ => {}
                }
            }
            above = words;
        }
        found
    }

    /// `|---|---|`, in Org `|---+---|`.
    fn under_head(&self, at: usize, line: &str) -> Vec<Patch> {
        let (old, new) = if self.to == Kind::Org { ('|', "+") } else { ('+', "|") };
        let last = line.trim_end().len() - 1;
        let between = line.char_indices().filter(|(i, c)| *c == old && *i > 0 && *i < last);
        between.map(|(i, _)| Patch { part: at + i..at + i + 1, text: new.to_owned() }).collect()
    }
}

fn is_under_head(line: &str) -> bool {
    let line = line.trim_end();
    line.len() > 2
        && line.starts_with('|')
        && line.ends_with('|')
        && line.contains('-')
        && line.chars().all(|c| "|-+: ".contains(c))
}

fn put(at: usize, text: &str) -> Patch {
    Patch { part: at..at, text: text.to_owned() }
}
fn take(part: Range<usize>) -> Patch {
    Patch { part, text: String::new() }
}

//! What is drawn of whole lines: quotes, boxes, code, lists, a line across (chapter 03). The parser says what there is; where
//! its signs stand in the lines is looked for here, as it says that only of what lies in nothing else.
use crate::Kind;
use crate::code::code_parts;
use crate::meaning::own;
use crate::paint::{MarkKind, Marks};
use lsdoc::ast::{self, Span};
use std::ops::Range;

impl Marks<'_> {
    /// True: one with `>`, whose lines have their signs from now on.
    pub(crate) fn quote(&mut self, span: Span, is_inner: bool) -> bool {
        let lines = self.lines(own(span));
        let Some((first, last)) = ends(&lines) else { return is_inner };
        if self.fenced(&lines, MarkKind::Sign) {
            self.add(first.start..last.end, MarkKind::Quote);
            return is_inner;
        }
        let kind = (!is_inner).then(|| self.callout(first)).flatten();
        self.add(first.start..last.end, kind.map_or(MarkKind::Quote, MarkKind::Box));
        if !is_inner {
            for line in &lines {
                self.add(line.start..self.behind_quote(line), MarkKind::Sign);
            }
        }
        true
    }

    /// `[!note]` behind the first `>`; words behind it are the title of the box.
    fn callout(&mut self, first: &Range<usize>) -> Option<String> {
        let from = self.behind_quote(first);
        let words = self.text.get(from..first.end)?;
        let (kind, title) = words.strip_prefix("[!")?.split_once(']')?;
        if kind.is_empty() || !kind.chars().all(|c| c.is_alphanumeric() || c == '-') {
            return None;
        }
        let title = title.trim_start_matches(['+', '-']).trim_start();
        let to = first.end - title.len();
        let name = kind.to_lowercase();
        self.add(from..to, if title.is_empty() { MarkKind::BoxName(name.clone()) } else { MarkKind::Sign });
        self.add(to..first.end, MarkKind::Bold);
        Some(name)
    }

    pub(crate) fn a_box(&mut self, span: Span, name: &str) {
        let lines = self.lines(own(span));
        let Some((first, last)) = ends(&lines) else { return };
        let name = name.to_lowercase();
        self.add(first.start..last.end, MarkKind::Box(name.clone()));
        let is_plain = matches!(name.as_str(), "center" | "verse");
        self.fenced(&lines, if is_plain { MarkKind::Sign } else { MarkKind::BoxName(name) });
    }

    pub(crate) fn code(&mut self, span: Span) {
        let lines = self.lines(own(span));
        let Some((first, last)) = ends(&lines) else { return };
        self.add(first.start..last.end, MarkKind::CodeBlock);
        let Some(code) = code_parts(self.text, own(span)) else {
            self.fenced(&lines, MarkKind::Sign);
            return;
        };
        let from = code.language.start;
        if self.text[from..first.end].trim().is_empty() || !code.takes_language {
            self.thin(first);
        } else {
            self.add(first.start..from, MarkKind::Sign);
            self.add(from..first.end, MarkKind::Language);
        }
        if let Some(body) = code.body.filter(|_| code.in_quotes == 0) {
            self.add(body, MarkKind::CodeText(self.text[code.language].to_owned()));
        }
        self.thin(last);
    }

    pub(crate) fn rule(&mut self, span: Span) {
        for line in self.lines(own(span)) {
            self.add(line.clone(), MarkKind::Rule);
            self.add(line, MarkKind::Sign);
        }
    }

    /// `#+BEGIN_…` and `#+END_…`, if that is what these lines begin with.
    fn fenced(&mut self, lines: &[Range<usize>], first_as: MarkKind) -> bool {
        let Some((first, last)) = ends(lines).filter(|(first, _)| is_begin(&self.text[(*first).clone()])) else {
            return false;
        };
        if first_as == MarkKind::Sign {
            self.thin(first)
        } else {
            self.add(first.clone(), first_as)
        }
        if first != last {
            self.thin(last);
        }
        true
    }

    pub(crate) fn unseen(&mut self, span: Span) {
        self.lines(own(span)).iter().for_each(|line| self.thin(line));
    }

    /// It only begins or ends something.
    fn thin(&mut self, line: &Range<usize>) {
        self.add(line.clone(), MarkKind::Fence);
        self.add(line.clone(), MarkKind::Sign);
    }

    pub(crate) fn list(&mut self, span: Span, items: &[ast::ListItem]) {
        let lines = self.lines(own(span));
        let mut all = Vec::new();
        in_order(items, 0, &mut all);
        // the line each begins in; if one isn't found, the text is left as written
        let mut found = Vec::new();
        let mut next = 0;
        for (depth, item) in all {
            let begins = |line: &Range<usize>| self.marker(line).is_some_and(|m| m.fits(self.text, item));
            let Some(line) = lines[next..].iter().position(begins).map(|i| i + next) else { return };
            next = line + 1;
            found.push((depth, line, item));
        }
        for (i, &(depth, line, item)) in found.iter().enumerate() {
            let end = found[i + 1..].iter().find(|(d, ..)| *d <= depth).map_or(lines.len(), |(_, l, _)| *l);
            let own_end = found.get(i + 1).map_or(lines.len(), |(_, l, _)| *l);
            self.add(lines[line].start..lines[end - 1].end, MarkKind::Item);
            let Some(marker) = self.marker(&lines[line]) else { continue };
            self.add(marker.blanks.clone(), MarkKind::Sign);
            let check = marker.check.map(|(done, to)| (MarkKind::Check(done), to));
            match check {
                Some((check, to)) if !item.ordered => self.add(marker.sign.start..to, check),
                check => {
                    let sign = if item.ordered { self.text[marker.sign.clone()].trim() } else { "•" };
                    self.add(marker.sign.clone(), MarkKind::Bullet(sign.to_owned()));
                    if let Some((check, to)) = check {
                        self.add(marker.sign.end..to, check);
                    }
                }
            }
            for further in &lines[line + 1..own_end] {
                let from = self.behind_quote(further);
                let words = &self.text[from..further.end];
                self.add(from..further.end - words.trim_start().len(), MarkKind::Sign);
            }
        }
    }

    fn marker(&self, line: &Range<usize>) -> Option<Marker> {
        let from = self.behind_quote(line);
        let words = &self.text[from..line.end];
        let start = from + words.len() - words.trim_start().len();
        let words = words.trim_start();
        // a dash in Markdown begins no entry for the parser, and what looks so in the words of one is no more than words
        let signs: &[char] = if self.kind == Kind::Org { &['*', '+', '-'] } else { &['*', '+'] };
        let digits = words.len() - words.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let sign = if digits > 0 { digits + 1 } else { 1 };
        let is_sign = if digits > 0 { words[digits..].starts_with('.') } else { words.starts_with(signs) };
        let rest = words.get(sign..).filter(|rest| is_sign && (rest.is_empty() || rest.starts_with([' ', '\t'])))?;
        let words = rest.trim_start();
        let done = [("[ ]", false), ("[x]", true), ("[X]", true)].into_iter().find(|(sign, _)| words.starts_with(sign));
        let behind =
            |done: bool| Some((done, &words[3..])).filter(|(_, rest)| rest.is_empty() || rest.starts_with([' ', '\t']));
        let check =
            done.and_then(|(_, done)| behind(done)).map(|(done, rest)| (done, line.end - rest.trim_start().len()));
        Some(Marker { blanks: from..start, sign: start..line.end - words.len(), check })
    }

    /// Where the words of a line begin behind its `>`.
    fn behind_quote(&self, line: &Range<usize>) -> usize {
        let words = &self.text[line.clone()];
        let signs = words.trim_start_matches([' ', '\t', '>']);
        let signs = &words[..words.len() - signs.len()];
        // blanks behind the last one but the first belong to the words
        signs.rfind('>').map_or(line.start, |at| line.start + at + 1 + usize::from(signs[at + 1..].starts_with(' ')))
    }

    /// Those of a range, each without its end, and without the blank ones that the parser puts at the end.
    pub(crate) fn lines(&self, range: Range<usize>) -> Vec<Range<usize>> {
        let Some(part) = self.text.get(range.start..range.end.min(self.text.len())) else { return Vec::new() };
        let mut at = range.start;
        let mut lines = Vec::new();
        for line in part.trim_end().split('\n') {
            lines.push(at..at + line.trim_end_matches('\r').len());
            at += line.len() + 1;
        }
        lines
    }
}

struct Marker {
    blanks: Range<usize>,
    /// With the blank behind it.
    sign: Range<usize>,
    /// A box behind it: is it ticked, and where do the words begin?
    check: Option<(bool, usize)>,
}

impl Marker {
    fn fits(&self, text: &str, item: &ast::ListItem) -> bool {
        let number = text[self.sign.clone()].trim().trim_end_matches('.').parse::<u32>().ok();
        let is_there = item.checkbox_span.as_ref().is_none_or(|at| self.sign.end == own(**at).start);
        let check = self.check.map(|(done, _)| done);
        number.is_some() == item.ordered
            && (item.number.is_none() || number == item.number)
            && check == item.checkbox
            && is_there
    }
}

fn is_begin(line: &str) -> bool {
    line.trim_start().get(..8).is_some_and(|word| word.eq_ignore_ascii_case("#+begin_"))
}

fn ends(lines: &[Range<usize>]) -> Option<(&Range<usize>, &Range<usize>)> {
    lines.first().zip(lines.last())
}

fn in_order<'a>(items: &'a [ast::ListItem], depth: usize, all: &mut Vec<(usize, &'a ast::ListItem)>) {
    for item in items {
        all.push((depth, item));
        in_order(&item.items, depth + 1, all);
    }
}

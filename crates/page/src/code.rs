//! The parts of a code block (chapter 03): where its language stands, or would, and the code itself.
use crate::meaning::{own, parts};
use crate::slots::{Met, walk};
use crate::{Kind, Patch};
use lsdoc::ast;
use rules::Block;
use std::ops::Range;

/// Places are those of the block's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeParts {
    /// The line with which it begins.
    pub first: Range<usize>,
    /// The word behind the fence; empty where none is.
    pub language: Range<usize>,
    /// A block of Org's that is an example has none.
    pub takes_language: bool,
    /// All its lines between the first and the last, without the last line's end; `None`: there is no line.
    pub body: Option<Range<usize>>,
    /// So many signs of a quote stand before each line, which are not of the code.
    pub in_quotes: usize,
}

/// What this word of a line ends: the options behind a language are none of it.
const ENDS: [char; 4] = [' ', '\t', ',', '{'];

/// `whole`: from its first line to its last. `None`: that is no code block with a line to begin it and one to end it.
pub(crate) fn code_parts(text: &str, whole: Range<usize>) -> Option<CodeParts> {
    let written = text.get(whole.clone())?.trim_end();
    let end = whole.start + written.len();
    let first = whole.start..whole.start + written.find('\n')?;
    let last = whole.start + written.rfind('\n')? + 1;
    let line = text[first.clone()].trim_end_matches('\r');
    let signs = line.trim_start_matches([' ', '\t', '>']);
    // the parser begins one in a quote behind its sign, or before it
    let begins = text[..first.start].rfind('\n').map_or(0, |at| at + 1);
    let in_quotes = text[begins..first.start + line.len() - signs.len()].matches('>').count();
    let (opens, takes_language) = opening(signs)?;
    let behind = &signs[opens..];
    let info = behind.trim_start_matches([' ', '\t']);
    let from = first.start + line.len() - if info.is_empty() { behind.len() } else { info.len() };
    let long = if takes_language { info.find(ENDS).unwrap_or(info.len()) } else { 0 };
    let language = from..from + long;
    let body = (last > first.end + 1).then(|| first.end + 1..last - 1);
    (last <= end).then_some(CodeParts { first, language, takes_language, body, in_quotes })
}

impl CodeParts {
    /// It says nothing but, maybe, in what language: no line of it has words, and nothing else is written behind its signs.
    pub fn is_empty(&self, text: &str) -> bool {
        let language = &text[self.language.clone()];
        let behind = self.language.end.max(self.first.start)..self.first.end;
        let is_blank = |part: Range<usize>| text[part].trim().is_empty();
        self.body.clone().is_none_or(is_blank) && is_blank(behind) && !language.contains(['`', '~'])
    }
}

/// How long the signs are, and whether a language can follow.
fn opening(signs: &str) -> Option<(usize, bool)> {
    for fence in ['`', '~'] {
        let long = signs.len() - signs.trim_start_matches(fence).len();
        if long >= 3 {
            return Some((long, true));
        }
    }
    let begins = |word: &str| signs.get(..word.len()).is_some_and(|s| s.eq_ignore_ascii_case(word));
    ["#+begin_src", "#+begin_example"].iter().find(|word| begins(word)).map(|w| (w.len(), w.ends_with("src")))
}

/// Each in this text, in order; also one in a quote or a list.
pub fn codes(block: &Block, kind: Kind) -> Vec<CodeParts> {
    let text = block.text();
    if text.len() > crate::paint::LONGEST { Vec::new() } else { all(text, kind) }
}
fn all(text: &str, kind: Kind) -> Vec<CodeParts> {
    let mut found = Vec::new();
    if may_have_code(text) {
        walk(&parts(text, kind), &mut |met| found.extend(code_in(met, text)));
    }
    found
}
/// The one between whose first and last line this lies; however long the block is.
pub(crate) fn code_round(text: &str, kind: Kind, part: &Range<usize>) -> Option<CodeParts> {
    let has = |body: &Range<usize>| body.start <= part.start && part.end <= body.end;
    all(text, kind).into_iter().find(|c| c.body.as_ref().is_some_and(has))
}

/// This text in the place of a part of the code would end it: a line of it reads as the last one.
pub fn ends_code(block: &Block, kind: Kind, part: Range<usize>, by: &str) -> bool {
    let text = block.text();
    if code_round(text, kind, &part).is_none() {
        return false;
    }
    let new = [&text[..part.start], by, &text[part.end..]].concat();
    code_round(&new, kind, &(part.start..part.start + by.len())).is_none()
}
pub(crate) fn may_have_code(text: &str) -> bool {
    ["```", "~~~", "#+"].iter().any(|signs| text.contains(signs))
}
pub(crate) fn code_in(met: Met<'_>, text: &str) -> Option<CodeParts> {
    let Met::Block(ast::Block::Src { span: Some(span), .. } | ast::Block::Example { span: Some(span), .. }) = met
    else {
        return None;
    };
    code_parts(text, own(*span))
}

/// The one that begins or goes on here.
pub fn code_at(block: &Block, kind: Kind, at: usize) -> Option<CodeParts> {
    let ends = |c: &CodeParts| c.body.as_ref().map_or(c.first.end + 1, |b| b.end + 1);
    codes(block, kind).into_iter().find(|c| c.first.start <= at && at <= ends(c))
}

impl CodeParts {
    /// The code as it is written, without the signs of a quote.
    pub fn code(&self, text: &str) -> String {
        let body = self.body.clone().map_or("", |body| &text[body]);
        body.split('\n').map(|line| &line[self.signs(line)..]).collect::<Vec<_>>().join("\n")
    }

    /// How long the signs of the quotes are before this line of it.
    pub(crate) fn signs(&self, line: &str) -> usize {
        let mut rest = line;
        for _ in 0..self.in_quotes {
            let Some(behind) = rest.trim_start_matches([' ', '\t']).strip_prefix('>') else { break };
            rest = behind.strip_prefix(' ').unwrap_or(behind);
        }
        line.len() - rest.len()
    }
}

/// The code block that begins with this part of the text gets another language, or none; what stands behind it stays. `None`:
/// none begins there, or it takes no language.
pub fn set_language(block: &Block, kind: Kind, first: &Range<usize>, language: &str) -> Option<Patch> {
    let text = block.text();
    let code = codes(block, kind).into_iter().find(|c| c.first.start < first.end && first.start < c.first.end)?;
    let is_word = !language.contains(ENDS) && !language.contains(['\n', '\r', '`']);
    if !code.takes_language || !is_word {
        return None;
    }
    let is_apart = text[..code.language.start].ends_with([' ', '\t', '`', '~']);
    let blank = if is_apart || language.is_empty() { "" } else { " " };
    Some(Patch { part: code.language, text: format!("{blank}{language}") })
}

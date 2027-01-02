use super::Act;
use crate::draft::{Done, Draft};
use crate::own_lines::each_goes_back;
use page::{Patch, exchanges, meaning, whole_lines, words};
use rules::{BlockId, By, PageId};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

/// The block's words are to be these; what stays the same keeps its letters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Rewrite {
    pub page: PageId,
    pub block: BlockId,
    pub text: String,
    /// As in `Add`; without one the block keeps the author it has.
    pub author: Option<String>,
}

impl Act for Rewrite {
    on_its_page!();
    fn has_own_text(&self) -> bool {
        true
    }
    fn costs_more(&self) -> &'static [(By, &'static str)] {
        super::READS_BELOW
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let Some(found) = draft.find(self.page, self.block)? else { return Ok(()) };
        let (text, said) = (found.block().text(), found.meaning());
        let new = meaning(&found.block().saying(self.text.clone()), found.kind());
        let kept = said.kept_beside(&new, text);
        draft.patch(&found, reworded(text, whole_lines(text, kept.iter().map(|k| k.1.clone()).collect()), &self.text));
        each_goes_back(draft, &found, kept)?;
        draft.formed(self.page, self.block)?;
        draft.written_by(self.page, self.block, self.author.as_deref())?;
        draft.clocked(self.page, self.block, said.state.map(|s| s.0))
    }
}

/// What makes the text, all but the lines kept, the new one. Each of these stays behind the same line.
fn reworded(text: &str, mut kept: Vec<Range<usize>>, new: &str) -> Vec<Patch> {
    if kept.first().is_some_and(|k| *k == (0..text.len())) && !new.is_empty() {
        return vec![Patch { part: 0..0, text: format!("{new}\n") }];
    }
    kept.push(text.len()..text.len());
    let mut patches = Vec::new();
    let (mut from, mut new_from, mut lines) = (0, 0, 0);
    for part in kept {
        let shown = &text[from..part.start];
        lines += shown.matches('\n').count();
        let new_to = match part.start {
            at if at == text.len() => new.len(),
            0 if !text.starts_with('\n') => 0, // the first line itself is kept
            _ => new.match_indices('\n').nth(lines).map_or(new.len(), |(at, _)| at),
        };
        patches.extend(
            by_words(shown, &new[new_from..new_to.max(new_from)])
                .into_iter()
                .map(|p| Patch { part: from + p.part.start..from + p.part.end, ..p }),
        );
        (from, new_from) = (part.end, new_to.max(new_from));
    }
    patches
}

/// Word by word what makes the old text the new one.
pub(super) fn by_words(old: &str, new: &str) -> Vec<Patch> {
    let (a, b) = (words(old), words(new));
    let texts =
        |all: &[Range<usize>], text: &str| -> Vec<String> { all.iter().map(|r| text[r.clone()].to_owned()).collect() };
    let range = |all: &[Range<usize>], part: Range<usize>, end: usize| {
        let from = all.get(part.start).map_or(end, |r| r.start);
        from..if part.is_empty() { from } else { all[part.end - 1].end }
    };
    let patch = |e: page::Exchange| Patch {
        part: range(&a, e.old, old.len()),
        text: new[range(&b, e.new, new.len())].to_owned(),
    };
    exchanges(&texts(&a, old), &texts(&b, new)).into_iter().map(patch).collect()
}

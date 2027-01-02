//! What it takes to carry unfinished tasks from day to day (06).
use crate::in_kind::text_in_kind;
use crate::template::{templates_in, without};
use crate::{Kind, PropertyName, State, is_left_open, meaning};
use rules::{Block, Page};

/// Over the tasks that were carried, if the user wants one there.
const HEADING: &str = "## Carried over";

pub fn heading_of_carried(kind: Kind) -> String {
    text_in_kind(HEADING, Kind::Markdown, kind)
}

/// It is that heading, and says nothing else; whether it is folded or has an id, too, is no matter.
pub fn is_heading_of_carried(block: &Block, kind: Kind) -> bool {
    let ours = Block::new(block.id, 0, heading_of_carried(kind), block.id.0);
    let is_near = block.text().starts_with(ours.text().lines().next().unwrap_or_default()); // most blocks are none
    let said = |block: &Block| {
        let (text, said) = (block.text(), meaning(block, kind));
        let words: String = said.words(text, 0).into_iter().map(|part| &text[part]).collect();
        (words.trim_end().to_owned(), said.look().heading, said.heading)
    };
    is_near && said(block) == said(&ours)
}

/// It says what Tine wrote there, letter for letter, and may be folded.
pub fn is_only_heading_of_carried(block: &Block, kind: Kind) -> bool {
    is_heading_of_carried(block, kind)
        && without(&block.showing(), kind, &[PropertyName::COLLAPSED]).text() == heading_of_carried(kind)
}

/// The page is there: it has a file, or words that are on their way into one.
pub fn is_something(page: &Page) -> bool {
    page.file.is_some() || has_words(page)
}

/// A word stands on this page: it has notes.
pub fn has_words(page: &Page) -> bool {
    page.row().iter().any(|b| b.is_here() && !b.whole_text().trim().is_empty())
}

/// Neither done nor cancelled.
pub fn is_open_task(block: &Block, kind: Kind) -> bool {
    // most blocks are none, and it is asked of the blocks of a whole year
    let may_be = State::ALL.iter().any(|s| s.is_open() && block.text().contains(s.word()));
    may_be && meaning(block, kind).state.is_some_and(|(state, _)| state.is_open())
}

/// There is something on this page to be carried.
pub fn has_open_tasks(page: &Page) -> bool {
    let kind = page.kind();
    let templates = templates_in(page);
    let row = page.row().iter().enumerate().skip(1).filter(|(_, block)| block.is_here());
    let mut outside = row.filter(|(at, _)| !templates.iter().any(|part| part.contains(at)));
    outside.any(|(_, block)| is_open_task(block, kind))
}

/// The words of a block, to stand once more over what has gone from under it: its first line, or all of what one line alone
/// would leave open; without state, priority, dates, properties and time record, which stay with the block itself. Empty: it
/// has none.
pub fn words_over(block: &Block, from: Kind, to: Kind) -> String {
    let (mut text, said) = (block.text().to_owned(), meaning(block, from));
    let mut cuts = said.own_lines(&text);
    for sign in said.state.map(|s| s.1).into_iter().chain(said.priority) {
        let blank = text[sign.end..].len() - text[sign.end..].trim_start_matches(' ').len();
        cuts.push(sign.start..sign.end + blank);
    }
    cuts.sort_by_key(|c| c.start);
    cuts.into_iter().rev().for_each(|cut| text.replace_range(cut, ""));
    let text = text.trim();
    let first = text.lines().next().unwrap_or_default();
    let is_whole = !is_left_open(first, from) && !first.starts_with("#+");
    text_in_kind(if is_whole { first.trim_end() } else { text }, from, to)
}

//! Which way a block is read (chapter 18): as the first letter of its first real word is. Its task word, links, tags, code and
//! the signs of the markup do not count. A mark of direction is as strong as a letter, so one before that word decides.
use crate::meaning::Meaning;
use crate::paint::{Mark, MarkKind, paint};
use crate::{Kind, Patch, meaning};
use rules::{Block, BlockId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Direction {
    LeftToRight,
    RightToLeft,
}

impl Direction {
    const fn sign(self) -> char {
        match self {
            Direction::LeftToRight => '\u{200e}',
            Direction::RightToLeft => '\u{200f}',
        }
    }
    /// Of a letter: Hebrew, Arabic and what stands among them, their forms for print, and the old and new scripts from the right.
    fn of(letter: char) -> Option<Direction> {
        match letter {
            '\u{200e}' => Some(Direction::LeftToRight),
            '\u{200f}' => Some(Direction::RightToLeft),
            _ if !letter.is_alphabetic() => None,
            '\u{590}'..='\u{8ff}'
            | '\u{fb1d}'..='\u{fdff}'
            | '\u{fe70}'..='\u{feff}'
            | '\u{10800}'..='\u{10fff}'
            | '\u{1e800}'..='\u{1efff}' => Some(Direction::RightToLeft),
            _ => Some(Direction::LeftToRight),
        }
    }
}

const fn is_no_word(mark: &Mark) -> bool {
    use MarkKind::{Address, BlockLink, BoxName, Code, CodeBlock, Fence, PageLink, Priority, Sign, State, Tag};
    matches!(
        mark.kind,
        State(_)
            | Priority(_)
            | PageLink(_)
            | BlockLink(_)
            | Address(_)
            | Tag(_)
            | Code
            | CodeBlock
            | Sign
            | BoxName(_)
            | Fence
    )
}

/// It says something by letters of its own.
const fn is_named(mark: &Mark) -> bool {
    use MarkKind::{Address, BlockLink, Code, PageLink, Tag};
    matches!(mark.kind, PageLink(_) | BlockLink(_) | Address(_) | Tag(_) | Code)
}

/// The letter or the mark that decides, and where it stands; `no_words` are passed. So are the task word and what else stands
/// before the words, and lines that say something about the block (a property, a date, the time spent).
fn deciding<'a>(text: &str, said: &Meaning, no_words: impl Iterator<Item = &'a Mark>) -> Option<(usize, Direction)> {
    let no_words = no_words.map(|m| m.from..m.to);
    let about = said.properties.iter().chain(&said.dates).map(|p| p.line.clone());
    let passed = no_words.chain(about).chain(said.own_ranges().cloned());
    let passed: Vec<_> = passed.chain(std::iter::once(0..said.words_from(text))).collect();
    let mut strong = text.char_indices().filter_map(|(at, letter)| Some((at, Direction::of(letter)?)));
    strong.find(|(at, _)| !passed.iter().any(|part| part.contains(at)))
}

/// Are there letters in it that are read from the right?
pub fn has_from_right(text: &str) -> bool {
    text.chars().any(|letter| Direction::of(letter) == Some(Direction::RightToLeft))
}

/// `None`: there is no word yet that could say it, so it goes as the outline does, in which its bullet stands. What has no word
/// but links, tags or code is read as the first of these.
pub fn direction(block: &Block, kind: Kind) -> Option<Direction> {
    let (text, said) = (block.text(), meaning(block, kind));
    if !has_from_right(text) {
        return deciding(text, &said, [].iter()).map(|(_, way)| way);
    }
    let marks = paint(block, kind);
    let of_words = deciding(text, &said, marks.iter().filter(|m| is_no_word(m)));
    let of_links = || deciding(text, &said, marks.iter().filter(|m| is_no_word(m) && !is_named(m)));
    of_words.or_else(of_links).map(|(_, way)| way)
}

/// What makes the block read this way; `None`: as its words say. The mark stands before its words, or where it would change
/// what they are (a tag, a quote, a table), before the first letter that counts. Empty: nothing is to be done, or there are no words.
pub fn set_direction(block: &Block, kind: Kind, to: Option<Direction>) -> Option<Patch> {
    let text = block.text();
    let (said, marks) = (meaning(block, kind), paint(block, kind));
    let sign = to.map_or(String::new(), |way| way.sign().into());
    let decides = deciding(text, &said, marks.iter().filter(|m| is_no_word(m))).map(|(at, _)| at);
    let is_sign = |at: &usize| text[*at..].starts_with(['\u{200e}', '\u{200f}']);
    if let Some(at) = decides.filter(is_sign) {
        let old = at..at + Direction::RightToLeft.sign().len_utf8();
        return (text[old.clone()] != sign).then_some(Patch { part: old, text: sign });
    }
    let leaves_all = |at: &usize| {
        let moved = |place: usize, is_behind: bool| place + if is_behind { sign.len() } else { 0 };
        let with = format!("{}{sign}{}", &text[..*at], &text[*at..]);
        let same = marks.iter().map(|m| (moved(m.from, m.from >= *at), moved(m.to, m.to > *at), &m.kind));
        let now = paint(&Block::new(BlockId(block.id.0), block.depth, with, block.id.0), kind);
        now.iter().map(|m| (m.from, m.to, &m.kind)).eq(same)
    };
    let words = (!said.begins_with_line()).then(|| said.words_from(text));
    let at = [words, decides].into_iter().flatten().find(leaves_all)?;
    (!sign.is_empty()).then_some(Patch { part: at..at, text: sign })
}

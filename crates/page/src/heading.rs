//! A block made a heading, as Logseq writes it: a level as `#` signs before its words (Org: the property `heading`), one
//! that follows the depth as `heading:: true` (chapter 03).
use crate::html::{is_block_of_html, words_of_element};
use crate::meaning::{Meaning, parts_of};
use crate::{Kind, Patch, PropertyName, meaning, set_property};
use lsdoc::ast::Block as Part;
use rules::Block;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// 1 to 6, or the level of the block's depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Heading {
    Level(u8),
    Auto,
}

/// The changes that make the block this heading, or none. Empty: it is so already, or it begins with something that signs
/// would make mere words: code, a table, a quote.
pub fn set_heading(block: &Block, kind: Kind, heading: Option<Heading>) -> Vec<Patch> {
    let said = meaning(block, kind);
    let text = block.text();
    let signs = said.heading.map_or(0, |_| text.bytes().take_while(|b| *b == b'#').count());
    // with no words behind them they may stand on a line of their own
    let blanks = if text[signs..].starts_with(" \n") { 2 } else { usize::from(text[signs..].starts_with(' ')) };
    let blank = if signs > 0 { blanks } else { 0 };
    let level = match heading {
        Some(Heading::Level(level)) => Some(level.clamp(1, 6)),
        _ => None,
    };
    let end = if blank == 2 || said.begins_with_line() { " \n" } else { " " };
    let (new_signs, property) = match (heading, kind) {
        (None, _) => (String::new(), None),
        (Some(Heading::Auto), _) => (String::new(), Some("true".to_owned())),
        (Some(_), Kind::Org) => (String::new(), level.map(|l| l.to_string())),
        (Some(_), Kind::Markdown) => (level.map_or(String::new(), |l| "#".repeat(l.into()) + end), None),
    };
    let takes_signs = signs > 0 || takes_signs(block, &said, kind);
    let mut patches = Vec::new();
    if new_signs != text[..signs + blank] && (takes_signs || new_signs.is_empty()) {
        // a date counts only below the first line: if it would become that, an empty one stays
        let is_date_next = blank == 2 && said.dates.iter().any(|d| d.line.start == signs + blank);
        let kept = usize::from(new_signs.is_empty() && is_date_next);
        patches.push(Patch { part: 0..signs + blank - kept, text: new_signs });
    }
    patches.extend(set_property(block, kind, &PropertyName::HEADING, property.as_deref()));
    patches
}

/// Can this block be a heading of a level? Not if it begins with code, a table or a quote: in Markdown the signs would make mere
/// words of them, and in Org, where it is a property, nothing would look like a heading.
pub fn can_have_level(block: &Block, kind: Kind) -> bool {
    let said = meaning(block, kind);
    let has_signs = block.text().starts_with('#') && !block.text().starts_with("#+");
    has_signs && said.heading.is_some() || takes_signs(block, &said, kind)
}

/// Before a line that is the block's own the signs get one too; before other lines that are not words they would change what
/// those are.
fn takes_signs(block: &Block, said: &Meaning, kind: Kind) -> bool {
    let first = block.text()[said.title..].lines().next().unwrap_or("");
    let line = first.trim();
    let is_words = || match &parts_of(block, kind)[..] {
        [Part::Bullet { inline, .. }, ..] if !inline.is_empty() => true,
        // these are the same behind the signs, if they are all on their line
        [_, Part::DisplayedMath { .. }, ..] => line.len() > 3 && line.ends_with("$$"),
        [_, Part::Hiccup { .. }, ..] => line.ends_with(']'),
        [_, Part::RawHtml { .. }, ..] => !is_block_of_html(line) || words_of_element(line).is_some(),
        _ => false,
    };
    let is_code = said.code.first().is_some_and(|c| c.lines.start == said.title);
    !is_code && (first.trim().is_empty() || said.begins_with_line() || is_words())
}

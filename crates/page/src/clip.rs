//! Blocks as the clipboard's text, and a text from the clipboard as blocks (chapter 02).
use crate::hidden::text_in_file;
use crate::in_kind::text_in_kind;
use crate::look::Look;
use crate::meaning::meaning;
use crate::outline::{Bullet, Part, outline};
use crate::patch::line_of_page;
use crate::read::read;
use crate::template::{block_of, head_as_block, without};
use crate::write::{emit, emit_text, write};
use crate::{GivenId, Kind, Property, PropertyName, is_address, lines, link_over};
use rules::{Block, BlockId, Page, PageId, Stamp, Stamps};
use std::ops::Range;
use std::sync::Arc;

/// These blocks, given by their numbers in the row and none under another, with all that stands under them: as an
/// outline in Markdown, one tab for each level, without what only Tine and Logseq use (`id::`, `collapsed::`).
pub fn copied(page: &Page, roots: &[usize]) -> String {
    let kind = page.kind();
    let under = |root: &usize| {
        let depth = page.row()[*root].depth;
        let blocks = (*root..page.end_of(*root)).filter(|at| page.row()[*at].is_here()).map(|at| block_of(page, at));
        blocks.map(move |b| (b.depth - depth, copy_in_kind(&b, kind, Kind::Markdown)))
    };
    outlined(OutlineForm { kind: Kind::Markdown, indent: "\t", blank_lines: false }, &[], roots.iter().flat_map(under))
}

/// How an outline is written that leaves Tine.
#[derive(Clone, Copy, Debug)]
pub struct OutlineForm<'a> {
    pub kind: Kind,
    /// One level, in Markdown.
    pub indent: &'a str,
    /// Between the blocks.
    pub blank_lines: bool,
}

/// What a page says of itself, and the depth and the text of each block, all in this language already.
pub fn outlined(form: OutlineForm, head: &[Property], blocks: impl IntoIterator<Item = (u16, String)>) -> String {
    let head: Vec<_> = head.iter().map(|p| line_of_page(&p.spelled, p.value.trim(), form.kind)).collect();
    let nobody = Stamp::new(0, 0);
    let block = |depth, text| Block::new(BlockId(nobody), depth, text, nobody);
    let mut row = vec![block(0, head.join("\n"))];
    row.extend(blocks.into_iter().map(|(depth, text)| {
        // other programs take the line of the stars for a heading, whatever stands there
        let above = if form.kind == Kind::Org && begins_with_lines(&text, form.kind) { "\n" } else { "" };
        let below = if form.blank_lines { "\n" } else { "" };
        block(depth, format!("{above}{text}{below}"))
    }));
    let mut text = String::new();
    emit_text(&mut text, row.iter(), &Look::new(form.kind).indented(form.indent));
    text.trim_end_matches('\n').to_owned()
}

/// Does the text begin with something that is made of whole lines: code, a table, a quote, a box, properties? Behind other
/// words in its line it would be none.
pub fn begins_with_lines(text: &str, kind: Kind) -> bool {
    lsdoc::parse(text, kind.name()).first().is_some_and(is_of_lines)
}

/// The same of its end: words behind it in its last line would take it apart.
pub fn ends_with_lines(text: &str, kind: Kind) -> bool {
    lsdoc::parse(text, kind.name()).last().is_some_and(is_of_lines)
}

fn is_of_lines(part: &lsdoc::ast::Block) -> bool {
    use lsdoc::ast::Block as Is;
    !matches!(part, Is::Paragraph { .. } | Is::Bullet { .. } | Is::Heading { .. } | Is::List { .. })
}

/// These blocks with all they say, also `id::` and `collapsed::`, as they would stand in a file: read again they are the same
/// blocks (P3). What stood under one that is not among them moves out. `head`: what stands before them, if it is a whole page.
pub fn set_aside<'a>(head: &str, blocks: impl IntoIterator<Item = &'a Arc<Block>>, from: Kind, to: Kind) -> String {
    let none = Stamp::new(0, 0);
    let head = Block::new(BlockId(none), 0, head.to_owned(), none).as_head();
    let head = if from == to { head } else { head_as_block(&head, from).into_owned() };
    let mut row = vec![Arc::new(head.saying(text_in_kind(head.text(), from, to)))];
    let mut above: Vec<u16> = Vec::new();
    for block in blocks {
        above.truncate(above.partition_point(|depth| *depth < block.depth));
        let text = text_in_kind(&text_in_file(block, from), from, to);
        row.push(Arc::new(Block::new(block.id, above.len() as u16, text, block.id.0)));
        above.push(block.depth);
    }
    let look = Look::new(to);
    let page = Page::of(PageId(none), String::new(), to, row);
    // one that can't be written so is kept as it stands
    let written = write(&page, &look, &mut Stamps::of(0)).map(|written| String::from_utf8(written.bytes));
    written.ok().and_then(Result::ok).unwrap_or_else(|| emit(page.row().iter().map(|b| &**b), &look))
}

/// Such a text for a page of the other language.
pub fn set_aside_in_kind(text: &str, from: Kind, to: Kind) -> String {
    let row = read(text.as_bytes(), from, &mut Stamps::of(0)).row;
    set_aside(row[0].text(), &row[1..], from, to)
}

/// What a copy of the block says on a page of this kind, and on the clipboard, whose text is Markdown.
pub fn copy_in_kind(block: &Block, from: Kind, to: Kind) -> String {
    crate::own_lines::own_in_place(
        text_in_kind(without(block, from, &[PropertyName::ID, PropertyName::COLLAPSED]).text(), from, to),
        to,
    )
}

/// What a pasted text is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pasted {
    /// Letters for the place of the cursor.
    Words(String),
    /// The depth and the text of each block.
    Blocks(Vec<(u16, String)>),
}

/// A text from outside, for a page of this kind: an outline or headings as they would be read in a file, lines that all
/// begin with a bullet sign, or else one block for each paragraph.
pub fn pasted(text: &str, kind: Kind) -> Pasted {
    let text = with_plain_ends(text);
    let read = |kind| Some(outline(&text, kind)).filter(|parts| parts.len() > 1);
    let org = if kind == Kind::Org { read(Kind::Org) } else { None };
    if let Some(parts) = org {
        return Pasted::Blocks(of_parts(&text, &parts, Kind::Org));
    }
    let for_page = |blocks: Vec<(u16, String)>| match kind {
        Kind::Markdown => blocks,
        Kind::Org => blocks.into_iter().map(|(d, text)| (d, text_in_kind(&text, Kind::Markdown, Kind::Org))).collect(),
    };
    if let Some(parts) = read(Kind::Markdown) {
        return Pasted::Blocks(for_page(of_parts(&text, &parts, Kind::Markdown)));
    }
    if let Some(blocks) = with_bullet_signs(&text) {
        return Pasted::Blocks(for_page(blocks));
    }
    let words = text.trim_end_matches('\n');
    if words.is_empty() {
        return Pasted::Words(text); // line ends are all there is, so they are meant
    }
    if !words.contains('\n') {
        return Pasted::Words(words.to_owned()); // with the blanks around it
    }
    let mut paragraphs = paragraphs(&text, Kind::Markdown);
    match paragraphs.len() {
        0 => Pasted::Words(text),
        1 => Pasted::Words(paragraphs.remove(0)),
        _ => Pasted::Blocks(for_page(paragraphs.into_iter().map(|text| (0, text)).collect())),
    }
}

/// Clipboards change the kind of the line ends.
pub fn with_plain_ends(text: &str) -> String {
    text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n").replace('\r', "\n")
}

fn of_parts(source: &str, parts: &[Part], kind: Kind) -> Vec<(u16, String)> {
    let mut blocks = Vec::new();
    for part in parts {
        let text = part.text(source);
        if part.bullet == Bullet::Head {
            // what stands before the first bullet
            blocks.extend(paragraphs(&text, kind).into_iter().map(|text| (0, text)));
        } else {
            blocks.push((part.depth, text));
        }
    }
    blocks
}

/// The signs that other programs put before the points of a list; a star or a plus is one in Markdown, too.
const SIGNS: [char; 13] = ['*', '+', '–', '•', '◦', '▪', '▫', '‣', '⁃', '●', '○', '■', '·'];

/// `None`: not every line begins with one, or it is only one line.
fn with_bullet_signs(text: &str) -> Option<Vec<(u16, String)>> {
    let mut blocks = Vec::new();
    let mut above: Vec<usize> = Vec::new(); // how far in the points stand under which this one may be
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let words = line.trim_start();
        let stars = words.len() - words.trim_start_matches('*').len();
        let sign = if stars > 0 { stars } else { words.chars().next().filter(|c| SIGNS.contains(c))?.len_utf8() };
        let point = &words[sign..];
        if !point.is_empty() && !point.starts_with([' ', '\t', '\u{a0}']) {
            return None;
        }
        let blanks = line.len() - words.len() + stars.saturating_sub(1);
        above.truncate(above.iter().position(|a| *a >= blanks).unwrap_or(above.len()));
        blocks.push((above.len() as u16, point.trim().to_owned()));
        above.push(blanks);
    }
    (blocks.len() > 1).then_some(blocks)
}

/// Parts with blank lines between them; code, a table or a formula stays whole. What they all have in front is no word.
fn paragraphs(text: &str, kind: Kind) -> Vec<String> {
    let block = Block::new(BlockId(Stamp::new(0, 0)), 0, text.to_owned(), Stamp::new(0, 0));
    let whole = lines::together(&block, kind);
    let is_inside = |line: &Range<usize>| whole.iter().any(|w| w.start < line.start && line.start < w.end);
    let mut found: Vec<Range<usize>> = Vec::new();
    let mut is_apart = true;
    for line in lines::lines_of(text) {
        if !is_inside(&line) && text[line.clone()].trim().is_empty() {
            is_apart = true;
        } else if is_apart {
            found.push(line);
            is_apart = false;
        } else if let Some(last) = found.last_mut() {
            last.end = line.end;
        }
    }
    found.into_iter().map(|p| without_common_blanks(&text[p])).collect()
}

fn without_common_blanks(text: &str) -> String {
    let blanks = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
    let common = text.lines().filter(|l| !l.trim().is_empty()).map(blanks).min().unwrap_or(0);
    let lines: Vec<&str> = text.split('\n').map(|l| l.get(common.min(blanks(l))..).unwrap_or_default()).collect();
    lines.join("\n").trim_end_matches('\n').to_owned()
}

/// These words as a link to what is pasted over them. `None`: that is no address (or, if `blocks` may be meant, no reference),
/// or they have one in them, and another is to stand there.
pub fn pasted_over(words: &str, target: &str, blocks: bool, kind: Kind) -> Option<String> {
    let said = words.trim();
    let has_link = ["://", "](", "[[", "(("].iter().any(|sign| said.contains(sign));
    let target = target.trim();
    let is_block = blocks
        && target.strip_prefix("((").and_then(|t| t.strip_suffix("))")).is_some_and(|id| GivenId::of(id).is_usual());
    if said.is_empty() || words.contains('\n') || has_link || !(is_block || is_address(target)) {
        return None;
    }
    let link = link_over(kind, said, target);
    let start = words.len() - words.trim_start().len();
    Some(format!("{}{link}{}", &words[..start], &words[start + said.len()..]))
}

/// Would these words, alone in a block, be properties and no words?
pub fn is_only_properties(text: &str) -> bool {
    let block = Block::new(BlockId(Stamp::new(0, 0)), 0, text.to_owned(), Stamp::new(0, 0));
    let said = meaning(&block, Kind::Markdown);
    let own: usize = said.own_lines(text).iter().map(Range::len).sum();
    !said.properties.is_empty() && own >= text.trim_end().len()
}

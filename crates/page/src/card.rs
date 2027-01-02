use crate::links::{names_at, plain_name};
use crate::meaning::{alone, own, parts, that_count};
use crate::reference::id_in_name;
use crate::template::{has_sign, template_name};
use crate::{GivenId, Kind, Patch, Property, PropertyName, meaning, name_key, set_property};
use lsdoc::ast;
use rules::{Block, BlockId, Change, Edit, Letters, Page, Spot, Stamp};
use std::ops::Range;

/// What one page says to the others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    pub title: Option<String>,
    pub aliases: Vec<String>,
    /// `id::` of its blocks.
    pub ids: Vec<(GivenId, BlockId)>,
    /// Blocks that refer to a block by its `id::`; each block and id once.
    pub refers: Vec<(GivenId, BlockId)>,
    /// `template::` of its blocks, by the key of the name.
    pub templates: Vec<(String, BlockId)>,
}

pub fn card_of(page: &Page) -> Card {
    let kind = page.kind();
    let mut card = Card::default();
    (card.title, card.aliases) = names_said(page);
    for block in page.with_head() {
        let said = said_by(block, kind);
        card.ids.extend(said.id.map(|id| (id, block.id)));
        card.templates.extend(said.template.map(|name| (name, block.id)));
        card.refers.extend(said.refers.into_iter().map(|id| (id, block.id)));
    }
    card
}

/// Does a file's text give a block this id? By its letters alone: for a graph that isn't open, whose pages nobody has tried.
pub fn seems_to_give(text: &str, id: &GivenId) -> bool {
    let text = text.to_ascii_lowercase();
    text.match_indices(id.as_written()).any(|(at, _)| {
        let before = text[..at].trim_end();
        before.ends_with("id::") || before.ends_with(":id:")
    })
}

/// What one block says of blocks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Said {
    pub(crate) id: Option<GivenId>,
    pub(crate) refers: Vec<GivenId>,
    pub(crate) template: Option<String>,
}

pub(crate) fn said_by(block: &Block, kind: Kind) -> Said {
    let text = block.text();
    let mut said = Said::default();
    if has_sign(&block.whole_text(), "id:") {
        said.id = meaning(block, kind).id();
    }
    said.template = template_name(block, kind).map(|name| name_key(&name));
    if text.contains("((") || text.contains("[[id:") {
        let refs = lsdoc::refs(&alone(text, kind), kind.name());
        let by_page = refs.page.iter().filter_map(|p| id_in_name(p));
        said.refers =
            refs.block.iter().map(String::as_str).chain(by_page).map(GivenId::of).filter(GivenId::is_usual).collect();
        said.refers.sort_unstable();
        said.refers.dedup();
    }
    said
}

/// Makes the title that the page has say this, in its head; nothing if it has none, or says so already.
pub fn set_title(page: &Page, title: &str) -> Vec<Patch> {
    let has_one = lines_of_page(page).iter().any(|p| p.name == PropertyName::TITLE);
    let title = has_one.then(|| set_property(page.head(), page.kind(), &PropertyName::TITLE, Some(title)));
    title.unwrap_or_default()
}

/// The properties of a page; of each name the one that counts.
pub fn properties_of_page(page: &Page) -> Vec<Property> {
    that_count(&lines_of_page(page)).cloned().collect()
}

/// Each line in which its head says something of it.
pub fn lines_of_page(page: &Page) -> Vec<Property> {
    meaning(page.head(), page.kind()).properties
}

/// What a page says of its being published (chapter 15).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Public {
    Yes,
    No,
    Unsaid,
}

/// `public:: true` among the properties of the page marks it, and anything else there says that it is private. Each such line
/// counts, not only the last one.
pub fn is_public(page: &Page) -> Public {
    let mut said = lines_of_page(page);
    if let Some((first, words)) = head_to_be(page) {
        let first = page.block(first).expect("it is its first");
        said.extend(said_at_head(&first.whole_text()[words], page.kind()));
    }
    let values = said.iter().filter(|p| p.name == PropertyName::PUBLIC).map(|p| p.value.trim());
    let (yes, no): (Vec<_>, Vec<_>) = values.partition(|value| value.eq_ignore_ascii_case("true"));
    match () {
        _ if !no.is_empty() => Public::No,
        _ if !yes.is_empty() => Public::Yes,
        _ => Public::Unsaid,
    }
}

/// Is the word in the first lines of a page that isn't marked? Whoever wrote it may have meant a mark.
pub fn has_public_unmarked(page: &Page) -> bool {
    let has_word =
        |text: &str| text.split(|c: char| !c.is_alphanumeric()).any(|word| word.eq_ignore_ascii_case("public"));
    let first = page.blocks().next().map_or("", |first| first.text());
    is_public(page) == Public::Unsaid && [page.head().text(), first].into_iter().any(has_word)
}

/// A first block that is read as the head from the file, and what of its text would stand there: whoever typed it says something
/// of the page when he leaves it (chapter 05). Its text with all that it hides.
pub fn head_to_be(page: &Page) -> Option<(BlockId, Range<usize>)> {
    if page.begins_beyond() {
        return None; // who doesn't hold the first block leaves it to the core; the empty row above it is out of his sight as well
    }
    let mut blocks = page.blocks();
    let first = blocks.next().filter(|_| page.head().text().trim().is_empty())?;
    let words = head_in_first(&first.whole_text(), page.kind())?;
    if blocks.next().is_some_and(|below| below.depth > first.depth) {
        return None;
    }
    Some((first.id, words))
}

/// Such a block becomes the head: its letters go there, but for blank lines around them. Also the erased ones, as with Enter:
/// Redo or another window may bring them back.
pub fn becomes_head(page: &Page) -> Option<(BlockId, Edit)> {
    let (id, words) = head_to_be(page)?;
    let (hidden, block) = (page.block(id)?.hidden_letters(), page.block(id)?.showing());
    let letters = |runs| Letters { page: page.id, block: id, runs };
    let show = (!hidden.is_empty()).then(|| Change::Show { letters: letters(hidden) });
    let blank = [0..words.start, words.end..block.text().len()].into_iter().filter(|part| !part.is_empty());
    let erase = blank.map(|part| Change::Erase { letters: letters(block.letters(part)) });
    let mut edit: Vec<Change> = show.into_iter().chain(erase).collect();
    let to = Spot { page: page.id, block: page.head().id, behind: None };
    edit.push(Change::Take { letters: letters(block.all_behind(None)), to });
    edit.push(Change::Remove { page: page.id, blocks: vec![id] });
    Some((id, Edit(edit)))
}

/// Does a text that begins a page say nothing but properties of it?
pub fn says_of_page(text: &str, kind: Kind) -> bool {
    head_in_first(text, kind).is_some()
}

/// What this text says of a page before its first block.
pub(crate) fn said_at_head(text: &str, kind: Kind) -> Vec<Property> {
    let nobody = BlockId(Stamp::new(0, 0));
    meaning(&Block::new(nobody, 0, text.to_owned(), nobody.0).as_head(), kind).properties
}

/// Where the head is in the text of a first block that says nothing but properties, and none that only a block has: all but
/// blank lines before and behind it, which a file doesn't keep.
pub(crate) fn head_in_first(text: &str, kind: Kind) -> Option<Range<usize>> {
    if !text.contains(':') {
        return None; // most
    }
    let is_property = |part: &ast::Block| matches!(part, ast::Block::Properties { .. } | ast::Block::Directive { .. });
    let has_words = |part: &ast::Block| match part {
        ast::Block::Bullet { inline, .. } => !inline.is_empty(),
        ast::Block::Paragraph { span: Some(span), .. } => !text[own(*span)].trim().is_empty(),
        part => !is_property(part),
    };
    let blank = text.len() - text.trim_start().len();
    let last = text.trim_end().len();
    let words = blank..text[last..].find('\n').map_or(text.len(), |end| last + end);
    let head = &text[words.clone()];
    let as_head = lsdoc::parse_with_source_parts(head, kind.name());
    if !as_head.iter().all(is_property) || parts(&text[..words.end], kind).iter().any(has_words) {
        return None;
    }
    let said = said_at_head(head, kind);
    (!said.is_empty() && !said.iter().any(|p| p.name.is_of_block())).then_some(words)
}

/// The title it gives itself.
pub fn title_of(page: &Page) -> Option<String> {
    names_said(page).0
}

/// What a page that is no day is called: its title, or else by its file or first mention.
pub fn own_name(page: &Page) -> String {
    names_said(page).0.unwrap_or_else(|| page.name.clone())
}

/// The title and the aliases that it gives itself.
pub fn names_said(page: &Page) -> (Option<String>, Vec<String>) {
    let properties = properties_of_page(page);
    let title = properties.iter().find(|p| p.name == PropertyName::TITLE).map(|p| p.value.trim());
    let aliases = properties.iter().filter(|p| [PropertyName::ALIAS, PropertyName::ALIASES].contains(&p.name));
    let names =
        aliases.flat_map(|p| names_at(&p.value).into_iter().map(|at| plain_name(&p.value[at]).to_owned())).collect();
    (title.filter(|t| !t.is_empty()).map(str::to_owned), names)
}

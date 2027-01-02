//! What leads elsewhere in the values of properties, and how it is drawn (chapter 05).
use crate::links::{Value, names_at, value_of};
use crate::meaning::{BULLET, own, parts_of, without_signs};
use crate::paint::{LONGEST, bare, marks_in, path_in};
use crate::slots::{Met, reference, walk};
use crate::{GivenId, Kind, Mark, MarkKind, Property, PropertyLinks, PropertyName, Slot, SlotKind};
use lsdoc::ast::{self, Inline};
use rules::Block;
use std::ops::Range;

/// The names of properties that lead to a page, and the links, tags and addresses in their values, beside what `paint` finds; in bytes of the block's text.
pub fn links_in_values(block: &Block, kind: Kind, properties: &PropertyLinks) -> Vec<Mark> {
    let text = block.text();
    let mut found = Vec::new();
    if text.len() > LONGEST || !text.contains(':') {
        return found;
    }
    let mut read = |key: Range<usize>, value: Range<usize>| {
        let (Some(name), Some(said)) = (text.get(key.clone()), text.get(value.clone())) else { return };
        let page = PropertyName::of(name);
        if properties.leads_by_its_name(&page) {
            found.push(Mark { from: key.start, to: key.end, kind: MarkKind::PageLink(page.as_page().to_owned()) });
        }
        let marks = marks_of(name, said, kind, properties);
        found.extend(marks.into_iter().map(|m| Mark { from: m.from + value.start, to: m.to + value.start, ..m }));
    };
    for part in parts_of(block, kind) {
        match part {
            ast::Block::Properties { entries, .. } => entries.iter().for_each(|e| read(own(e.key), own(e.value))),
            ast::Block::Directive { key: Some(key), value_span: Some(value), .. } => read(own(key), own(value)),
            _ => {}
        }
    }
    found
}

/// A value as it is read: its links without their signs. `quoted`: what stands at a reference to this block.
pub fn value_as_read(
    property: &Property,
    kind: Kind,
    properties: &PropertyLinks,
    quoted: &dyn Fn(&GivenId) -> Option<String>,
) -> String {
    let said = property.value.trim();
    let marks = marks_of(&property.spelled, said, kind, properties);
    let mut references = Vec::new();
    references_in_value(said, 0..said.len(), kind, &mut references);
    let (mut read, mut from) = (String::new(), 0);
    for slot in references {
        let SlotKind::Reference(id) = &slot.what else { continue };
        if let Some(words) = quoted(id) {
            read.push_str(&without_signs(said, from..slot.from, &marks, &[]));
            read.push_str(&words);
            from = slot.to;
        }
    }
    read + &without_signs(said, from..said.len(), &marks, &[])
}

/// A value with what is to be drawn in it, as `paint` and `slots` give it for the text of a block.
pub fn value_painted(property: &Property, kind: Kind, properties: &PropertyLinks) -> (String, Vec<Mark>, Vec<Slot>) {
    let said = property.value.trim().to_owned();
    let (marks, mut references) = (marks_of(&property.spelled, &said, kind, properties), Vec::new());
    references_in_value(&said, 0..said.len(), kind, &mut references);
    (said, marks, references)
}

/// A value's parts; the parser counts from a bullet on, as for the words of a block.
pub(crate) fn inline_of(said: &str, kind: Kind) -> Vec<Inline> {
    debug_assert_eq!("- ".len(), BULLET);
    lsdoc::inline(&format!("- {said}"), kind.name())
}

fn marks_of(name: &str, said: &str, kind: Kind, properties: &PropertyLinks) -> Vec<Mark> {
    let name = PropertyName::of(name);
    if properties.without_links.contains(&name) {
        return vec![];
    }
    match value_of(&name, said, properties) {
        Value::Literal => vec![],
        Value::Names(_) => names_at(said).into_iter().flat_map(|part| marks_of_name(&name, said, part)).collect(),
        Value::Text => {
            let is_link = |i: &Inline| {
                matches!(i, Inline::Link { .. } | Inline::NestedLink { .. } | Inline::Tag { .. } | Inline::Email { .. })
            };
            let inline = inline_of(said, kind).into_iter().filter(is_link).collect();
            marks_in(said, kind, &[ast::Block::Paragraph { inline, span: None }])
        }
    }
}

/// The references to blocks that have no words of their own, in the value of a property; they come as in any other text. What
/// stands in quotes there is no reference (chapter 05).
pub(crate) fn references_in_value(text: &str, value: Range<usize>, kind: Kind, found: &mut Vec<Slot>) {
    let Some(said) = text.get(value.clone()) else { return };
    let bare = said.trim();
    if bare.starts_with('"') && bare.ends_with('"') {
        return;
    }
    let words = [ast::Block::Paragraph { inline: inline_of(said, kind), span: None }];
    walk(&words, &mut |met| {
        let Met::Words(inline) = met else { return };
        let slot = reference(inline, kind);
        found.extend(slot.map(|s| Slot { from: s.from + value.start, to: s.to + value.start, ..s }));
    });
}

/// One of a list of names; `part`: without the brackets that may stand around it.
fn marks_of_name(property: &PropertyName, said: &str, part: Range<usize>) -> Vec<Mark> {
    let name = &said[part.clone()];
    let is_tag = name.starts_with('#') || *property == PropertyName::TAGS;
    let to = name.strip_prefix('#').map_or(name, bare).trim().to_owned();
    let mark = |from, to, kind| Mark { from, to, kind };
    let path = path_in(name, &to).map(|path| Mark { from: part.start + path.from, to: part.start + path.to, ..path });
    let kind = if is_tag { MarkKind::Tag(to) } else { MarkKind::PageLink(to) };
    if !(said[..part.start].ends_with("[[") && said[part.end..].starts_with("]]")) {
        return std::iter::once(mark(part.start, part.end, kind)).chain(path).collect();
    }
    let (from, to) = (part.start - 2, part.end + 2);
    let signs = [mark(from, part.start, MarkKind::Sign), mark(part.end, to, MarkKind::Sign)];
    std::iter::once(mark(from, to, kind)).chain(signs).chain(path).collect()
}

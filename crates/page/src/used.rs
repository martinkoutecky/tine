//! How properties are used: names, and single values, for whoever is to write more of them (chapter 05).
use crate::{How, Kind, PropertyLinks, PropertyName, link_to, links_in, meaning, tag_to};
use rules::Block;

/// Each property of the block, and how it is spelled there, with its single things: a value that holds links has these, any other is one. Not those that
/// Logseq and this program keep for themselves.
pub fn used_in(block: &Block, kind: Kind, properties: &PropertyLinks) -> Vec<((PropertyName, String), Vec<String>)> {
    let text = block.text();
    if !text.contains(':') {
        return vec![];
    }
    let used = meaning(block, kind).properties.into_iter().filter(|p| !p.name.is_bookkeeping());
    let mut links = None;
    used.map(|p| {
        let links = links.get_or_insert_with(|| links_in(block, kind, properties)).iter();
        let is_thing = |how: How| how == How::Alias || how != How::Key && how.is_link();
        // the name of a template is one, whatever is in it (`Directory::template_named`)
        // and what a hidden line leads to has no place
        let within = links.filter(|l| {
            p.name != PropertyName::TEMPLATE
                && !l.at.is_empty()
                && is_thing(l.how)
                && p.line.start <= l.at.start
                && l.at.end <= p.line.end
        });
        let mut things: Vec<String> = within
            .map(|l| match l.how {
                How::Tag => tag_to(&l.name),
                How::InTags | How::Alias => l.name.clone(),
                _ => link_to(&l.name),
            })
            .collect();
        let whole = p.value.trim();
        if things.is_empty() && !whole.is_empty() {
            things.push(whole.to_owned());
        }
        ((p.name, p.spelled), things)
    })
    .collect()
}

//! How properties are used: names, and single values, for whoever is to write more of them (chapter 05).
use crate::hidden::said_apart;
use crate::{How, Kind, Link, Property, PropertyLinks, PropertyName, link_to, links_in, meaning, tag_to};
use rules::Block;

/// Each property of the block, and how it is spelled there, with its single things: a value that holds links has these, any other is one. Not those that
/// Logseq and this program keep for themselves.
pub fn used_in(block: &Block, kind: Kind, properties: &PropertyLinks) -> Vec<((PropertyName, String), Vec<String>)> {
    if !block.whole_text().contains(':') {
        return vec![];
    }
    // a hidden line has no place in the text: it is asked by itself
    let is_used = |p: &Property| !p.name.is_bookkeeping() && !p.line.is_empty();
    let used = meaning(block, kind).properties.into_iter().filter(is_used);
    let mut links = None;
    let seen = used.map(|p| {
        let links = links.get_or_insert_with(|| links_in(block, kind, properties)).iter();
        let is_thing = |how: How| how == How::Alias || how != How::Key && how.is_link();
        // the name of a template is one, whatever is in it (`Directory::template_named`)
        let is_within = |l: &&Link| {
            p.name != PropertyName::TEMPLATE && is_thing(l.how) && p.line.start <= l.at.start && l.at.end <= p.line.end
        };
        let within = links.filter(is_within);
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
    });
    seen.chain(said_apart(block).iter().flat_map(|line| used_in(line, kind, properties))).collect()
}

//! A reference to a block, as it is written in another, and what can come in its place (chapter 04).
use crate::format::link_signs;
use crate::in_kind::text_in_kind;
use crate::{GivenId, Kind, Mark, MarkKind, Patch, Settings, SlotKind, links_in_values, meaning, paint, quoted, slots};
use lsdoc::ast::Url;
use rules::Block;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub part: Range<usize>,
    pub id: GivenId,
    /// Its own words, if it has some.
    pub label: Option<Range<usize>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum InItsPlace {
    /// What the block says; what is the block's own, as its state and its properties, stays there.
    Words,
    Embed,
    /// The reference itself with words of its own: at first those of the block.
    Label,
    /// A reference with words of its own leaves them.
    Nothing,
}

impl InItsPlace {
    /// It has to be known what the block says.
    pub fn needs_block(self) -> bool {
        matches!(self, InItsPlace::Words | InItsPlace::Label)
    }
}

/// The id, if this leads to a block: `((id))`, in Org also `[[id:id]]`, and both with words of their own. Only an id as the
/// programs give them (`GivenId::is_usual`): what else stands so between brackets is words, as in Logseq.
pub(crate) fn id_in(url: &Url, kind: Kind) -> Option<&str> {
    match url {
        Url::BlockRef { v } => usual(v),
        Url::PageRef { v } => id_in_name(v),
        Url::Search { v } if kind == Kind::Org => id_in_name(v),
        Url::Complex { protocol: Some(protocol), link: Some(id) } if protocol == "id" && kind == Kind::Org => usual(id),
        _ => None,
    }
}

/// The same of what stands between the brackets of a link to a page: `id:id`, `((id))`, in Org perhaps with `][words` behind.
pub fn id_in_name(name: &str) -> Option<&str> {
    let name = name.split("][").next().unwrap_or_default();
    usual(name.strip_prefix("id:").or_else(|| name.strip_prefix("((")?.strip_suffix("))"))?)
}

fn usual(id: &str) -> Option<&str> {
    GivenId::of(id).is_usual().then_some(id)
}

/// The innermost one in which this part of the block lies.
pub fn reference_at(block: &Block, kind: Kind, part: &Range<usize>) -> Option<Reference> {
    let mut marks = paint(block, kind);
    marks.extend(links_in_values(block, kind, &Settings::default().properties));
    let is_around = |m: &&Mark| m.from <= part.start && part.end <= m.to;
    let links = marks.iter().filter(is_around).filter_map(|m| match &m.kind {
        MarkKind::BlockLink(id) => Some((m.from..m.to, id.clone())),
        _ => None,
    });
    let (part, id) = links.min_by_key(|(part, _)| part.len())?;
    let is_bare = |s: &crate::Slot| matches!(s.what, SlotKind::Reference(_)) && (s.from..s.to) == part;
    let signs = || marks.iter().filter(|m| m.kind == MarkKind::Sign && part.start <= m.from && m.to <= part.end);
    let label = (!slots(block, kind).iter().any(is_bare)).then(|| {
        let from = signs().find(|m| m.from == part.start).map_or(part.start, |m| m.to);
        from..signs().filter(|m| m.to == part.end).map(|m| m.from).min().unwrap_or(part.end).max(from)
    });
    Some(Reference { part, id, label })
}

/// In order; none, if nothing would be another. `of`: the block it leads to. And where the cursor belongs then.
pub fn in_its_place(
    block: &Block,
    kind: Kind,
    reference: &Reference,
    of: Option<(&Block, Kind)>,
    into: InItsPlace,
) -> (Vec<Patch>, usize) {
    let text = block.text();
    let Reference { part, id, label } = reference;
    let all = |new: String| {
        let end = part.start + new.len();
        (vec![Patch { part: part.clone(), text: new }], end)
    };
    match into {
        InItsPlace::Embed => all(id.reference(true)),
        InItsPlace::Words => {
            all(of.map_or(String::new(), |(of, its)| words_of(of, its, kind, &around(block, kind, part))))
        }
        InItsPlace::Label if label.is_some() => (vec![], part.end),
        InItsPlace::Label => {
            let words = of.map_or(String::new(), |(of, its)| quoted(of, its, &[]).words());
            let words = words.replace(['[', ']', '\n'], " ");
            let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
            let address = if kind == Kind::Org { format!("id:{id}") } else { id.reference(false) };
            let (before, behind) = link_signs(kind, &address);
            let at = part.start + before.len() + words.len();
            (all(before + &words + &behind).0, at)
        }
        InItsPlace::Nothing => match label {
            Some(label) => {
                let gone = [part.start..label.start, label.end..part.end];
                let patches =
                    gone.into_iter().filter(|g| !g.is_empty()).map(|part| Patch { part, text: String::new() });
                (patches.collect(), part.start + label.len())
            }
            None => {
                let is_blank = |c: Option<char>| c.is_none_or(char::is_whitespace);
                let behind = text[part.end..].starts_with(' ');
                let takes_blank = behind && is_blank(text[..part.start].chars().next_back());
                let part = part.start..part.end + usize::from(takes_blank);
                (vec![Patch { part: part.clone(), text: String::new() }], part.start)
            }
        },
    }
}

/// What stands round it decides how several lines come there.
enum Around {
    /// Nothing else is in its line, which begins with these blanks.
    Alone(String),
    /// They would tear apart what they come into.
    Words,
}

fn around(block: &Block, kind: Kind, part: &Range<usize>) -> Around {
    let text = block.text();
    let from = text[..part.start].rfind('\n').map_or(0, |n| n + 1);
    let to = text[part.end..].find('\n').map_or(text.len(), |n| part.end + n);
    let is_alone = text[from..part.start].trim().is_empty() && text[part.end..to].trim().is_empty();
    let is_in = |m: &Mark| m.from <= part.start && part.end <= m.to && !matches!(m.kind, MarkKind::BlockLink(_));
    if is_alone && !paint(block, kind).iter().any(is_in) {
        Around::Alone(text[from..part.start].to_owned())
    } else {
        Around::Words
    }
}

fn words_of(block: &Block, kind: Kind, to: Kind, around: &Around) -> String {
    let said = meaning(block, kind);
    // behind the signs of a heading, the state and the priority
    let words = said.words(block.text(), said.words_from(block.text()));
    let text: String = words.into_iter().map(|part| &block.text()[part]).collect();
    let text = text_in_kind(text.trim(), kind, to);
    match around {
        Around::Alone(indent) => text.replace('\n', &format!("\n{indent}")),
        Around::Words => text.split('\n').map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" "),
    }
}

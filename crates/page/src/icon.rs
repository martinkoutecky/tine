//! The icon a page gives itself (chapter 04): `tine.icon::`, else Logseq's `icon::`.
use crate::meaning::parts;
use crate::slots::{SlotKind, picture, picture_in_graph};
use crate::{Kind, PropertyName, properties_of_page};
use lsdoc::ast;
use rules::Page;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Icon {
    /// An emoji or a few letters.
    Words(String),
    /// The way to a picture from the graph's folder.
    Picture(String),
}

/// So many letters are few. An emoji may be made of more signs than one sees.
const LETTERS: usize = 4;
const SIGNS: usize = 12;

pub fn icon_of(page: &Page) -> Option<Icon> {
    // most pages have none, and need not be read for it
    if !page
        .row()
        .iter()
        .filter(|b| b.is_here())
        .take(2)
        .any(|b| b.whole_text().contains(PropertyName::LOGSEQS_ICON.as_page()))
    {
        return None;
    }
    let said = properties_of_page(page);
    let of = |name| said.iter().find(|p| p.name == name).map(|p| p.value.trim()).filter(|v| !v.is_empty());
    let value = of(PropertyName::ICON).or_else(|| of(PropertyName::LOGSEQS_ICON))?;
    icon_from(value, page.kind())
}

/// What this means as an icon.
pub fn icon_from(value: &str, kind: Kind) -> Option<Icon> {
    let shown = || match parts(value, kind).as_slice() {
        [ast::Block::Paragraph { inline, .. } | ast::Block::Bullet { inline, .. }] => {
            inline.iter().find_map(|i| picture(i, kind))
        }
        _ => None,
    };
    if let Some(file) = picture_in_graph(value) {
        return Some(Icon::Picture(file));
    }
    if let Some(SlotKind::Picture { file, .. }) = shown().map(|slot| slot.what) {
        return Some(Icon::Picture(file));
    }
    let word = value.split_whitespace().next()?;
    let most = if word.chars().all(char::is_alphanumeric) { LETTERS } else { SIGNS };
    Some(Icon::Words(word.chars().take(most).collect()))
}

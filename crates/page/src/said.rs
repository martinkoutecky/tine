//! What the properties of a block or of a page say, for whoever compares them (chapter 05).
use crate::card::properties_of_page;
use crate::links::names_in_value;
use crate::{Kind, Property, PropertyLinks, PropertyName, meaning};
use rules::{Block, Page};

/// One property. When a name stands more than once, the last one counts, and only that is given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub name: PropertyName,
    pub value: String,
    /// The names of pages in the value: if there are any, it is these and not a text.
    pub names: Vec<String>,
}

pub fn said_in(block: &Block, kind: Kind, properties: &PropertyLinks) -> Vec<Said> {
    if !block.whole_text().contains(':') {
        return vec![];
    }
    of_each(meaning(block, kind).values(), kind, properties)
}

/// Those of the page itself.
pub fn said_by_page(page: &Page, properties: &PropertyLinks) -> Vec<Said> {
    of_each(properties_of_page(page).iter(), page.kind(), properties)
}

fn of_each<'a>(all: impl Iterator<Item = &'a Property>, kind: Kind, properties: &PropertyLinks) -> Vec<Said> {
    let said = |p: &Property| Said {
        name: p.name.clone(),
        value: p.value.trim().to_owned(),
        names: names_in_value(&p.name, &p.value, kind, properties),
    };
    all.map(said).collect()
}

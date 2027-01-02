//! What a page says about lists of links: `filters:: {"name" true, "other" false}`, by what the user has narrowed the list of
//! what links to it; `tine.favorites:: true`, that its own links are no mentions.
use crate::edn::{self, Edn};
use crate::{PropertyName, meaning, properties_of_page};
use rules::Page;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Names of pages, and states of tasks (`TODO`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Filters {
    /// All of these are to be there,
    #[ts(as = "Vec<crate::PageName>")]
    pub with: Vec<String>,
    /// and none of these.
    #[ts(as = "Vec<crate::PageName>")]
    pub without: Vec<String>,
}

/// Does the page arrange the user's favorites? It mentions nobody (chapter 04).
pub fn is_favorites(page: &Page) -> bool {
    if !page.head().whole_text().to_ascii_lowercase().contains("favorites") {
        return false;
    }
    let all = meaning(page.head(), page.kind());
    let said = |name: &PropertyName| all.value(name) == Some("true");
    [PropertyName::FAVORITES, PropertyName::of("tine/favorites")].iter().any(said)
}

/// Does it say how Tine is arranged: the favorites, what shows with today, or what is published? Also where that stands in its
/// first block.
pub fn is_arrangement(page: &Page) -> bool {
    let names = ["favorites", "journal-sections", "exports"].map(|of| [format!("tine.{of}"), format!("tine/{of}")]);
    let is_one = |name: &PropertyName| names.iter().flatten().any(|one| name == &PropertyName::of(one));
    page.with_head().take(2).any(|block| meaning(block, page.kind()).property_lines().iter().any(|p| is_one(&p.name)))
}

impl Filters {
    /// What the page says; nothing if that cannot be read.
    pub fn of(page: &Page) -> Self {
        let mut filters = Filters::default();
        let said = properties_of_page(page).into_iter().find(|p| p.name == PropertyName::FILTERS);
        let value = said.and_then(|p| edn::read(&p.value));
        if let Some(Edn::Map(entries)) = value {
            for (name, is_wanted) in entries {
                if let (Some(name), Some(is_wanted)) = (name.text(), is_wanted.yes()) {
                    if is_wanted { &mut filters.with } else { &mut filters.without }.push(name.to_owned());
                }
            }
        }
        filters
    }

    pub fn are_none(&self) -> bool {
        self.with.is_empty() && self.without.is_empty()
    }

    /// As Logseq writes them, which knows the names by their small letters. `None`: there are none.
    pub fn as_written(&self) -> Option<String> {
        let entry = |(name, is_wanted): (&String, bool)| format!("{} {is_wanted}", edn::quoted(&name.to_lowercase()));
        let all = self.with.iter().map(|n| (n, true)).chain(self.without.iter().map(|n| (n, false)));
        let entries: Vec<String> = all.map(entry).collect();
        (!entries.is_empty()).then(|| format!("{{{}}}", entries.join(", ")))
    }
}

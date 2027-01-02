use super::{Act, SetProperty};
use crate::draft::{Done, Draft};
use page::{Icon, Kind, PropertyName, icon_from, properties_of_page};
use rules::PageId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Gives the page an icon, or takes it away, Logseq's too (chapter 04). Letters go where Logseq has them, if it has any there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SetIcon {
    pub page: PageId,
    /// An emoji, a few letters, or a link to a picture of the graph.
    pub icon: Option<String>,
}

impl Act for SetIcon {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let icon = self.icon.as_deref().map(str::trim).filter(|icon| !icon.is_empty());
        let page = draft.page(self.page)?;
        let kind = page.kind();
        let has_logseqs = properties_of_page(page).iter().any(|p| p.name == PropertyName::LOGSEQS_ICON);
        let picture = icon.and_then(|icon| icon_from(icon, kind)).and_then(|icon| match icon {
            Icon::Picture(file) => Some(file),
            Icon::Words(_) => None,
        });
        // a link, so that the picture counts as used and moves along
        let link = picture.map(|file| match kind {
            Kind::Markdown => format!("![](../{file})"),
            Kind::Org => format!("[[../{file}]]"),
        });
        let mut set = |name, value: Option<&str>| {
            let value = value.map(str::to_owned);
            SetProperty { page: self.page, block: None, name, value, sent: None }.act(draft)
        };
        match (icon, link) {
            (None, _) => {
                set(PropertyName::LOGSEQS_ICON, None)?;
                set(PropertyName::ICON, None)
            }
            // Logseq would print it as text
            (Some(_), Some(link)) => set(PropertyName::ICON, Some(&link)),
            // both programs show the same, by one line
            (icon, None) if has_logseqs => {
                set(PropertyName::ICON, None)?;
                set(PropertyName::LOGSEQS_ICON, icon)
            }
            (icon, None) => set(PropertyName::ICON, icon),
        }
    }
}

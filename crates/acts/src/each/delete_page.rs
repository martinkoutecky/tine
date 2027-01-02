use super::Act;
use super::delete::tell_links;
use crate::draft::{Done, Draft, Stop};
use crate::links::lead_nowhere;
use crate::{Reason, Told};
use page::{Print, own_name, print_of_page};
use rules::{BlockId, By, Change, Letters, Page, PageId, Run};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The page goes with all that stands on it by now, and its file to the trash: here the page was meant and not its
/// words, so C6 does not hold. Afterwards it is a page without a file, and whoever types there begins it anew (R5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DeletePage {
    pub page: PageId,
    /// What it said when the user was asked (`page::print_of_page`).
    pub print: Print,
    /// As the question called it (`Directory::unmistakable`); `None`: nobody was asked.
    #[ts(as = "Option<page::PageName>")]
    pub called: Option<String>,
}

impl Act for DeletePage {
    on_its_page!();
    no_own_text!();

    fn costs_more(&self) -> &'static [(By, &'static str)] {
        &[(By::Page, "all of it goes")]
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let page = draft.page(self.page)?.clone();
        if page.file.is_none() {
            return Err(Stop::Refused(Reason::NoFile(page.id)));
        }
        // by now it has another name, or a second file has this one: that was not asked
        let directory = draft.directory.ok_or(Stop::NotHere)?;
        if self.called.is_some() && directory.unmistakable(page.id) != self.called {
            return Err(Stop::Refused(Reason::NotAsAsked));
        }
        if print_of_page(&page) != self.print {
            draft.told.push(Told::HadChanged { page: page.id });
        }
        draft.told.push(Told::PageDeleted { name: own_name(&page) });
        all_goes(&page).into_iter().for_each(|change| draft.make(change));
        // links to the page by its name stay, and lead to a page without a file (chapter 04)
        tell_links(draft, lead_nowhere);
        Ok(())
    }
}

/// All that stands on the page, and its file.
pub fn all_goes(page: &Page) -> Vec<Change> {
    let (head, id) = (page.head(), page.id);
    let letters = |runs: Vec<Run>| Some(Letters { page: id, block: head.id, runs }).filter(|l| !l.runs.is_empty());
    let show = letters(head.hidden_letters()).map(|letters| Change::Show { letters });
    let words = letters(head.whole_letters()).map(|letters| Change::Erase { letters });
    let blocks: Vec<BlockId> = page.blocks().map(|b| b.id).collect();
    let blocks = (!blocks.is_empty()).then_some(Change::Remove { page: id, blocks });
    show.into_iter().chain(words).chain(blocks).chain([Change::File { page: id, file: None }]).collect()
}

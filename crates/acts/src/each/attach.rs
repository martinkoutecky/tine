use super::{Act, Paste, PasteAt};
use crate::Reason;
use crate::draft::{Done, Draft, Stop};
use page::link_to_file;
use rules::{Block, Letters, PageId, Stand};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Links to files that one has brought (C9), each in a line, where one was then. It is wished at once, while the files are on
/// their way; only the authority knows when they lie beside the notes, and writes in where (T17).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Attach {
    pub at: PasteAt,
    /// Selected letters that go.
    pub instead_of: Option<Letters>,
    /// None of them came: nothing happens.
    pub files: Vec<Attached>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Attached {
    /// The number by which its window brings it.
    pub number: u64,
    /// What it was called where it came from.
    pub name: String,
    /// The way to it from the graph's folder, once it stands there whole.
    pub file: Option<String>,
}

impl Attach {
    /// Right behind one a picture would be none: Logseq reads `word![](file)` as "word!" and a link. The letters that go don't count.
    fn is_behind_a_letter(&self, block: &Block, at: usize) -> bool {
        let runs = self.instead_of.iter().flat_map(|letters| &letters.runs);
        let goes = |at: usize| block.behind(at).is_some_and(|letter| runs.clone().any(|run| run.holds(letter)));
        let before = block.text()[..at].char_indices().rev().find(|(i, c)| !goes(i + c.len_utf8()));
        before.is_some_and(|(_, c)| !c.is_whitespace())
    }

    /// Cut, deleted, or its page is: a link brings nothing of it back, as it is no text of the user's (T17). What was only moved
    /// or joined to another block takes the link along, unless it was put in front of the first letter.
    fn is_gone(&self, draft: &Draft) -> bool {
        let is_here =
            |page: PageId, position: usize| draft.pages.get(page).is_some_and(|p| p.row()[position].is_here());
        match &self.at {
            PasteAt::Spot(spot) => {
                matches!(draft.pages.stand(*spot), Stand::At { page, position, .. } if !is_here(page, position))
            }
            PasteAt::Blocks { page, blocks } => !blocks.iter().any(|b| match draft.pages.find(*page, *b) {
                Stand::At { page, position, .. } => is_here(page, position),
                Stand::Never => true, // the empty row under a page: it can't have been taken away
                Stand::NotHeld(_) => false,
            }),
        }
    }
}

impl Act for Attach {
    fn pages(&self) -> Vec<PageId> {
        vec![match &self.at {
            PasteAt::Spot(spot) => spot.page,
            PasteAt::Blocks { page, .. } => *page,
        }]
    }
    // Only names: the file lies beside the notes, whatever becomes of this.
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let files = self.files.iter().map(|a| Some((a.file.as_ref()?, &a.name)));
        let files: Vec<_> = files.collect::<Option<_>>().ok_or(Stop::NotHere)?;
        if files.is_empty() {
            return Ok(());
        }
        if self.is_gone(draft) {
            let files = files.into_iter().map(|(file, _)| file.clone()).collect();
            return Err(Stop::Refused(Reason::PlaceIsGone { files }));
        }
        let (page, is_glued) = match &self.at {
            PasteAt::Spot(spot) => match draft.stand(*spot) {
                Stand::NotHeld(_) => return Err(Stop::NotHere),
                Stand::Never => (spot.page, false),
                // it may have been moved meanwhile
                Stand::At { page, position, at } => {
                    (page, self.is_behind_a_letter(&draft.page(page)?.row()[position], at))
                }
            },
            PasteAt::Blocks { page, .. } => (*page, false),
        };
        let page = draft.page(page)?.clone();
        let link = |(file, name): (&String, &String)| link_to_file(&page, draft.settings, file, name);
        let links = files.into_iter().map(link).collect::<Vec<_>>().join("\n");
        let text = if is_glued { format!(" {links}") } else { links };
        Paste { at: self.at.clone(), text, instead_of: self.instead_of.clone(), clip: None, is_plain: false }.act(draft)
    }
}

use super::Act;
use crate::arrange::go;
use crate::draft::{Done, Draft, Stop};
use crate::found::Found;
use crate::{DayStayed, Reason, Told};
use page::{
    Answer, Kind, has_words, heading_of_carried, is_heading_of_carried, is_only_heading_of_carried, is_open_task,
    meaning, templates_in, words_over,
};
use rules::{Block, BlockId, By, Change, Fresh, Page, PageId, Place};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use std::sync::Arc;
use ts_rs::TS;

/// The unfinished tasks of earlier days go to the day that is today when it is wished for (06), each with all that is under
/// it; they stay the blocks they are.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Carry {
    pub from: FromDays,
    /// What stands over a task comes along: the block itself if nothing else stays under it, else its words once more.
    pub with_outline: bool,
    /// They come under a heading of their own, one for all that is carried to this day.
    pub under_heading: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum FromDays {
    /// This one.
    Page(PageId),
    /// The last one before today on which anything stands.
    LastWithNotes,
    /// So many before today, counted by the calendar.
    Last(u32),
}

impl Act for Carry {
    fn pages(&self) -> Vec<PageId> {
        if let FromDays::Page(page) = self.from { vec![page] } else { vec![] }
    }
    no_own_text!();
    fn goes_without(&self) -> bool {
        true
    }
    fn costs_more(&self) -> &'static [(By, &'static str)] {
        &[(By::Page, "the unfinished tasks of the whole day are looked for")]
    }
    fn act(&self, draft: &mut Draft) -> Done {
        let directory = draft.directory.ok_or(Stop::NotHere)?;
        let day = draft.wish.given.time.day;
        let name = directory.name_of_day(day);
        let Answer::Is(Some(today)) = directory.page_named(&name) else { return Err(Stop::NotHere) };
        let (mut tasks, mut stayed) = (0, Vec::new());
        let days = self.days(draft)?;
        for from in days.iter().copied() {
            let page = draft.page(from)?.clone();
            let kind = page.kind();
            let goes =
                Tree { page: &page, templates: templates_in(&page), kind, with_outline: self.with_outline }.goes();
            if let Some((_, why)) = draft.shut.iter().find(|(page, _)| *page == from) {
                // if it says nothing its file may never have been read
                if !goes.is_empty() || page.says_nothing() {
                    stayed.push((from, why.clone()));
                }
                continue;
            }
            if goes.is_empty() {
                continue;
            }
            let before = (draft.pages.clone(), draft.edit.0.len(), draft.told.len());
            match self.carry(draft, &page, &goes, today) {
                Ok(()) => tasks += goes.iter().map(|g| g.count(&page, kind)).sum::<u32>(),
                // it would leave the day, or today, with other properties of the page: then this day stays as it is
                Err(Stop::Refused(why)) if !matches!(self.from, FromDays::Page(_)) => {
                    draft.pages = before.0;
                    draft.edit.0.truncate(before.1);
                    draft.told.truncate(before.2);
                    stayed.push((from, why));
                }
                Err(stop) => return Err(stop),
            }
        }
        if tasks > 0 || stayed.is_empty() {
            let is_one = !matches!(self.from, FromDays::Last(_));
            let only = days.first().filter(|_| is_one).and_then(|day| directory.name_of(*day));
            let none_on = only.filter(|_| tasks == 0).map(str::to_owned);
            draft.told.push(Told::Carried { tasks, to: name, none_on });
        }
        if !stayed.is_empty() {
            let day = |(page, why)| DayStayed { name: directory.name_of(page).unwrap_or_default().to_owned(), why };
            draft.told.push(Told::TasksStayed { days: stayed.into_iter().map(day).collect() });
        }
        Ok(())
    }
}

impl Carry {
    /// The oldest first.
    fn days(&self, draft: &Draft) -> Done<Vec<PageId>> {
        let directory = draft.directory.ok_or(Stop::NotHere)?;
        let today = draft.wish.given.time.day;
        let before = |count| match directory.days_before(today, count) {
            Answer::NotYet => Err(Stop::NotHere),
            Answer::Is(days) => Ok(days),
        };
        match self.from {
            FromDays::Page(page) if directory.day_of(page).is_some_and(|day| day < today) => Ok(vec![page]),
            FromDays::Page(_) => Err(Stop::Refused(Reason::NoDay)),
            FromDays::Last(count) => {
                let mut days: Vec<PageId> = before(Some(count))?.collect();
                days.reverse();
                Ok(days)
            }
            FromDays::LastWithNotes => {
                let is_shut = |page: PageId| draft.shut.iter().any(|(shut, _)| *shut == page);
                let is_it = |p: &PageId| is_shut(*p) || draft.pages.get(*p).is_some_and(|p| has_words(p));
                Ok(before(None)?.find(is_it).into_iter().collect())
            }
        }
    }

    fn carry(&self, draft: &mut Draft, from: &Arc<Page>, goes: &[Goes], today: PageId) -> Done {
        let mut place = self.place(draft, today)?;
        put(draft, from, goes, &mut place)?;
        // a heading of an earlier time under which nothing is left
        let left = draft.page(from.id)?.clone();
        let kind = left.kind();
        let had_some = |b: &&Arc<Block>| from.position(b.id).is_some_and(|i| has_any_under(from, i));
        let is_left = |b: &&Arc<Block>| left.position(b.id).is_some_and(|i| !has_any_under(&left, i));
        // with a line more it is the user's, or may be linked to
        let is_ours = |b: &&Arc<Block>| is_only_heading_of_carried(b, kind);
        let empty = left.blocks().filter(is_ours).filter(had_some).filter(is_left);
        let blocks: Vec<BlockId> = empty.map(|b| b.id).collect();
        if !blocks.is_empty() {
            draft.make(Change::Remove { page: from.id, blocks });
        }
        Ok(())
    }

    /// Behind all that stands on the day, or under the heading there.
    fn place(&self, draft: &mut Draft, today: PageId) -> Done<Place> {
        let page = draft.page(today)?.clone();
        let is_blank = |b: &Block| b.says_nothing();
        let top: Vec<usize> =
            (1..page.row().len()).filter(|i| page.row()[*i].is_here() && page.row()[*i].depth == 0).collect();
        // an empty bullet at the end is where he goes on writing
        let last = top.iter().rfind(|i| !is_blank(&page.row()[**i]) || has_any_under(&page, **i));
        let end = Place { page: today, under: None, after: last.map(|i| page.row()[*i].id) };
        if !self.under_heading {
            return Ok(end);
        }
        let kind = page.kind();
        if let Some(position) = top.into_iter().find(|i| is_heading_of_carried(&page.row()[*i], kind)) {
            let heading = Found { page: page.clone(), position };
            draft.unfold(today, Some(heading.id()))?;
            return Ok(Place { page: today, under: Some(heading.id()), after: heading.children().last().copied() });
        }
        let heading = put_words(draft, end, heading_of_carried(kind))?;
        Ok(Place { page: today, under: Some(heading), after: None })
    }
}

fn has_any_under(page: &Page, position: usize) -> bool {
    page.row()[position + 1..page.end_of(position)].iter().any(|b| b.is_here())
}

/// A new block with these words.
fn put_words(draft: &mut Draft, place: Place, text: String) -> Done<BlockId> {
    let (id, first) = (draft.stamps.block(), draft.stamps.take(text.len()).first);
    draft.make(Change::Put { place, blocks: vec![Fresh { id, depth: 0, text, first }] });
    draft.formed(place.page, id)?;
    Ok(id)
}

/// What goes from a day, in its order.
enum Goes {
    /// This block and all under it.
    Whole(BlockId),
    /// The block stays, and its words stand once more over what goes from under it.
    From(BlockId, Vec<Goes>),
}

impl Goes {
    fn count(&self, page: &Page, kind: Kind) -> u32 {
        match self {
            Goes::Whole(block) => {
                let at = page.position(*block).expect("it was found there");
                let all = page.row()[at..page.end_of(at)].iter();
                all.filter(|b| b.is_here() && is_open_task(b, kind)).count() as u32
            }
            Goes::From(_, under) => under.iter().map(|g| g.count(page, kind)).sum(),
        }
    }
}

/// Of this block and those under it the ones over an open task that stands in no other.
fn over_tasks(page: &Page, root: BlockId) -> Vec<BlockId> {
    let kind = page.kind();
    let at = page.position(root).expect("it was found there");
    let mut over: Vec<(u16, BlockId)> = Vec::new();
    let mut found = Vec::new();
    let mut task: Option<u16> = None;
    for block in page.row()[at..page.end_of(at)].iter().filter(|b| b.is_here()) {
        if task.is_some_and(|depth| block.depth > depth) {
            continue;
        }
        task = None;
        over.retain(|(depth, _)| *depth < block.depth);
        if is_open_task(block, kind) {
            task = Some(block.depth);
            found.extend(over.drain(..).map(|(_, id)| id));
        } else {
            over.push((block.depth, block.id));
        }
    }
    found
}

fn put(draft: &mut Draft, from: &Arc<Page>, goes: &[Goes], place: &mut Place) -> Done {
    let mut left = goes;
    while let Some(first) = left.first() {
        let whole = |g: &Goes| if let Goes::Whole(block) = g { Some(*block) } else { None };
        let together: Vec<BlockId> = left.iter().map_while(whole).collect();
        left = &left[together.len().max(1)..];
        if let Some(last) = together.last() {
            let roots = draft.roots(from.id, &together)?;
            go(draft, &roots, *place)?;
            // what is folded over a task comes open, or nobody would see that it came
            for block in together.iter().flat_map(|root| over_tasks(from, *root)) {
                draft.unfold(place.page, Some(block))?;
            }
            place.after = Some(*last);
        } else if let Goes::From(block, under) = first {
            let block = from.block(*block).expect("it was found there");
            let to = draft.page(place.page)?.kind();
            let copy = put_words(draft, *place, words_over(block, from.kind(), to))?;
            put(draft, from, under, &mut Place { page: place.page, under: Some(copy), after: None })?;
            place.after = Some(copy);
        }
    }
    Ok(())
}

/// A day as it is before anything goes.
struct Tree<'a> {
    page: &'a Page,
    templates: Vec<Range<usize>>,
    kind: Kind,
    with_outline: bool,
}

/// What becomes of a block.
enum Is {
    /// Also what is empty: the user puts it between groups of tasks.
    Staying,
    Going(Vec<Goes>),
}

impl Tree<'_> {
    fn goes(&self) -> Vec<Goes> {
        self.under(0, self.page.row().len(), 0).0
    }

    /// Of the blocks of this depth in this part of the row; and whether nothing stays there.
    fn under(&self, from: usize, to: usize, depth: u16) -> (Vec<Goes>, bool) {
        let (mut all, mut is_all) = (Vec::new(), true);
        let here = |i: &usize| *i > 0 && self.page.row()[*i].is_here() && self.page.row()[*i].depth == depth;
        for i in (from..to).filter(here) {
            match self.one(i) {
                Is::Staying => is_all = false,
                Is::Going(goes) => {
                    is_all &= matches!(goes[..], [Goes::Whole(block)] if block == self.page.row()[i].id);
                    all.extend(goes);
                }
            }
        }
        (all, is_all)
    }

    fn one(&self, i: usize) -> Is {
        let block = &self.page.row()[i];
        if self.templates.iter().any(|part| part.contains(&i)) {
            return Is::Staying;
        }
        if is_open_task(block, self.kind) {
            return Is::Going(vec![Goes::Whole(block.id)]);
        }
        let (goes, is_all) = self.under(i + 1, self.page.end_of(i), block.depth + 1);
        if goes.is_empty() {
            return Is::Staying;
        }
        let has_words = !words_over(block, self.kind, self.kind).is_empty();
        if !self.with_outline || !has_words || is_heading_of_carried(block, self.kind) {
            return Is::Going(goes);
        }
        // what is finished stays where it was finished
        let is_task = meaning(block, self.kind).state.is_some();
        Is::Going(vec![if is_all && !is_task { Goes::Whole(block.id) } else { Goes::From(block.id, goes) }])
    }
}

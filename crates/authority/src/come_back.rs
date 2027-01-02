//! Undo of an act that took a page's file away, where another program has written that file again since (a sync brings it
//! back): the page is what it was, joined with what he has written there, as if he had written it on that page.
use crate::authority::{Authority, Writer, as_file};
use crate::beside::tried;
use crate::undo::Came;
use acts::Reason;
use foreign::{Seen, Version, take_in};
use page::read;
use rules::{Block, BlockId, Change, Edit, Page, Pages, Stamps, apply};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

/// What stands there now goes, and the page is as the act had left it: empty, without a file, and called by that name.
fn emptied(page: &Page, name: Option<&str>) -> Edit {
    let mut edit = acts::all_goes(page);
    edit.extend(name.map(|name| Change::Name { page: page.id, name: name.to_owned() }));
    Edit(edit)
}

/// One of his blocks while those behind it are looked at.
struct Above {
    depth: u16,
    /// Which of the page's it is, if that has the same text and the same parent; 0: the head.
    is: Option<usize>,
    /// Behind this one of the page's comes what follows it.
    behind: usize,
}
/// What he would have written, had he had the whole page before him: the page, and what only his has behind what it follows
/// there, or behind all. What is missing in his may be missing in an old or half copy, so he has not taken it away.
fn all_of_both(was: &[Arc<Block>], his: &[Arc<Block>], stamps: &mut Stamps) -> Vec<Arc<Block>> {
    let mut anew = |depth: u16, text: String| {
        let id = BlockId(stamps.take(1).first);
        let first = stamps.take(text.len()).first;
        Arc::new(Block::new(id, depth, text, first))
    };
    let mine: Vec<&Block> = was.iter().map(|b| b.as_ref()).collect();
    let mut there: HashMap<(usize, &str), VecDeque<usize>> = HashMap::new();
    let mut above: Vec<usize> = vec![];
    for (place, block) in mine.iter().enumerate().skip(1) {
        above.truncate(above.iter().rposition(|a| mine[*a].depth < block.depth).map_or(0, |i| i + 1));
        there.entry((above.last().map_or(0, |a| *a), block.text())).or_default().push_back(place);
        above.push(place);
    }
    // each block, and what comes behind it
    let mut all: Vec<Vec<Arc<Block>>> = vec![vec![anew(0, with_his_lines(was[0].text(), his[0].text()))]];
    all.extend(mine[1..].iter().map(|b| vec![anew(b.depth, b.text().to_owned())]));
    let last_under = |place: usize| {
        let is_under = |b: &&&Block| place == 0 || b.depth > mine[place].depth;
        place + mine[place + 1..].iter().take_while(is_under).count()
    };
    let mut above: Vec<Above> = vec![];
    for block in &his[1..] {
        let mut behind = None;
        while above.last().is_some_and(|a| a.depth >= block.depth) {
            behind = above.pop().map(|sibling| sibling.behind);
        }
        let parent = above.last().map_or(Some(0), |a| a.is);
        let is = parent.and_then(|parent| there.get_mut(&(parent, block.text()))?.pop_front());
        let behind = is.map(last_under).or(behind).or(parent.map(last_under));
        let behind = behind.unwrap_or_else(|| above.last().map_or(0, |a| a.behind));
        if is.is_none() {
            all[behind].push(anew(block.depth, block.text().to_owned()));
        }
        above.push(Above { depth: block.depth, is, behind });
    }
    all.concat()
}
/// The same for the lines of the head: what only his has comes before the next line that both have, so that a property stays
/// among the properties.
fn with_his_lines(was: &str, his: &str) -> String {
    if was.is_empty() {
        return his.to_owned();
    }
    let mut there: HashMap<&str, VecDeque<usize>> = HashMap::new();
    was.split('\n').enumerate().for_each(|(place, line)| there.entry(line).or_default().push_back(place));
    let mut comes: Vec<Vec<&str>> = vec![vec![]; was.split('\n').count() + 1];
    let mut only_his = vec![];
    for line in his.split('\n').filter(|line| !line.is_empty()) {
        match there.get_mut(line).and_then(VecDeque::pop_front) {
            Some(next) => comes[next].append(&mut only_his),
            None => only_his.push(line),
        }
    }
    comes[was.trim_end_matches('\n').split('\n').count()].append(&mut only_his);
    let lines = was.split('\n').map(Some).chain([None]);
    comes.into_iter().zip(lines).flat_map(|(comes, line)| comes.into_iter().chain(line)).collect::<Vec<_>>().join("\n")
}

impl<W: Writer> Authority<W> {
    /// After the Undo these pages are as they were. Answers with what joins them with what stands there now.
    pub(crate) fn joins_who_came(&mut self, came: &[Came], after: &Pages) -> Result<Edit, Reason> {
        let mut edit = Edit::default();
        for Came { page: id, .. } in came {
            let (Some(was), Some(his), Some(look)) = (after.get(*id), self.pages.get(*id), self.look_of(*id)) else {
                continue;
            };
            let text = as_file(his, &look).ok_or(Reason::ChangedByOthers)?;
            let row = page::in_file(was);
            let mut stamps = self.stamps.clone();
            let taken = tried(|| {
                let his = read(text.as_bytes(), his.kind(), &mut stamps).row;
                let new = all_of_both(&row, &his, &mut stamps);
                let versions = &[Version { row, ours: false, age: Duration::MAX }];
                let seen = Seen {
                    page: was,
                    versions,
                    new: &new,
                    read: None,
                    before: None,
                    young: self.young,
                    quiet: &self.settings.quiet,
                };
                take_in(&seen, &mut stamps)
            });
            // where a word would stand nowhere, all stays as it is
            let taken = taken.filter(|t| t.kept.is_empty() && t.old.is_empty()).ok_or(Reason::ChangedByOthers)?;
            edit.0.extend(taken.edit.0);
        }
        Ok(edit)
    }

    /// The pages without what has come there since the act.
    pub(crate) fn without_who_came(&self, came: &[Came]) -> (Edit, Pages) {
        let empties = |came: &Came| Some(emptied(self.pages.get(came.page)?, came.name.as_deref()).0);
        let edit = Edit(came.iter().filter_map(empties).flatten().collect());
        let pages = apply(&self.pages, &edit);
        (edit, pages)
    }
}

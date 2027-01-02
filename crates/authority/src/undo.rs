//! Steps of Undo: what a wish of mine did, and its reverse on the text as it is now (T8 to T10).
use crate::kept::Aside;
use crate::prepare::Beside;
use acts::Rename;
use acts::{Back, Cause, Cursor, Reason, Sender, Told, UndoWhich};
use page::begins_word;
use rules::{BlockId, Change, Edit, Letters, PageId, Pages, Run, Stamp, apply};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use store::KeptId;

/// After such a pause between two keys letters begin a new step (T10), in milliseconds.
const PAUSE: u32 = 1000;
const REMEMBERED: usize = 100_000;

/// There are many, one a word: what few of them have lies elsewhere.
#[derive(Clone, Debug)]
pub(crate) struct Step {
    pub(crate) id: acts::Step,
    /// Its place in the order of asking (T9).
    asked: u64,
    pub(crate) pages: Vec<PageId>,
    /// The window that wished for it.
    sender: Sender,
    back: Back,
    /// Where the cursor was before it, and where it was left (C14).
    cursor: [Cursor; 2],
    /// If it is only letters, typed or erased: what decides whether the next join.
    letters: Option<InRow>,
    /// A row of a table in which nothing is written yet: the first thing that is belongs to it (T10).
    begun: Option<BlockId>,
    /// The kept texts whose blocks went off the pages by it, or came back (C11, C12).
    asides: Vec<Arc<Aside>>,
    renamed: Option<Box<Rename>>,
    day: Option<PageId>,
    slip: Option<PageId>,
    /// The ways of the pictures that were removed with it (03).
    files: Vec<String>,
    /// What was said of it: with its Undo that is no longer so.
    told: Vec<Told>,
    /// The press because of which a plugin did it (T11).
    cause: Option<Cause>,
}

#[derive(Clone, Debug)]
struct InRow {
    block: BlockId,
    /// When the first key was pressed, and the last one; `None`: that was none.
    pressed: [Option<u32>; 2],
    composition: Option<u32>,
}

/// How an act is joined to steps.
pub(crate) struct Kind {
    pub(crate) asked: u64,
    /// Its window went on without it: what was done since is newer (T17).
    pub(crate) has_waited: bool,
    /// The acts that still wait, in the order of asking: none of them comes into the middle of a step (T17).
    pub(crate) waiting: Vec<u64>,
    /// An Undo waits that was asked for before it, or after.
    pub(crate) beside: Option<Beside>,
    /// The window that wished for it.
    pub(crate) sender: Sender,
    pub(crate) cursor: [Cursor; 2],
    pub(crate) composition: Option<u32>,
    pub(crate) pressed: Option<u32>,
    /// A row, if it is only letters.
    pub(crate) row: Option<BlockId>,
    /// It belongs to what was done before, as `leave` does (T11).
    pub(crate) is_reaction: bool,
    /// It follows a title that was typed: one Undo takes back both (04).
    pub(crate) is_of_title: bool,
    /// It made this block, as a row of a table.
    pub(crate) begun: Option<BlockId>,
    pub(crate) asides: Vec<Arc<Aside>>,
    pub(crate) renamed: Option<Rename>,
    /// It is the template that came below my notes on this day: it goes by an Undo only where one sees it (06).
    pub(crate) day: Option<PageId>,
    /// It has changed what stands in the box for captures: that is seen only there, and so are its Undo and Redo.
    pub(crate) slip: Option<PageId>,
    /// A picture was removed, and this file with it.
    pub(crate) file: Option<String>,
    pub(crate) told: Vec<Told>,
    /// A plugin does it because of this press; `true`: it is the first, and comes in the place of the press.
    pub(crate) of_press: Option<(Cause, bool)>,
}

#[derive(Default)]
pub(crate) struct Steps {
    done: VecDeque<Step>,
    undone: VecDeque<Step>,
    /// Something was told of them, and no notice can take them back any more.
    gone: Vec<acts::Step>,
    /// Presses that were called off or whose step was taken back, also if that can't be done again any more: nothing more is
    /// done because of them. A press that is neither here nor in a step was forgotten with it.
    taken_back: HashSet<Cause>,
}

pub(crate) enum Way {
    Undo,
    Redo,
}

impl Way {
    fn nothing(&self, which: &UndoWhich) -> Reason {
        match (self, which.page) {
            _ if which.step.is_some() => Reason::StepIsGone,
            (Way::Undo, None) => Reason::NothingToUndo,
            (Way::Undo, Some(_)) => Reason::NothingToUndoHere,
            (Way::Redo, None) => Reason::NothingToRedo,
            (Way::Redo, Some(_)) => Reason::NothingToRedoHere,
        }
    }
    /// What was done, or undone, since then goes first.
    fn waits_for(&self, page: PageId, pages: &Pages) -> Reason {
        let name = pages.get(page).map_or_else(String::new, |p| p.name.clone());
        match self {
            Way::Undo => Reason::NewerStep { page, name },
            Way::Redo => Reason::UndoneLater { page, name },
        }
    }
}

/// See `Steps::come_back`.
pub(crate) struct Came {
    pub(crate) page: PageId,
    pub(crate) name: Option<String>,
}

impl Steps {
    /// What followed from the last step of this sender, or from that of the press, goes back with it. `false`: it is on other pages.
    pub(crate) fn goes_with_last(
        &mut self,
        (sender, cause): (Sender, Option<Cause>),
        (before, after): (&Pages, &Pages),
        edit: &Edit,
        asides: &[Arc<Aside>],
    ) -> bool {
        let is_its = |s: &&mut Step| cause.map_or(s.sender == sender, |cause| s.cause == Some(cause));
        let last = self.done.iter_mut().rfind(is_its);
        let Some(last) = last.filter(|s| after.differing(before).iter().all(|p| s.pages.contains(p))) else {
            return false;
        };
        last.back.join(Back::of(before, edit), after);
        last.has_asides(asides.to_vec());
        true
    }

    /// After a breakdown, by which some step may be missing: the others would be taken back in the wrong order.
    pub(crate) fn forget_all(&mut self) {
        self.undone.clear();
        std::mem::take(&mut self.done).iter().for_each(|step| self.is_gone(step));
    }
    fn is_gone(&mut self, step: &Step) {
        self.gone.extend((!step.told.is_empty()).then_some(step.id));
    }
    /// To be told to every window, once.
    pub(crate) fn gone(&mut self) -> Vec<acts::Step> {
        std::mem::take(&mut self.gone)
    }

    /// A wish of mine was done.
    pub(crate) fn add(&mut self, id: u64, (before, after): (&Pages, &Pages), edit: &Edit, kind: &Kind) {
        if is_only_leads(edit) {
            return;
        }
        let step = Step {
            id: acts::Step(id),
            asked: match kind.beside {
                Some(Beside::Before(undo)) => kind.asked.min(undo),
                _ => kind.asked,
            },
            pages: after.differing(before),
            sender: kind.sender,
            back: Back::of(before, edit),
            cursor: kind.cursor.clone(),
            letters: kind.row.map(|block| InRow { block, pressed: [kind.pressed; 2], composition: kind.composition }),
            begun: kind.begun,
            asides: kind.asides.clone(),
            renamed: kind.renamed.clone().map(Box::new),
            day: kind.day,
            slip: kind.slip,
            files: kind.file.iter().cloned().collect(),
            told: kind.told.clone(),
            cause: kind.of_press.map(|(cause, _)| cause),
        };
        if let Some((cause, false)) = kind.of_press {
            return self.goes_on_with(cause, step, before, after);
        }
        if kind.is_reaction && self.goes_with_last((step.sender, None), (before, after), edit, &kind.asides) {
            return;
        }
        if !kind.is_reaction && kind.day.is_none() {
            self.undone.retain(|s| s.asked > step.asked || s.slip != step.slip); // of those, some may be newer than an act that has waited
        }
        let comes_late = kind.beside.is_some() && self.done.back().is_some_and(|last| last.asked > step.asked);
        let place = if kind.has_waited || comes_late {
            self.done.iter().rposition(|s| s.asked <= step.asked).map_or(0, |i| i + 1)
        } else {
            self.done.len()
        };
        let is_with = |last: &Step| last.sender == step.sender && last.pages.iter().any(|p| step.pages.contains(p));
        if kind.is_of_title && place > 0 && is_with(&self.done[place - 1]) {
            let id = step.id;
            let first = |i: &usize| *i == 0 || !self.done[*i].is_in_row_of(&self.done[*i - 1]);
            let i = (0..place).rev().find(first).unwrap_or(0);
            let since: Vec<_> = self.done.drain(i + 1..place).collect();
            since.into_iter().chain([step]).for_each(|next| self.done[i].join(next, after));
            self.done[i].id = id; // by which its notice takes it back
            self.done[i].letters = None; // what is typed there from now on is a step of its own
            return;
        }
        let lies_between = |i: usize, act: &u64| self.done[i].asked <= *act && *act < step.asked;
        let begins = |i: usize| kind.has_waited || kind.waiting.iter().any(|act| lies_between(i, act));
        let of_row = place.checked_sub(1).filter(|i| self.done[*i].is_begun_by(&step, edit));
        match of_row.or_else(|| self.goes_on(place, &step, typed(edit, after))).filter(|i| !begins(*i)) {
            Some(i) => {
                let since: Vec<_> = self.done.drain(i + 1..place).collect();
                since.into_iter().chain([step]).for_each(|next| self.done[i].join(next, after));
            }
            None => self.done.insert(place, step),
        }
        if self.done.len() > REMEMBERED {
            let oldest = self.done.pop_front();
            oldest.iter().for_each(|step| self.is_gone(step));
        }
    }

    /// T11: what comes later because of a press joins its step, whatever was done since, and throws away nothing that can be
    /// redone. Found from the end: by as many steps as were done since.
    fn goes_on_with(&mut self, cause: Cause, next: Step, before: &Pages, after: &Pages) {
        let Some(its) = self.done.iter_mut().rfind(|s| s.cause == Some(cause)) else {
            return self.done.push_front(next); // that step was forgotten, so this is older than all that are known
        };
        its.back.join_later(next.back, before, after);
        its.renamed = None; // it is more than a renaming now, and goes back only as it stands
        its.takes_along(next.pages, next.told, next.asides, next.files);
    }

    /// The blocks that came because of this press, as far as its step is known.
    pub(crate) fn made_by(&self, cause: Option<Cause>) -> HashSet<BlockId> {
        let its = cause.and_then(|cause| self.done.iter().rfind(|s| s.cause == Some(cause)));
        its.map(|s| s.back.made().collect()).unwrap_or_default()
    }

    pub(crate) fn is_taken_back(&self, cause: Cause) -> bool {
        self.taken_back.contains(&cause)
    }
    pub(crate) fn take_back(&mut self, causes: impl IntoIterator<Item = Cause>) {
        self.taken_back.extend(causes);
    }

    /// T10: the step which this one goes on with, of those before its place.
    fn goes_on(&self, place: usize, next: &Step, typed: Option<Typed>) -> Option<usize> {
        let i = place.checked_sub(1)?;
        let last = &self.done[i];
        if !next.is_in_row_of(last) {
            return None;
        }
        let composition = |step: &Step| step.letters.as_ref().and_then(|l| l.composition);
        if composition(last).is_some() || composition(next).is_some() {
            return (composition(last) == composition(next)).then_some(i);
        }
        if !next.follows(last) {
            return None;
        }
        let Some(typed) = typed else { return last.only_erases().then_some(i) };
        let word = if last.only_erases() { self.corrected(i)? } else { i };
        let is_same_word = !typed.begins_word && typed.behind.is_some_and(|l| self.done[word].back.has_put(l));
        (is_same_word && self.done[word].has_put_all(next)).then_some(word)
    }

    /// The step just before, if step `i` has erased only what was typed in that one.
    fn corrected(&self, i: usize) -> Option<usize> {
        let word = i.checked_sub(1)?;
        let (typed, erased) = (&self.done[word], &self.done[i]);
        let is_typed = typed.letters.as_ref().is_some_and(|l| l.composition.is_none());
        (is_typed && erased.is_in_row_of(typed) && erased.follows(typed) && typed.has_put_all(erased)).then_some(word)
    }

    fn stack(&mut self, way: &Way) -> &mut VecDeque<Step> {
        match way {
            Way::Undo => &mut self.done,
            Way::Redo => &mut self.undone,
        }
    }

    /// Have I done something on this page?
    pub(crate) fn are_on(&self, page: PageId) -> bool {
        self.done.iter().any(|s| s.pages.contains(&page))
    }

    /// The pages this Undo is about. `shows`, here and below: the pages that the window shows which asks for it.
    pub(crate) fn pages(&self, way: &Way, which: &UndoWhich, shows: &[PageId]) -> Vec<PageId> {
        let steps = if matches!(way, Way::Undo) { &self.done } else { &self.undone };
        find(steps, which, shows).map(|i| steps[i].pages.clone()).unwrap_or_default()
    }

    /// The step this one means.
    /// `by`: of those asked for before this place in the order of asking.
    pub(crate) fn which(&self, way: &Way, which: &UndoWhich, shows: &[PageId], by: Option<u64>) -> Option<acts::Step> {
        let steps = if matches!(way, Way::Undo) { &self.done } else { &self.undone };
        let is_it = |s: &&Step| is_meant(s, which, shows) && by.is_none_or(|by| s.asked <= by);
        steps.iter().rfind(is_it).map(|s| s.id)
    }
    /// When that was asked for: the last one before this place in the order of asking.
    pub(crate) fn asked(&self, undo: &UndoWhich, shows: &[PageId], by: u64) -> Option<u64> {
        self.done
            .iter()
            .map(|s| (s, s.asked))
            .rfind(|(s, asked)| is_meant(s, undo, shows) && *asked <= by)
            .map(|(_, asked)| asked)
    }
    /// It was taken back otherwise, and can't be again.
    /// The page has its text back in another way; an Undo of its deletion would bring it a second time.
    pub(crate) fn forget_deletion(&mut self, page: PageId) {
        if let Some(step) = self.done.iter().rfind(|step| step.back.is_deletion_of(page)) {
            self.forget(step.id);
        }
    }

    pub(crate) fn forget(&mut self, step: acts::Step) {
        if let Some(step) = self.done.iter().position(|s| s.id == step).and_then(|i| self.done.remove(i)) {
            self.is_gone(&step);
            self.take_back(step.cause);
        }
        self.undone.retain(|s| s.id != step);
    }

    /// The pages whose file this step took away, and which have one again: another program has written it. With the name that
    /// the step gave them.
    pub(crate) fn come_back(&self, way: &Way, which: &UndoWhich, shows: &[PageId], pages: &Pages) -> Vec<Came> {
        let steps = if matches!(way, Way::Undo) { &self.done } else { &self.undone };
        let Some(i) = find(steps, which, shows).filter(|i| steps[*i].renamed.is_none()) else { return vec![] };
        let has_file = |page: &PageId| pages.get(*page).is_some_and(|p| p.file.is_some());
        let back = &steps[i].back;
        let came = steps[i].pages.iter().copied().filter(|page| back.is_deletion_of(*page) && has_file(page));
        came.map(|page| Came { page, name: back.name_given(page).map(str::to_owned) }).collect()
    }

    /// The reverse of the step, on these pages, and where the cursor belongs then; `Stays`: to where it is now. `reversed`
    /// is to be told if it was made. With a rename: links written since are to go back as well (C1).
    pub(crate) fn reverse(
        &mut self,
        way: &Way,
        which: &UndoWhich,
        shows: &[PageId],
        pages: &Pages,
    ) -> Result<(Edit, Cursor, Option<Rename>), Reason> {
        let steps = self.stack(way);
        let i = find(steps, which, shows).ok_or_else(|| way.nothing(which))?;
        let newer = |page: &PageId| steps.range(i + 1..).any(|s| s.pages.contains(page) && s.stands(pages));
        let elsewhere = |page: &&PageId| which.page.is_some_and(|p| p != **page) && newer(page);
        if let Some(page) = steps[i].pages.iter().find(elsewhere) {
            return Err(way.waits_for(*page, pages)); // T9
        }
        let stands = steps[i].stands(pages);
        if !stands && let Some(page) = in_the_way(steps, i, pages) {
            return Err(way.waits_for(page, pages));
        }
        // others may have brought back what it took: then the rest comes, if there is one
        let does_something = |edit: &Edit| stands || !apply(pages, edit).rewritten(pages).is_empty();
        let Some(edit) = steps[i].way_back(pages).filter(does_something) else {
            let step = steps.remove(i).expect("just found");
            self.is_gone(&step);
            self.take_back(step.cause); // he didn't want it any more
            return Err(Reason::ChangedByOthers);
        };
        if let Some(renamed) = &steps[i].renamed {
            return Ok((edit, Cursor::Stays, Some(renamed.back())));
        }
        let is_of_notice = which.step.is_some() && steps.range(i + 1..).any(|s| s.day.is_none());
        let [before, after] = &steps[i].cursor;
        let cursor = match way {
            _ if is_of_notice => Cursor::Stays,
            Way::Undo => before.clone(),
            Way::Redo => after.clone(),
        };
        Ok((edit, cursor, None))
    }

    /// A step taken out of its order goes only while no newer one rests on what it did: each that stood must stand after it, too
    /// (T8). Else this is why it waits.
    pub(crate) fn rests_on(
        &self,
        (way, which): (&Way, &UndoWhich),
        shows: &[PageId],
        (before, after): (&Pages, &Pages),
    ) -> Option<Reason> {
        let steps = if matches!(way, Way::Undo) { &self.done } else { &self.undone };
        let i = find(steps, which, shows)?;
        let rests = |s: &&Step| s.is_beside(&steps[i]) && !s.stands(after) && s.stands(before);
        let page = steps.range(i + 1..).rev().find(rests)?.page_but(&steps[i]);
        Some(way.waits_for(page, before))
    }

    /// What the user is told when this step is undone, or done again.
    pub(crate) fn tells(&self, way: &Way, which: &UndoWhich, shows: &[PageId]) -> Vec<Told> {
        let steps = if matches!(way, Way::Undo) { &self.done } else { &self.undone };
        let told = find(steps, which, shows).map_or(vec![], |i| steps[i].told.clone());
        let stays = |t: Told| match t {
            Told::Restored { before, .. } => Some(Told::OnlyPagesBack { backup: before? }),
            Told::FieldRenamed { old, new, rows } => Some(Told::FieldRenamed { old: new, new: old, rows }),
            _ => None,
        };
        match way {
            Way::Undo => told.into_iter().find_map(stays).into_iter().collect(),
            Way::Redo => told,
        }
    }

    /// The files that come back when this step is undone, and go when it is done again.
    pub(crate) fn files(&self, way: &Way, which: &UndoWhich, shows: &[PageId]) -> Vec<String> {
        let steps = if matches!(way, Way::Undo) { &self.done } else { &self.undone };
        find(steps, which, shows).map(|i| steps[i].files.clone()).unwrap_or_default()
    }

    /// The kept texts that hang on this step.
    pub(crate) fn asides(&self, way: &Way, which: &UndoWhich, shows: &[PageId]) -> Vec<Arc<Aside>> {
        let steps = if matches!(way, Way::Undo) { &self.done } else { &self.undone };
        find(steps, which, shows).map(|i| steps[i].asides.clone()).unwrap_or_default()
    }

    /// The step by which this text went off the pages, if it can be taken back.
    pub(crate) fn that_took(&self, text: KeptId) -> Option<acts::Step> {
        self.done.iter().rev().find(|step| step.asides.iter().any(|aside| aside.id == text)).map(|step| step.id)
    }

    /// The step was reversed by this edit: from now on it can be done again, or undone again.
    pub(crate) fn reversed(
        &mut self,
        way: &Way,
        which: &UndoWhich,
        shows: &[PageId],
        (id, asked): (u64, u64),
        before: &Pages,
        edit: &Edit,
    ) -> Option<&mut Step> {
        let steps = self.stack(way);
        let step = find(steps, which, shows).and_then(|i| steps.remove(i))?;
        match way {
            Way::Undo => {
                self.is_gone(&step);
                self.take_back(step.cause);
            }
            Way::Redo => step.cause.iter().for_each(|cause| _ = self.taken_back.remove(cause)),
        }
        let mut back = Step { id: acts::Step(id), asked, back: Back::of(before, edit), letters: None, ..step };
        back.renamed = back.renamed.map(|r| Box::new(r.back()));
        if let Some(last) = self.done.back_mut() {
            last.letters = None; // what is typed from now on is a new step
        }
        let answers = match way {
            Way::Undo => &mut self.undone,
            Way::Redo => &mut self.done,
        };
        answers.push_back(back);
        answers.back_mut()
    }
}

/// Nobody sees anything of it, so it is no step.
pub(crate) fn is_only_leads(edit: &Edit) -> bool {
    edit.0.iter().all(|c| matches!(c, Change::Lead { .. }))
}

fn find(steps: &VecDeque<Step>, which: &UndoWhich, shows: &[PageId]) -> Option<usize> {
    steps.iter().rposition(|s| is_meant(s, which, shows))
}

fn is_meant(step: &Step, which: &UndoWhich, shows: &[PageId]) -> bool {
    let is_seen = step.day.iter().chain(&step.slip).all(|page| shows.contains(page));
    which.step.map_or(is_seen, |id| step.id == id) && which.page.is_none_or(|page| step.pages.contains(&page))
}

/// The page of the step to go first, of those since step `i`, before that stands as it left it. `None`: others are in its way.
fn in_the_way(steps: &VecDeque<Step>, i: usize, pages: &Pages) -> Option<PageId> {
    let mut now = pages.clone();
    for newer in steps.range(i + 1..).rev().filter(|s| s.is_beside(&steps[i])) {
        let Some(edit) = newer.stands(&now).then(|| newer.way_back(&now)).flatten() else { continue };
        now = apply(&now, &edit);
        if steps[i].stands(&now) {
            return Some(newer.page_but(&steps[i]));
        }
    }
    None
}

impl Step {
    /// All is as it has left it, so it can go whole.
    fn stands(&self, pages: &Pages) -> bool {
        // one place where somebody has changed the name does not hold up all others
        if self.renamed.is_some() { self.back.names_stand(pages) } else { self.back.stands(pages) }
    }
    fn way_back(&self, pages: &Pages) -> Option<Edit> {
        if self.renamed.is_none() {
            return self.back.if_stands(pages);
        }
        self.back.names_stand(pages).then(|| self.back.reverse_where_it_stands(pages))
    }
    fn is_beside(&self, other: &Step) -> bool {
        self.pages.iter().any(|page| other.pages.contains(page))
    }
    /// Where to look for it: if it can be, not on a page that the other is on.
    fn page_but(&self, other: &Step) -> PageId {
        *self.pages.iter().find(|page| !other.pages.contains(page)).unwrap_or(&self.pages[0])
    }

    pub(crate) fn has_asides(&mut self, more: Vec<Arc<Aside>>) {
        self.asides.retain(|aside| more.iter().all(|new| new.id != aside.id));
        self.asides.extend(more);
    }

    fn takes_along(&mut self, pages: Vec<PageId>, told: Vec<Told>, asides: Vec<Arc<Aside>>, files: Vec<String>) {
        let new = pages.into_iter().filter(|page| !self.pages.contains(page)).collect::<Vec<_>>();
        self.pages.extend(new);
        self.told.extend(told);
        self.has_asides(asides);
        self.files.extend(files);
    }

    fn join(&mut self, next: Step, after: &Pages) {
        self.back.join(next.back, after);
        self.takes_along(next.pages, next.told, next.asides, next.files);
        self.begun = None;
        let [_, left] = next.cursor;
        self.cursor[1] = left;
        let first = self.letters.as_ref().map(|l| l.pressed[0]);
        self.letters = next.letters.map(|l| InRow { pressed: [first.unwrap_or(l.pressed[0]), l.pressed[1]], ..l });
    }

    /// That writes the first thing in the row which this has made.
    fn is_begun_by(&self, next: &Step, edit: &Edit) -> bool {
        let writes = |c: &Change| matches!(c, Change::Type { spot, .. } | Change::Take { to: spot, .. } if Some(spot.block) == self.begun);
        self.begun.is_some() && self.sender == next.sender && edit.0.iter().any(writes)
    }

    fn is_in_row_of(&self, last: &Step) -> bool {
        let block = |step: &Step| step.letters.as_ref().map(|l| l.block);
        self.sender == last.sender && block(self).is_some() && block(self) == block(last)
    }
    /// Without a pause between, by his hand: a computer that is busy brings the keys later.
    fn follows(&self, last: &Step) -> bool {
        let pressed = |step: &Self, n: usize| step.letters.as_ref().and_then(|l| l.pressed[n]);
        pressed(last, 1).zip(pressed(self, 0)).is_some_and(|(old, new)| old.abs_diff(new) < PAUSE)
    }

    fn only_erases(&self) -> bool {
        !self.back.has_put_anything()
    }
    /// All that the other has erased is of this one.
    fn has_put_all(&self, erased: &Step) -> bool {
        erased.back.erased().all(|run| (0..run.len).all(|n| self.back.has_put(run.first.plus(n))))
    }
}

/// How letters were typed.
struct Typed {
    /// The letter in front of them.
    behind: Option<Stamp>,
    begins_word: bool,
}

/// `None`: nothing was typed.
fn typed(edit: &Edit, after: &Pages) -> Option<Typed> {
    let (spot, first, text) = edit.0.iter().find_map(|c| match c {
        Change::Type { spot, first, text } if !text.is_empty() => Some((spot, *first, text)),
        _ => None,
    })?;
    let there = after.letters(&Letters { page: spot.page, block: spot.block, runs: vec![Run::new(first, 1)] });
    let in_front = there.first().and_then(|there| {
        let (page, position) = after.remembered_block(there.page, there.block)?;
        let block = &page.row()[position];
        let before = &block.text()[..block.place_of(first)?];
        let at = before.char_indices().next_back()?.0; // `place_of` is behind the letter
        Some((block.behind(at)?, begins_word(&before[..at], text)))
    });
    Some(Typed { behind: in_front.map(|f| f.0), begins_word: in_front.is_none_or(|f| f.1) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rules::{Page, Spot, Stamps};
    use std::sync::Arc;

    fn kind() -> Kind {
        Kind {
            asked: 0,
            has_waited: false,
            waiting: vec![],
            beside: None,
            sender: Sender { log: 1, count: 1 },
            cursor: [Cursor::Stays, Cursor::Stays],
            composition: None,
            pressed: None,
            row: None,
            is_reaction: false,
            is_of_title: false,
            begun: None,
            asides: vec![],
            renamed: None,
            day: None,
            slip: None,
            file: None,
            told: vec![],
            of_press: None,
        }
    }

    /// Of more steps than are remembered the oldest goes, and with it the notice that would take it back.
    #[test]
    fn the_oldest_step_is_forgotten() {
        let mut stamps = Stamps::of(1);
        let page = PageId(stamps.one());
        let mut pages = Pages::default();
        pages.put(Arc::new(Page::new(page, "a".into(), page::Kind::Markdown, stamps.block())));
        let (block, first) = (stamps.block(), stamps.take(4).first);
        let edit = Edit(vec![Change::Type { spot: Spot { page, block, behind: None }, first, text: "word".into() }]);
        let after = apply(&pages, &edit);
        let undo = |steps: &mut Steps| steps.reverse(&Way::Undo, &UndoWhich::default(), &[], &after).map(|_| ());
        let mut steps = Steps::default();
        assert_eq!(undo(&mut steps), Err(Reason::NothingToUndo));
        steps.add(1, (&pages, &after), &edit, &kind());
        let step = steps.done[0].clone();
        steps.done.resize(REMEMBERED, step);
        steps.done[0].told = vec![Told::Replaced { places: 2 }];
        steps.add(2, (&pages, &after), &edit, &kind());
        assert_eq!((steps.done.len(), steps.gone()), (REMEMBERED, vec![acts::Step(1)]));
        assert_eq!(undo(&mut steps), Ok(()));
        steps.forget_all();
        assert_eq!(undo(&mut steps), Err(Reason::NothingToUndo));
    }
}

//! Wishes in the rows of their senders, and doing them (T2, T4, T14); when each can be done: `prepare`.
use crate::authority::{Authority, Writer};
use crate::beside::{breaks_tine, says, says_now, tried};
use crate::deletion::Return;
use crate::errands::{Late, has_text};
use crate::kept::{Aside, Handed};
use crate::listeners::is_told_by;
use crate::prepare::{Touched, Waiting};
use crate::renaming::Sought;
use crate::restoring::Besides;
use crate::senders::{Answered, Ask};
use crate::sheet::Rounds;
use crate::undo::{Kind, Way, is_only_leads};
use acts::{
    Accepted, Answers, Back, Cause, Cursor, Edited, Erase, Hears, MayChange, NewAt, NewBlock, News, OfCore, Outcome,
    Paste, PasteAt, Reason, Refused, Rename, RenamePage, Seek, Sender, Step, Told, Type, Uses, What, Who, WhyThere,
    Wish, World, act, goes_without, has_own_text, lead_nowhere, links_lost, relink,
};
use page::{Card, Directory, Kind as Language, becomes_head, closing, head_to_be, own_name, place_of, stands_so};
use rules::{Block, BlockId, Change, Edit, Letters, Page, PageId, Pages, apply};
use std::collections::HashSet;
use std::sync::Arc;

/// What a wish did, before it is accepted.
pub(crate) struct Done {
    pub(crate) edited: Edited,
    /// The files that new pages get by it: no part of its step, as Undo empties such a page and leaves it its file. The same
    /// of a closing line: it goes when nothing needs it any more (`closings_go`).
    pub(crate) files: Edit,
    pub(crate) after: Pages,
    /// What goes off the pages by it and is kept.
    pub(crate) goes: Vec<Arc<Aside>>,
    pub(crate) handed: Handed,
}

/// Why an act has no edit yet, or never.
enum Stop {
    Refused(Reason),
    NotHere,
    Seeks(Seek),
    TooLate(Edit),
}

impl<W: Writer> Authority<W> {
    pub(crate) fn hear_submit(&mut self, sender: Sender, number: u64, wish: Wish) {
        let ask = Ask::Number(number);
        let Some(one) = self.senders.get(sender) else {
            let known = self.senders.answered(sender, ask);
            return self.answer_again(sender, ask, known);
        };
        let next = one.came + 1;
        if number == next {
            one.came = number;
            self.waits(sender, ask, wish);
        } else if number > next {
            self.out.news.push((sender, News::Next { number: next }));
        } else if number <= one.done && !self.tells_that_it_waits(sender, ask) {
            let known = self.senders.answered(sender, ask);
            self.answer_again(sender, ask, known);
        }
    }

    pub(crate) fn hear_ask(&mut self, sender: Sender, ticket: u64, wish: Wish) {
        let ask = Ask::Ticket(ticket);
        if self.waiting.iter().any(|w| (w.sender, w.ask) == (sender, ask)) {
            self.tells_that_it_waits(sender, ask);
            return;
        }
        match self.senders.answered(sender, ask) {
            None => self.waits(sender, ask, wish),
            known => self.answer_again(sender, ask, known),
        }
    }

    fn waits(&mut self, sender: Sender, ask: Ask, wish: Wish) {
        self.asked += 1;
        self.waiting.push(Waiting::new(sender, ask, wish, self.asked, self.now()));
    }

    fn answer_again(&mut self, sender: Sender, ask: Ask, known: Option<Answered>) {
        let news = match known {
            Some(Answered::Accepted(accepted)) => News::Accepted(accepted),
            Some(Answered::Refused(refused)) => News::Refused(refused),
            None => News::Refused(Refused { answers: ask.answers(sender), reason: Reason::NotKnown }),
        };
        self.out.news.push((sender, news));
    }

    // --- doing it

    pub(crate) fn do_wish(&mut self, mut waiting: Waiting) {
        if self.calls_off(&waiting) {
            return self.accept_as_done(&waiting);
        }
        self.says_what_came(&mut waiting);
        if let What::OfCore(OfCore::Set(set)) = &waiting.wish.what {
            return self.set(&waiting, set);
        }
        if let What::OfCore(OfCore::PutBack(back)) = &waiting.wish.what {
            self.begin_page_of_kept(back);
        }
        self.begin_where_it_goes(&waiting.wish);
        let restore = match &waiting.wish.what {
            What::OfCore(OfCore::Restore(restore)) => Some(restore.clone()),
            _ => None,
        };
        if let Some(restore) = &restore {
            let Some(ready) = self.has_old_texts(waiting, restore) else { return };
            waiting = ready;
        }
        for page in self.pages_of(&waiting) {
            if let Some(why) = self.read_only(page) {
                self.keep_letters(&waiting.wish);
                return self.refuse(&waiting, Reason::ReadOnly(page, why));
            }
        }
        let found = self.uses_now(&mut waiting);
        let (uses, left_out) = found.map_or((None, vec![]), |(uses, left_out)| (Some(uses), left_out));
        if matches!(waiting.sought, Sought::Broke) {
            return self.refuse(&waiting, Reason::BreaksTine(crate::VERSION.into()));
        }
        let mut besides = Besides::default();
        let done = tried(|| {
            let outcome = match &restore {
                None => self.act(&waiting, uses.as_ref()),
                Some(restore) => {
                    let outcome;
                    (outcome, besides) = self.restore(restore, &mut waiting);
                    outcome
                }
            };
            match outcome {
                Outcome::Edited(edited) => {
                    let after = apply(&self.pages, &edited.edit);
                    Ok(Done { after, edited, files: Edit::default(), goes: vec![], handed: vec![] })
                }
                Outcome::Refused(reason) => Err(Stop::Refused(reason)),
                Outcome::NotHere => Err(Stop::NotHere),
                Outcome::Seeks(seek) => Err(Stop::Seeks(seek)),
                Outcome::TooLate(would) => Err(Stop::TooLate(would)),
            }
        });
        let mut done = match done {
            Some(Ok(done)) => done,
            Some(Err(Stop::Refused(reason))) => return self.refuse(&waiting, reason),
            Some(Err(Stop::Seeks(seek))) => return self.seeks(waiting, seek),
            Some(Err(Stop::TooLate(would))) => return self.keeps_from_gone(&waiting, &apply(&self.pages, &would)),
            // it needs what the pages say that are still being read
            Some(Err(Stop::NotHere)) if !self.unread.is_empty() => return self.waits_until_all_are_read(waiting),
            Some(Err(Stop::NotHere)) => return self.refuse(&waiting, Reason::NotYet),
            None => {
                self.keep_letters(&waiting.wish);
                return self.refuse(&waiting, Reason::BreaksTine(crate::VERSION.into()));
            }
        };
        let Wish { may_change, because_of, .. } = waiting.wish;
        if !is_within(may_change, &self.pages, &done.after, || self.steps.made_by(because_of)) {
            return self.refuse(&waiting, Reason::NotAllowed);
        }
        let changed = done.after.rewritten(&self.pages);
        if let Some(page) = changed.iter().copied().find(|p| self.is_striking(*p)) {
            return self.waits_for_page(waiting, page);
        }
        // what the act alone could find out: a page that may only be read
        if let Some((page, why)) = changed.iter().find_map(|p| Some((*p, self.read_only(*p)?))) {
            return self.refuse(&waiting, Reason::ReadOnly(page, why));
        }
        if let Some((page, why)) = changed
            .iter()
            .find_map(|p| Some((*p, done.after.get(*p).filter(|p| has_text(p)).and_then(|p| self.has_no_home(p))?)))
        {
            self.keep_letters(&waiting.wish);
            return self.refuse(&waiting, Reason::ReadOnly(page, why));
        }
        if let Some(page) = changed.iter().find_map(|p| self.has_its_file(*p, &done.after)) {
            return self.refuse(&waiting, Reason::NameIsTaken(page));
        }
        if !changed.is_empty() && !left_out.is_empty() {
            done.edited.told.push(Told::LeftOut { pages: left_out.into_iter().map(|p| self.name(p)).collect() });
        }
        done.edited.told.extend(self.told_of_settings(&done.edited.edit, &waiting.wish.what));
        let touched = self.touched(&changed, &done.after);
        if touched.is_over_files || restore.is_some() {
            debug_assert!(!has_own_text(&waiting.wish.what), "a text would have to wait: {:?}", waiting.wish.what);
            if self.line.is_stuck {
                return self.refuse(&waiting, Reason::CannotLog); // D10
            }
            if !self.is_prepared(&mut waiting, touched) {
                return self.puts_back(waiting);
            }
            if restore.is_some_and(|restore| self.puts_other_files(&mut waiting, &restore)) {
                return self.puts_back(waiting);
            }
            done.files = self.give_files(&mut done.after, &changed);
            // also one that has none now, and gets one, or the last file of another name
            let is_about_files = |p: &PageId| self.has_file(*p) || self.has_other_place(*p, &done.after);
            let files: Vec<PageId> = changed.into_iter().filter(is_about_files).collect();
            return self.decide(waiting, done, &files, besides);
        }
        done.files = self.give_files(&mut done.after, &changed);
        self.sets_aside(&waiting, &mut done);
        self.accept_wish(&waiting, done);
    }

    pub(crate) fn has_file(&self, page: PageId) -> bool {
        self.sheets.get(&page).is_some_and(|s| s.path.is_some())
    }

    fn has_other_place(&self, page: PageId, after: &Pages) -> bool {
        let place = |pages: &Pages| pages.get(page).map(|p| (p.file.clone(), p.name.clone()));
        place(after) != place(&self.pages)
    }

    /// Which files an act changes that has made `after` of the pages.
    fn touched(&self, changed: &[PageId], after: &Pages) -> Touched {
        // without a file of its own, it may still be owed one's deletion
        let is_new = |p: &PageId| !self.has_file(*p) && !self.is_slip(*p) && after.get(*p).is_some_and(|p| has_text(p));
        let is_other = |p: &PageId| self.has_other_place(*p, after);
        let files: Vec<PageId> = changed.iter().copied().filter(|p| self.has_file(*p)).collect();
        let is_over_files =
            files.len() + changed.iter().filter(|p| is_new(p)).count() > 1 || changed.iter().any(is_other);
        Touched { taken: files.iter().copied().filter(is_other).collect(), files, is_over_files }
    }

    fn act(&mut self, waiting: &Waiting, uses: Option<&Uses>) -> Outcome {
        let wish = &waiting.wish;
        let way = match &wish.what {
            What::OfCore(OfCore::Undo(which)) => (Way::Undo, which),
            What::OfCore(OfCore::Redo(which)) => (Way::Redo, which),
            What::OfCore(OfCore::PutBack(back)) => return self.put_back(back, wish),
            _ => {
                let shut = if goes_without(&wish.what) { self.left_out(waiting) } else { vec![] };
                let home = |page: &Page| self.file_to_be(page);
                let world = World {
                    pages: &self.pages,
                    directory: Some(&self.directory),
                    settings: &self.settings,
                    stamps: Some(&self.typed_now),
                    uses,
                    gone: Some(&self.gone_blocks),
                    shut: &shut,
                    home: Some(&home),
                };
                return act(world, wish);
            }
        };
        let shows = &self.senders.shows(waiting.sender).to_vec();
        let told = self.steps.tells(&way.0, way.1, shows);
        let came = self.steps.come_back(&way.0, way.1, shows, &self.pages);
        let (mut emptied, pages) = self.without_who_came(&came);
        match self.steps.reverse(&way.0, way.1, shows, &pages) {
            Ok((edit, _, Some(rename))) => {
                let after = apply(&self.pages, &edit);
                if let Some(waits) = self.steps.rests_on((&way.0, way.1), shows, (&self.pages, &after)) {
                    return Outcome::Refused(waits);
                }
                let home = |page: &Page| self.file_to_be(page);
                let world = World {
                    pages: &self.pages,
                    directory: Some(&self.directory),
                    settings: &self.settings,
                    stamps: Some(&self.typed_now),
                    uses,
                    gone: None,
                    shut: &[],
                    home: Some(&home),
                };
                relink(world, wish, edit, &rename)
            }
            Ok((edit, place, None)) => {
                emptied.0.extend(edit.0);
                let mut edit = emptied;
                let mut after = apply(&self.pages, &edit);
                match self.joins_who_came(&came, &after) {
                    Ok(joins) => {
                        after = apply(&after, &joins);
                        edit.0.extend(joins.0);
                    }
                    Err(reason) => return Outcome::Refused(reason),
                }
                if let Some(waits) = self.steps.rests_on((&way.0, way.1), shows, (&self.pages, &after)) {
                    return Outcome::Refused(waits);
                }
                let cursor = match place {
                    Cursor::Stays => {
                        wish.given.cursor.after(&self.pages, &after, wish.given.within, &self.settings.quiet)
                    }
                    place => place.in_sight(&after, wish.given.within, &self.settings.quiet),
                };
                // with what others have written there since, the page stays
                let stays = |page: &PageId| after.get(*page).is_some_and(|p| p.file.is_some());
                let is_so = |t: &Told| {
                    !matches!(t, Told::PageDeleted { .. }) || !after.differing(&self.pages).iter().all(stays)
                };
                // what waited for a paste then waits no longer, if something else is on the clipboard by now
                let can_wait = told.iter().any(|t| matches!(t, Told::LinksWait { .. }))
                    && self.can_be_pasted(&self.steps.asides(&way.0, way.1, shows));
                let is_so = |t: &Told| is_so(t) && (can_wait || !matches!(t, Told::LinksWait { .. }));
                let told = self.breaks_links(&after, told.into_iter().filter(is_so).collect());
                Outcome::Edited(Edited { edit, cursor, told })
            }
            Err(reason) => Outcome::Refused(reason),
        }
    }

    /// An Undo can take back an `id::` to which something refers by now, on another page or from another window.
    fn breaks_links(&self, after: &Pages, mut told: Vec<Told>) -> Vec<Told> {
        if told.iter().any(|t| matches!(t, Told::LinksLeadNowhere { .. } | Told::LinksWait { .. })) {
            return told; // what is done again has told it already
        }
        told.extend(links_lost(&self.directory, &self.pages, after, lead_nowhere));
        told
    }

    /// What comes too late for a block that is gone does nothing, and its letters go where those go that reach no page (T14). The blocks
    /// it would have made count as gone too, so that what is typed in them next goes there as well.
    fn keeps_from_gone(&mut self, waiting: &Waiting, after: &Pages) {
        for page in after.rewritten(&self.pages) {
            let all: Vec<BlockId> = after.get(page).into_iter().flat_map(|p| p.blocks()).map(|b| b.id).collect();
            let before = self.pages.get(page).map_or(vec![None; all.len()], |p| p.remembered_positions(&all));
            self.gone_blocks.extend(all.iter().zip(before).filter(|(_, was)| was.is_none()).map(|(block, _)| *block));
        }
        let kept = match &waiting.wish.what {
            What::Paste(Paste { at: PasteAt::Spot(spot), text, .. }) => self.keep(spot.page, text),
            _ => self.keep_letters(&waiting.wish),
        };
        self.accept_told(waiting, kept.map(|page| Told::Kept { page }).into_iter().collect());
    }

    /// Which blocks are gone by an act: no letter that comes later brings a part of one back (questions.md, Q-after-a-cut).
    fn remembers_gone(&mut self, what: &What, edit: &Edit) {
        for change in &edit.0 {
            let Change::Remove { blocks, .. } = change else { continue };
            if !matches!(what, What::OfCore(OfCore::Undo(_) | OfCore::Redo(_))) {
                self.gone_blocks.extend(blocks); // what those take away again is as it was before
            }
        }
    }

    pub(crate) fn accept_wish(&mut self, waiting: &Waiting, done: Done) {
        self.restore_is_done(waiting);
        let Done { mut edited, after, files, goes, .. } = done;
        let (before, own) = (self.pages.clone(), edited.edit.clone());
        self.remembers_gone(&waiting.wish.what, &own);
        edited.edit.0.extend(files.0);
        let by = Some((waiting.sender, waiting.ask));
        let accepted = self.accept(edited, after, by, waiting.wish.from.clone(), None);
        let (revision, touched) = (accepted.revision, self.pages.differing(&before));
        let asides = self.are_set_aside(&waiting.wish.what, &own, goes, &touched);
        let cause = waiting.wish.because_of.filter(|_| !touched.is_empty() && !is_only_leads(&own));
        let press = cause.and_then(|cause| self.takes_press(cause));
        // a saved link leads to the id of a block, so the next Undo takes back what was done before, and the id stays (16)
        let gives_id = matches!(waiting.wish.what, What::GiveId(_));
        let is_his = waiting.wish.from == Who::Me || cause.is_some() || self.came_below_mine(&waiting.wish, &before);
        let is_step = is_his && !gives_id;
        if is_step {
            // without its last step the others would be taken back in the wrong order
            if tried(|| self.make_step(waiting, press.as_ref(), &accepted, &own, &before, asides)).is_none() {
                self.steps.forget_all();
            }
        }
        let accepted_cursor = accepted.cursor.clone();
        for page in &touched {
            // else the user could not have it back if its file can't be deleted (D10)
            let is_it = |c: &Change| matches!(c, Change::File { page: p, file: None } if p == page);
            let deletion = self.sheets.get_mut(page).and_then(|s| s.deletion.as_mut());
            // of several files that go together none comes back by itself
            if let Some(deletion) = deletion.filter(|d| d.is_alone && matches!(d.back, Return::NotKnown))
                && accepted.edit.0.iter().any(is_it)
                && let Some(back) = tried(|| Back::of(&before, &accepted.edit))
            {
                deletion.back = Return::Undoes(Step(revision), back);
            }
        }
        self.settings_are_as_the_file_says();
        if let What::Capture(_) = &waiting.wish.what {
            self.slip_is_filed();
        }
        self.answered_with(waiting, Answered::Accepted(accepted), revision, touched.clone());
        if let Ask::Ticket(ticket) = waiting.ask {
            let both = |page| Some((before.get(page)?.clone(), self.pages.get(page)?.clone()));
            let pages = touched.into_iter().filter_map(both).collect();
            self.awaits_files((waiting.sender, ticket), waiting.wish.what.pages(), pages);
        }
        self.closings_go(&before);
        let cursor = if accepted_cursor == Cursor::Stays { waiting.wish.given.cursor.clone() } else { accepted_cursor };
        self.heads_are_said(&before, &cursor, is_step.then_some((waiting.sender, cause)));
        if let Some(press) = press {
            self.accept_as_done(&press);
        }
    }

    /// What a page's file has as its head (chapter 13) the page has so, too. Whoever writes in such a block says it when he
    /// leaves it, and no act of his brings about another one; so what is left is what nobody writes in: an Undo, blocks that
    /// went to another page, what another program did. `cursor` and `by`: of whoever has done it, and because of
    /// what.
    pub(crate) fn heads_are_said(&mut self, before: &Pages, cursor: &Cursor, by: Option<(Sender, Option<Cause>)>) {
        let (mut edit, mut heads) = (Edit::default(), vec![]);
        for id in self.pages.differing(before).into_iter().filter(|id| !self.is_slip(*id)) {
            let Some((first, becomes)) = self.pages.get(id).and_then(|page| becomes_head(page)) else { continue };
            let is_known = before.get(id).and_then(|page| head_to_be(page)).is_some_and(|(was, _)| was == first);
            if !is_known && !matches!(cursor, Cursor::At(spot) if spot.block == first) {
                edit.0.extend(becomes.0);
                heads.push(id);
            }
        }
        if !edit.0.is_empty() {
            let said = apply(&self.pages, &edit);
            let heads = heads.into_iter().filter_map(|id| said.get(id));
            let hides =
                Edit(heads.filter_map(|p| closing(p.id, p.head(), p.kind(), &self.settings.quiet, None)).collect());
            let after = apply(&said, &hides);
            edit.0.extend(hides.0);
            if let Some(by) = by {
                self.steps.goes_with_last(by, (&self.pages, &after), &edit, &[]); // as `Leave` does
            }
            self.accept(Edited { edit, cursor: Cursor::Stays, told: vec![] }, after, None, Who::Tine, None);
        }
    }

    /// A line that Tine has put there to close a block goes as soon as the block stands without it: when Undo or the user
    /// has mended what was broken, it would open another one.
    pub(crate) fn closings_go(&mut self, before: &Pages) {
        let mut gone = Edit::default();
        for id in self.pages.differing(before) {
            let (Some(page), Some(sheet)) = (self.pages.get(id), self.sheets.get_mut(&id)) else { continue };
            let text = |pages: &Pages, block| Some(pages.get(id)?.remembered_block(block)?.text().to_owned());
            let is_asked = |l: &&Letters| text(&self.pages, l.block) != text(before, l.block) && is_a_line(page, l);
            let lines: Vec<Letters> = sheet.closings.iter().filter(is_asked).cloned().collect();
            let mut blocks: Vec<BlockId> = lines.iter().map(|l| l.block).collect();
            blocks.dedup();
            for block in blocks {
                let of_block: Vec<&Letters> = lines.iter().filter(|l| l.block == block).collect();
                // two of them may open and close each other: then only both can go
                let tried = std::iter::once(of_block.clone()).chain(of_block.iter().map(|l| vec![*l]));
                let mut edits =
                    tried.map(|some| Edit(some.into_iter().map(|l| Change::Erase { letters: l.clone() }).collect()));
                let goes = |edit: &Edit| apply(&self.pages, edit).get(id).is_some_and(|page| stands_so(page, block));
                if let Some(edit) = edits.find(goes) {
                    let is_gone = |l: &Letters| edit.0.contains(&Change::Erase { letters: l.clone() });
                    sheet.closings.retain(|l| !is_gone(l));
                    gone.0.extend(edit.0);
                }
            }
        }
        if !gone.0.is_empty() {
            let after = apply(&self.pages, &gone);
            self.accept(Edited { edit: gone, cursor: Cursor::Stays, told: vec![] }, after, None, Who::Tine, None);
        }
    }

    /// One Undo takes back what I did, and one other thing: the template of a day on which I had written before it (06).
    fn came_below_mine(&self, wish: &Wish, before: &Pages) -> bool {
        let What::BeginDay(begin) = &wish.what else { return false };
        let has_words = |page: &std::sync::Arc<rules::Page>| page.blocks().any(|b| !b.says_nothing());
        before.get(begin.page).is_some_and(has_words) && self.steps.are_on(begin.page)
    }

    /// No page changes: an Undo that has called off an act, or a setting.
    pub(crate) fn accept_as_done(&mut self, waiting: &Waiting) {
        self.accept_told(waiting, vec![]);
    }

    /// The wish is done with nothing.
    fn accept_told(&mut self, waiting: &Waiting, told: Vec<Told>) {
        let edited = Edited { edit: Edit::default(), cursor: Cursor::Stays, told };
        let by = Some((waiting.sender, waiting.ask));
        let accepted = self.accept(edited, self.pages.clone(), by, waiting.wish.from.clone(), None);
        self.answered_with(waiting, Answered::Accepted(accepted), self.revision, vec![]);
    }

    fn make_step(
        &mut self,
        waiting: &Waiting,
        press: Option<&Waiting>,
        accepted: &Accepted,
        edit: &Edit,
        before: &Pages,
        asides: Vec<Arc<Aside>>,
    ) {
        let Waiting { wish, sender, ask, asked, told, .. } = waiting;
        let Accepted { revision, cursor: left, .. } = accepted;
        let which = match &wish.what {
            What::OfCore(OfCore::Undo(which)) => Some((Way::Undo, which)),
            What::OfCore(OfCore::Redo(which)) => Some((Way::Redo, which)),
            _ => None,
        };
        if let Some((way, which)) = which {
            for file in self.steps.files(&way, which, self.senders.shows(*sender)) {
                match way {
                    Way::Undo => self.is_wanted(&file),
                    Way::Redo => self.may_go(*sender, &file),
                }
            }
            let shows = self.senders.shows(*sender);
            if let Some(step) = self.steps.reversed(&way, which, shows, (*revision, *asked), before, edit) {
                step.has_asides(asides);
            }
            return;
        }
        let row = match &wish.what {
            What::Type(Type { spot, .. }) => Some(spot.block),
            What::Erase(Erase { letters }) => Some(letters.block),
            _ => None,
        };
        let is_reaction = matches!(wish.what, What::Leave(_));
        let was = &press.map_or(wish, |press| &press.wish).given.cursor;
        let stays = *left == Cursor::Stays || wish.because_of.is_some(); // no plugin moves the cursor of a window
        let cursor = [was, if stays { was } else { left }].map(Cursor::clone);
        let renamed = match &wish.what {
            // links that led there before stay with an Undo; they are not told apart any more
            What::RenamePage(RenamePage { page, is_sure: false, into, takes_alias: false, .. }) if into.is_empty() => {
                let renamed = before.get(*page).zip(self.pages.get(*page));
                let files = self.pages.differing(before).into_iter().filter_map(|page| {
                    let file = |pages: &Pages| pages.get(page)?.file.clone();
                    file(before).zip(file(&self.pages)).filter(|(old, new)| old != new)
                });
                let properties = &self.settings.properties;
                renamed.map(|(old, new)| {
                    Rename::new(&own_name(old), &own_name(new), properties).with_files(files.collect())
                })
            }
            _ => None,
        };
        let kind = Kind {
            renamed,
            asked: press.map_or(*asked, |press| press.asked),
            has_waited: told.is_some() || press.is_some(),
            of_press: wish.because_of.map(|cause| (cause, press.is_some())),
            waiting: self.waiting.iter().filter(|w| w.told.is_some()).map(|w| w.asked).collect(),
            beside: if wish.because_of.is_some() { None } else { self.beside_an_undo(*sender, *ask) },
            sender: *sender,
            cursor,
            composition: wish.given.composition,
            pressed: wish.given.pressed,
            row,
            is_reaction,
            is_of_title: matches!(wish.what, What::Retitle(_)),
            begun: match (&wish.what, left) {
                (What::NewBlock(NewBlock { at: NewAt::AsRow, .. }), Cursor::At(spot)) => Some(spot.block),
                _ => None,
            },
            asides,
            slip: self.slip_among(&self.pages.differing(before)),
            day: if let What::BeginDay(begin) = &wish.what { Some(begin.page) } else { None },
            file: if let What::RemovePicture(remove) = &wish.what { Some(remove.file.clone()) } else { None },
            told: accepted.told.clone(),
        };
        if let Some(file) = &kind.file {
            self.may_go(*sender, file);
        }
        self.steps.add(*revision, (before, &self.pages), edit, &kind);
    }

    /// The pages are so from now on, and everybody who shows one of them hears it.
    pub(crate) fn accept(
        &mut self,
        edited: Edited,
        after: Pages,
        by: Option<(Sender, Ask)>,
        from: Who,
        because_of: Option<Step>,
    ) -> Accepted {
        let before = std::mem::replace(&mut self.pages, after);
        let touched = self.pages.differing(&before);
        let now = self.now();
        let names: Vec<String> = touched.iter().map(|p| self.name(*p)).collect();
        let mut broken = vec![];
        for id in &touched {
            let Some(new) = self.pages.get(*id) else { continue };
            let Some(old) = before.get(*id) else {
                // what is left under an old name
                Arc::make_mut(&mut self.directory).read(new, Card::default());
                continue;
            };
            if !self.is_slip(*id) && !now_says(&mut self.directory, old, new) {
                broken.push(*id);
            }
            if let (Some(sheet), Some(_)) = (self.sheets.get_mut(id), by) {
                sheet.rounds = Rounds::default();
            }
            if let Some(sheet) = self.sheets.get_mut(id) {
                sheet.is_begun &= new.file.is_some();
            }
            let is_saved = self.has_file(*id) || self.is_slip(*id);
            if let Some(sheet) = self.sheets.get_mut(id)
                && !sheet.logged.as_ref().is_some_and(|l| Arc::ptr_eq(l, new))
                && is_saved
            {
                sheet.changed.get_or_insert(now);
            }
            self.count(*id);
        }
        self.slip_among(&touched).into_iter().for_each(|slip| self.slip_was_changed(slip, &touched));
        self.revision += 1;
        // Every page shown is asked, not those alone that changed: an edit may change one in a window that lacks another.
        let is_renamed = |page| touched.iter().zip(&names).any(|(p, name)| *p == page && self.name(page) != *name);
        let comes_whole = |p: &PageId| is_renamed(*p) || !is_told_by(&edited.edit, *p, &before, &self.pages);
        let whole: Vec<PageId> = self.senders.shown().into_iter().filter(comes_whole).collect();
        let mut about = touched;
        about.extend(
            edited.told.iter().filter_map(|told| if let Hears::Page(page) = told.hears() { Some(page) } else { None }),
        );
        let accepted = accepted(self.revision, edited, by, from, because_of);
        self.tell_accepted(&accepted, by.map(|b| b.0), &about, &whole);
        for page in broken {
            self.is_only_shown(page, breaks_tine());
            self.sheets.get_mut(&page).expect("just shown").has_last_words = true;
        }
        accepted
    }

    pub(crate) fn refuse(&mut self, waiting: &Waiting, reason: Reason) {
        let refused = Refused { answers: waiting.ask.answers(waiting.sender), reason };
        self.out.news.push((waiting.sender, News::Refused(refused.clone())));
        if let (What::Attach(attach), Reason::CalledOff) = (&waiting.wish.what, &refused.reason) {
            self.came_for_nothing(waiting.sender, &attach.files.iter().map(|file| file.number).collect::<Vec<_>>());
        }
        if let Reason::PlaceIsGone { files } = &refused.reason
            && self.senders.done(waiting.sender).is_none()
        {
            files.iter().for_each(|file| self.tells_of_file(waiting.sender, file, WhyThere::PlaceIsGone));
        }
        if let Some((cause, press)) = waiting.as_cause().zip(waiting.press()) {
            self.out.news.push((press.plugin, News::Refused(refused.clone())));
            self.steps.take_back([cause]);
        }
        self.answered_with(waiting, Answered::Refused(refused), 0, vec![]);
        self.restore_is_refused(waiting, waiting.old.has_changed_files());
    }

    fn answered_with(&mut self, waiting: &Waiting, answered: Answered, revision: u64, pages: Vec<PageId>) {
        self.logs_answer(waiting, &answered, revision, pages);
        self.senders.remember(waiting.sender, waiting.ask, answered);
    }

    /// The last answer to a wish is the one that counts.
    pub(crate) fn logs_answer(&mut self, waiting: &Waiting, answered: &Answered, revision: u64, pages: Vec<PageId>) {
        let answer = waiting.ask.answer(waiting.sender, answered.clone());
        self.line.answers.retain(|a| (a.answer.sender, a.answer.number) != (answer.sender, answer.number));
        self.line.answers.push(Late { answer, revision, pages });
    }

    /// Letters that do not come onto their page go to the kept texts (T14).
    fn keep_letters(&mut self, wish: &Wish) -> Option<PageId> {
        match &wish.what {
            What::Type(Type { spot, text, .. }) => self.keep(spot.page, text),
            _ => None,
        }
    }

    fn keep(&mut self, page: PageId, text: &str) -> Option<PageId> {
        if text.trim().is_empty() {
            return None;
        }
        let kind = self.pages.get(page).map_or(Language::Markdown, |page| page.kind());
        let text = self.to_be_kept(self.name(page), text.as_bytes().into(), kind);
        self.hands_in(text, &[], &mut vec![]);
        Some(page)
    }
}

/// The one place where a wish is held to what it may change: by what it did, so no act says anything of it (T11). `made`: the
/// blocks that came by the same press.
fn is_within(may: MayChange, before: &Pages, after: &Pages, made: impl FnOnce() -> HashSet<BlockId>) -> bool {
    let only = |page: PageId| after.rewritten(before).iter().all(|other| *other == page);
    let both = |page: PageId| after.get(page).zip(before.get(page));
    match may {
        MayChange::Everything => true,
        MayChange::Nothing => after.rewritten(before).is_empty(),
        MayChange::Page(page) => {
            let is_called_so = |(now, was): (&Arc<Page>, &Arc<Page>)| (&now.name, &now.file) == (&was.name, &was.file);
            only(page) && both(page).is_none_or(is_called_so)
        }
        MayChange::Block { page, block } => {
            only(page) && both(page).is_none_or(|(now, was)| is_it_or_new_under_it(block, now, was, &made()))
        }
    }
}

/// Every other block that was there says the same and stands under the same one, in the same order; what is new, now or by an
/// earlier change because of the same press (`made`), stands under this one.
fn is_it_or_new_under_it(block: BlockId, now: &Page, was: &Page, made: &HashSet<BlockId>) -> bool {
    struct Stands<'a> {
        it: &'a Block,
        parent: Option<BlockId>,
        /// Somewhere under the one that may be changed.
        is_under: bool,
    }
    fn standing(page: &Page, block: BlockId) -> impl Iterator<Item = Stands<'_>> {
        let mut above: Vec<(u16, BlockId, bool)> = vec![];
        page.with_head().map(move |it| {
            above.truncate(above.partition_point(|(depth, ..)| *depth < it.depth));
            let (parent, is_under) = above.last().map_or((None, false), |(_, id, is)| (Some(*id), *is || *id == block));
            above.push((it.depth, it.id, is_under));
            Stands { it, parent, is_under }
        })
    }
    let old: Vec<Stands> = standing(was, block).filter(|b| !(b.is_under && made.contains(&b.it.id))).collect();
    let known: HashSet<BlockId> = old.iter().map(|b| b.it.id).collect();
    let (same, new): (Vec<Stands>, Vec<Stands>) = standing(now, block).partition(|b| known.contains(&b.it.id));
    let is_same = |(now, was): (&Stands, &Stands)| {
        (now.it.id, now.it.depth, now.parent) == (was.it.id, was.it.depth, was.parent)
            && (now.it.id == block || now.it.text() == was.it.text())
    };
    same.len() == old.len()
        && same.iter().zip(&old).all(is_same)
        && new.iter().all(|b| b.is_under)
        && (&now.name, &now.file) == (&was.name, &was.file)
}

/// T5: the directory has what the page says now. `false`: Tine breaks down over that.
fn now_says(directory: &mut Arc<Directory>, before: &Page, page: &Page) -> bool {
    if let Some(changes) = says_now(before, page) {
        if !changes.is_nothing() {
            Arc::make_mut(directory).take(page, changes);
        }
        return true;
    }
    let card = says(page);
    let directory = Arc::make_mut(directory);
    directory.forget(page.id);
    directory.read(page, card.clone().unwrap_or_default());
    card.is_some()
}

pub(crate) fn accepted(
    revision: u64,
    edited: Edited,
    by: Option<(Sender, Ask)>,
    from: Who,
    because_of: Option<Step>,
) -> Accepted {
    let answers = by.map_or(Answers::Nobody, |(sender, ask)| ask.answers(sender));
    let Edited { edit, cursor, told } = edited;
    Accepted { revision, answers, from, because_of, edit, whole: vec![], cursor, told }
}

/// Do these letters, a line end and a line, still stand together, with nothing else on their line?
fn is_a_line(page: &Page, letters: &Letters) -> bool {
    let Some(block) = page.block(letters.block) else { return false };
    let Some(part) = place_of(block, &letters.runs) else { return false };
    let length: u32 = letters.runs.iter().map(|run| run.len).sum();
    let rest = &block.text()[part.end..];
    part.len() == length as usize && (rest.is_empty() || rest.starts_with('\n'))
}

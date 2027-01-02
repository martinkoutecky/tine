use crate::away::roots_of;
use crate::found::{Found, Row};
use crate::{Cursor, Edited, Expects, GoneBlocks, Outcome, Reason, Seek, Told, Uses, What, Wish, World};
use page::{
    Answer, Directory, GivenId, Moment, Patch, PropertyName, Settings, becomes_head, closing, file_form, head_to_be,
    is_left_open, opening_hidden, print_of, print_of_page, set_property, start_clock, stop_clock,
};
use rules::{Block, BlockId, Change, Edit, Fresh, Page, PageId, Pages, Place, Run, Spot, Stamps, Stand, apply};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

/// What an act has made so far: the edit, and a copy of the pages on which it is made already.
pub(crate) struct Draft<'a> {
    pub(crate) wish: &'a Wish,
    pub(crate) directory: Option<&'a Directory>,
    pub(crate) settings: &'a Settings,
    uses: Option<&'a Uses>,
    gone: Option<&'a GoneBlocks>,
    pub(crate) shut: &'a [(PageId, Reason)],
    home: Option<crate::HomeOf<'a>>,
    pub(crate) before: &'a Pages,
    pub(crate) pages: Pages,
    pub(crate) stamps: Stamps,
    /// `None`: the act has nothing to say about it.
    pub(crate) cursor: Option<Cursor>,
    pub(crate) told: Vec<Told>,
    pub(crate) edit: Edit,
    /// The act means the lines that nobody sees, too: each block that it looks for has them in its text (`find`).
    opens: bool,
    opened: HashMap<BlockId, Opened>,
    left: Vec<BlockId>,
    /// The first block that was looked for and is no block, but can become one: the empty row of a page (W7).
    pub(crate) empty_row: Cell<Option<(PageId, BlockId)>>,
}

/// A block whose hidden lines were shown for the act.
struct Opened {
    closed: Arc<Block>,
    was: Found,
    /// What did it, in the edit.
    by: Range<usize>,
}

/// Why an act ends without an edit.
pub(crate) enum Stop {
    Refused(Reason),
    NotHere,
    Seeks(Seek),
}
pub(crate) type Done<T = ()> = Result<T, Stop>;

impl<'a> Draft<'a> {
    pub(crate) fn new(world: World<'a>, wish: &'a Wish) -> Self {
        Draft {
            wish,
            directory: world.directory,
            settings: world.settings,
            uses: world.uses,
            gone: world.gone,
            shut: world.shut,
            home: world.home,
            before: world.pages,
            pages: world.pages.clone(),
            stamps: Stamps::of_wish(wish.given.stamps, world.stamps),
            cursor: None,
            told: vec![],
            edit: Edit::default(),
            opens: !wish.what.as_act().is_of_words(),
            opened: HashMap::new(),
            left: vec![],
            empty_row: Cell::new(None),
        }
    }

    pub(crate) fn outcome(self, done: Done) -> Outcome {
        match done {
            Ok(()) => {
                let given = &self.wish.given.cursor;
                let cursor = self.cursor.unwrap_or_else(|| {
                    given.after(self.before, &self.pages, self.wish.given.within, &self.settings.quiet)
                });
                Outcome::Edited(Edited { edit: self.edit, cursor, told: self.told })
            }
            Err(Stop::Refused(reason)) => Outcome::Refused(reason),
            Err(Stop::NotHere) => Outcome::NotHere,
            Err(Stop::Seeks(seek)) => Outcome::Seeks(seek),
        }
    }

    pub(crate) fn is_over_files(&self) -> bool {
        self.edit.0.iter().any(|c| matches!(c, Change::File { .. })) || self.pages.rewritten(self.before).len() > 1
    }

    pub(crate) fn make(&mut self, change: Change) {
        if let Change::Type { spot, .. } | Change::Take { to: spot, .. } = &change {
            self.begin(*spot);
        }
        self.make_all(Edit(vec![change]));
    }
    /// Whether a block that an act took away would stand again. A paste brings back what its mark names.
    pub(crate) fn comes_too_late(&self) -> bool {
        let Some(gone) = self.gone.filter(|gone| !gone.is_empty()) else { return false };
        let named: &[BlockId] = match &self.wish.what {
            What::Paste(paste) => paste.clip.as_ref().map_or(&[], |clip| &clip.blocks),
            _ => &[],
        };
        let changed = self.pages.rewritten(self.before);
        let stand =
            |pages| changed.iter().filter_map(move |p| Pages::get(pages, *p)).flat_map(|p| p.blocks()).map(|b| b.id);
        let back: Vec<BlockId> = stand(&self.pages).filter(|b| gone.contains(b) && !named.contains(b)).collect();
        // not one that stood before, here or on the page from which it comes
        let was: HashSet<BlockId> = if back.is_empty() { HashSet::new() } else { stand(self.before).collect() };
        back.iter().any(|b| !was.contains(b))
    }

    /// The empty row under the blocks of a page becomes a block where it stands (W7): R5 alone would put it above them.
    fn begin(&mut self, spot: Spot) {
        if self.pages.stand(spot) == Stand::Never
            && let place @ Place { after: Some(_), .. } = self.last_place(spot.page)
        {
            self.make_all(Edit(vec![Change::Put { place, blocks: vec![Fresh::empty(spot.block)] }]));
        }
    }
    /// On the top level, under everything.
    pub(crate) fn last_place(&self, page: PageId) -> Place {
        let last = self.pages.get(page).and_then(|p| p.blocks().rfind(|b| b.depth == 0));
        Place { page, under: None, after: last.map(|b| b.id) }
    }
    /// What comes from another page to one that has no file yet begins its file, so that Undo takes that away too. Where there
    /// is none to be had, the authority decides (`give_files`), as for what is typed.
    pub(crate) fn begins_file(&mut self, page: PageId) -> Done {
        let to = self.page(page)?;
        if to.file.is_none()
            && let Some(file) = self.home.and_then(|home| home(to))
        {
            self.make(Change::File { page, file: Some(file) });
        }
        Ok(())
    }
    pub(crate) fn make_all(&mut self, edit: Edit) {
        self.pages = apply(&self.pages, &edit);
        self.edit.0.extend(edit.0);
    }

    /// Where these names are used, once that was looked for.
    pub(crate) fn uses(&self, seek: &Seek) -> Done<&'a Uses> {
        self.uses.filter(|uses| uses.seek == *seek).ok_or_else(|| Stop::Seeks(seek.clone()))
    }

    pub(crate) fn page(&self, page: PageId) -> Done<&Arc<Page>> {
        self.pages.get(page).ok_or(Stop::NotHere)
    }

    fn meets_empty_row(&self, page: PageId, block: BlockId) {
        self.empty_row.set(self.empty_row.get().or(Some((page, block))));
    }

    /// The block that was seen on this page, wherever it is now, with all its lines; `None` if it was removed or never was.
    pub(crate) fn find(&mut self, page: PageId, block: BlockId) -> Done<Option<Found>> {
        let found = self.found(self.pages.find(page, block), page, block)?;
        Ok(found.map(|found| self.open(found)))
    }
    /// The same of one that has come from a page of this kind, and says all in its language still.
    pub(crate) fn find_as(&mut self, page: PageId, block: BlockId, kind: page::Kind) -> Done<Option<Found>> {
        let found = self.found(self.pages.find(page, block), page, block)?;
        Ok(found.map(|found| self.open_as(found, kind)))
    }
    pub(crate) fn at(&mut self, page: PageId, position: usize) -> Done<Found> {
        let found = Found { page: self.page(page)?.clone(), position };
        Ok(self.open(found))
    }
    /// Where the spot is once the block has all its lines.
    pub(crate) fn stand(&mut self, spot: Spot) -> Stand {
        let stand = self.pages.stand(spot);
        if let Stand::At { page, position, .. } = stand
            && self.at(page, position).is_ok()
        {
            return self.pages.stand(spot);
        }
        stand
    }
    pub(crate) fn open(&mut self, found: Found) -> Found {
        let kind = found.kind();
        self.open_as(found, kind)
    }
    fn open_as(&mut self, found: Found, kind: page::Kind) -> Found {
        if !self.opens || !found.block().hides_any() {
            return found;
        }
        let (edit, _) = opening_hidden(found.page.id, found.block(), kind, &mut self.stamps);
        let from = self.edit.0.len();
        self.make_all(edit);
        let page = self.pages.get(found.page.id).expect("it was found there").clone();
        let was = Found { page, position: found.position };
        let closed = found.block().clone();
        let opened = Opened { closed, was: was.clone(), by: from..self.edit.0.len() };
        self.opened.entry(was.id()).or_insert(opened);
        was
    }
    /// The block as the act has found it, with all its lines if it has looked at those.
    pub(crate) fn was(&self, page: PageId, block: BlockId) -> Option<Found> {
        let opened = self.opened.get(&block).map(|o| o.was.clone());
        opened.or_else(|| {
            let page = self.before.get(page)?;
            Some(Found { position: page.position(block)?, page: page.clone() })
        })
    }

    /// The cursor leaves this block: none of its lines is still being written.
    pub(crate) fn leaves(&mut self, block: BlockId) {
        self.left.push(block);
    }

    /// What nobody is to see is hidden in all that the act has changed, but for the line that is being written; and what was
    /// shown only to be looked at is as if it had never been.
    pub(crate) fn closes(&mut self) {
        if !self.opens {
            return;
        }
        let (mut hides, mut idle): (Vec<Change>, HashSet<usize>) = (vec![], HashSet::new());
        let mut known = HashSet::new();
        for (page, blocks) in self.whose_text_is_otherwise() {
            for stand in self.pages.find_all(page, &blocks) {
                let Stand::At { page, position, .. } = stand else { continue };
                let Some(page) = self.pages.get(page) else { continue };
                let block = &page.row()[position];
                if !block.is_here() || !known.insert(block.id) {
                    continue;
                }
                let is_left = self.left.contains(&block.id);
                let opened = self.opened.get(&block.id).filter(|o| o.was.block().stretches() == block.stretches());
                idle.extend(opened.into_iter().flat_map(|o| o.by.clone()));
                let block = opened.map_or(block, |o| &o.closed);
                if opened.is_none() || is_left {
                    let writes = self.writes_at(block).filter(|_| !is_left);
                    hides.extend(closing(page.id, block, page.kind(), &self.settings.quiet, writes));
                }
            }
        }
        if !idle.is_empty() {
            let all = std::mem::take(&mut self.edit.0).into_iter().enumerate();
            let edit = all.filter(|(i, _)| !idle.contains(i)).map(|(_, change)| change).collect();
            self.pages = self.before.clone();
            self.make_all(Edit(edit));
        }
        self.make_all(Edit(hides));
    }
    /// The blocks in which the act has made something, and the one it leaves.
    fn whose_text_is_otherwise(&self) -> BTreeMap<PageId, Vec<BlockId>> {
        let mut all: BTreeMap<PageId, Vec<BlockId>> = BTreeMap::new();
        for page in self.wish.what.pages().into_iter().filter(|_| !self.left.is_empty()) {
            all.entry(page).or_default().extend(&self.left);
        }
        for change in &self.edit.0 {
            let mut add = |page: PageId, block: BlockId| all.entry(page).or_default().push(block);
            match change {
                Change::Type { spot, .. } => add(spot.page, spot.block),
                Change::Erase { letters } | Change::Show { letters } => add(letters.page, letters.block),
                Change::Take { letters, to } => {
                    add(letters.page, letters.block);
                    add(to.page, to.block);
                }
                Change::Put { place, blocks } => blocks.iter().for_each(|b| add(place.page, b.id)),
                _ => {}
            }
        }
        all
    }
    /// Where somebody writes in this block: behind a letter. At its beginning nothing has been written yet.
    fn writes_at(&self, block: &Block) -> Option<usize> {
        let Cursor::At(spot) = self.cursor.as_ref().unwrap_or(&self.wish.given.cursor) else { return None };
        spot.behind.filter(|_| spot.block == block.id).and_then(|letter| block.place_of(letter))
    }

    /// The same of many, in their order; those that are not here are left out. They are as one sees them: who means all their
    /// lines opens them.
    pub(crate) fn find_all(&self, page: PageId, blocks: &[BlockId]) -> Done<Vec<Found>> {
        let mut all = Vec::new();
        for (stand, block) in self.pages.find_all(page, blocks).into_iter().zip(blocks) {
            all.extend(self.found(stand, page, *block)?);
        }
        Ok(all)
    }
    fn found(&self, stand: Stand, page: PageId, block: BlockId) -> Done<Option<Found>> {
        match stand {
            Stand::NotHeld(_) => Err(Stop::NotHere),
            Stand::Never => {
                // one with a lead has become a part of another block
                if self.pages.stand(Spot { page, block, behind: None }) == Stand::Never {
                    self.meets_empty_row(page, block);
                }
                Ok(None)
            }
            Stand::At { page, position, .. } => {
                let page = self.page(page)?;
                let row = &page.row()[position];
                if row.is_here() {
                    return Ok(Some(Found { page: page.clone(), position }));
                }
                // Undo has taken back what made it a block, and the cursor is in it: a letter would wake it (R5)
                let has_cursor = matches!(self.wish.given.cursor, Cursor::At(spot) if spot.block == block);
                if has_cursor && row.text().is_empty() && self.gone.is_none_or(|gone| !gone.contains(&block)) {
                    self.meets_empty_row(page.id, block);
                }
                Ok(None)
            }
        }
    }

    /// So many blocks refer to this id; `None`: nobody knows yet.
    pub(crate) fn links_to(&self, id: &GivenId) -> Option<u32> {
        match self.directory?.who_refers(id) {
            Answer::Is(who) => Some(who.len() as u32),
            Answer::NotYet => None,
        }
    }

    /// It is the root of the section in which the wish was made: over it there is nothing (C15).
    pub(crate) fn is_root(&self, block: &Found) -> bool {
        self.wish.given.within == Some(block.id())
    }
    /// The parent as the wish may see it: what stands right under the root of its section stands as if on the top level.
    pub(crate) fn parent(&self, block: &Found) -> Option<BlockId> {
        if self.is_root(block) {
            return None;
        }
        block.parent().filter(|p| self.wish.given.within != Some(*p))
    }

    /// Those of the blocks that are not under another of them, in the order of the page; all on one page, as they were
    /// seen on one. Those that are gone are left out.
    pub(crate) fn roots(&self, page: PageId, blocks: &[BlockId]) -> Done<Vec<Found>> {
        Ok(roots_of(self.find_all(page, blocks)?))
    }

    /// As `roots`, for what he holds in his hand: if all of them are gone he is told.
    pub(crate) fn held(&self, page: PageId, blocks: &[BlockId]) -> Done<Vec<Found>> {
        let roots = self.roots(page, blocks)?;
        let was = |block: &&BlockId| matches!(self.pages.find(page, **block), Stand::At { .. });
        match blocks.iter().find(was) {
            Some(gone) if roots.is_empty() => Err(Stop::Refused(Reason::ChangedSince(*gone))),
            _ => Ok(roots),
        }
    }

    pub(crate) fn expects(&self) -> Done {
        let (page, prints) = match &self.wish.expects {
            Expects::Nothing => return Ok(()),
            Expects::Page { page, print } if print_of_page(self.page(*page)?) == *print => return Ok(()),
            Expects::Page { page, .. } => return Err(Stop::Refused(Reason::PageChangedSince(*page))),
            Expects::Words { page, blocks } => (page, blocks),
        };
        for seen in prints {
            let found = self.found(self.pages.find(*page, seen.block), *page, seen.block)?;
            let same = found.is_some_and(|f| print_of(f.block(), f.kind()) == seen.print);
            if !same {
                return Err(Stop::Refused(Reason::ChangedSince(seen.block)));
            }
        }
        Ok(())
    }

    /// Makes changes of a block's text; they are given in its order and don't touch. A new line goes behind the letters
    /// that were erased before it: what another window types there meanwhile still belongs to the line above.
    pub(crate) fn patch(
        &mut self,
        found: &Found,
        patches: impl IntoIterator<Item = Patch, IntoIter: DoubleEndedIterator>,
    ) {
        let row = Row::of(found.block());
        let mut changes: Vec<Change> = Vec::new();
        for Patch { part, text } in patches.into_iter().rev() {
            if !text.is_empty() {
                let first = self.stamps.take(text.len()).first;
                let is_line = text.starts_with('\n');
                let behind = if is_line { found.block().behind_erased(part.start) } else { row.behind(part.start) };
                changes.push(Change::Type { spot: Spot { behind, ..found.spot(0) }, first, text });
            }
            let gone = row.letters(part);
            match changes.last_mut() {
                _ if gone.is_empty() => {}
                Some(Change::Erase { letters }) => letters.runs.extend(gone),
                _ => changes.push(Change::Erase { letters: found.these(gone) }),
            }
        }
        // all at once: a long code has a change for each of its lines
        self.make_all(Edit(changes));
    }

    /// The cursor stood before the words of a block, and signs or a word were put there: it stays before the words, for what is
    /// typed next would not leave them what they are. `found`: the block as it was before that; letters that the same act
    /// erased, behind which the cursor was, are gone from it already.
    pub(crate) fn stays_before_words(&mut self, found: &Found) -> Done {
        let Cursor::At(spot) = self.wish.given.cursor else { return Ok(()) };
        let Stand::At { page, position, .. } = self.before.stand(spot) else { return Ok(()) };
        let block = found.block();
        let at = spot.behind.map_or(Some(0), |letter| block.place_of(letter));
        if (page, position) != (found.page.id, found.position) || at != Some(found.meaning().words_from(block.text())) {
            return Ok(());
        }
        let Some(now) = self.find(page, found.id())? else { return Ok(()) };
        let words = now.meaning().words_from(now.block().text());
        if at.is_some_and(|at| words > at) {
            self.cursor = Some(Cursor::At(now.spot(words)));
        }
        Ok(())
    }

    /// C7: a state that begins or ends by an act starts or stops the time record. `before`: the state the block had.
    pub(crate) fn clocked(&mut self, page: PageId, block: BlockId, before: Option<page::State>) -> Done {
        if !self.settings.time_tracking {
            return Ok(());
        }
        let Some(found) = self.find(page, block)? else { return Ok(()) };
        let runs = |state: Option<page::State>| state.is_some_and(page::State::is_running);
        let (now, seconds) = (self.wish.given.time, self.settings.clock_seconds);
        let patch = match (runs(before), runs(found.meaning().state.map(|s| s.0))) {
            (false, true) => start_clock(found.block(), found.kind(), now, seconds),
            (true, false) => stop_clock(found.block(), found.kind(), now, seconds),
            _ => None,
        };
        self.patch(&found, patch);
        Ok(())
    }

    /// An empty block, called by the page on which the user sees what he acts on, also if that has gone to another one
    /// meanwhile (C4).
    pub(crate) fn puts(&mut self, seen: PageId, place: Place, new: BlockId) {
        self.make(Change::Put { place, blocks: vec![Fresh::empty(new)] });
        if place.page != seen {
            let to = Spot { page: place.page, block: new, behind: None };
            self.make(Change::Lead { page: seen, stamps: Run::new(new.0, 1), to });
        }
    }

    /// The block gets the form its file will be read in (P4).
    pub(crate) fn formed(&mut self, page: PageId, block: BlockId) -> Done {
        let Some(found) = self.find(page, block)? else { return Ok(()) };
        crate::own_lines::stay_in_file(self, &found)?;
        let Some(found) = self.find(page, block)? else { return Ok(()) };
        let (edit, apart) = file_form(&found.page, found.id(), self.directory, &mut self.stamps);
        self.make_all(edit);
        self.told.extend(apart.into_iter().map(|block| Told::IdTakenApart { block }));
        Ok(())
    }

    /// In the head of the page.
    pub(crate) fn say_of_page(&mut self, page: PageId, name: &PropertyName, value: Option<&str>) -> Done {
        let head = self.at(page, 0)?;
        self.patch(&head, set_property(head.block(), head.kind(), name, value));
        Ok(())
    }

    /// Whoever wants to be known as the author is (chapter 16).
    pub(crate) fn written_by(&mut self, page: PageId, block: BlockId, author: Option<&str>) -> Done {
        let name = author.map(|a| a.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|a| !a.is_empty());
        if let (Some(name), Some(found)) = (name, self.find(page, block)?) {
            let patch = set_property(found.block(), found.kind(), &PropertyName::AUTHOR, Some(&name));
            self.patch(&found, patch);
        }
        Ok(())
    }

    /// A block that says nothing but properties, and now stands first on a page without any, would be the page's when the file
    /// is read again. That is for whoever types them there, and he has it when he leaves the block; whatever else brings that
    /// about leaves an empty row above it (chapter 05), and a command is told.
    pub(crate) fn properties_stay(&mut self, is_command: bool, drops: bool) -> Done {
        for page in self.pages.differing(self.before) {
            let begins_beyond = |pages: &Pages| pages.get(page).is_some_and(|p| p.begins_beyond());
            if begins_beyond(&self.pages) && !begins_beyond(self.before) {
                return Err(Stop::NotHere); // he saw its beginning, and what stands there now isn't held
            }
            let Some((first, _)) = head_to_be(self.page(page)?) else { continue };
            let was = self.before.get(page);
            if was.and_then(|was| head_to_be(was)).is_some_and(|(before, _)| before == first) {
                continue; // somebody is typing it
            }
            if is_command {
                return Err(Stop::Refused(Reason::WouldBeOfPage));
            }
            let stood = was.and_then(|was| was.blocks().next()).is_none_or(|before| before.id == first);
            let types = |change: &Change| match change {
                Change::Type { spot, .. } => spot.block == first,
                Change::Erase { letters } => letters.block == first,
                _ => false,
            };
            let takes = |change: &Change| matches!(change, Change::Take { to, .. } if to.block == first);
            let is_typed = stood && !drops && self.edit.0.iter().any(types) && !self.edit.0.iter().any(takes);
            if !is_typed {
                let (empty, top) = (self.stamps.block(), Place { page, under: None, after: None });
                self.make(Change::Put { place: top, blocks: vec![Fresh::empty(empty)] });
                if self.edit.0.iter().any(|c| matches!(c, Change::Move { roots, .. } if roots.contains(&first))) {
                    // or Redo, which moves it to the top again, would find the empty row under it
                    self.make(Change::Move { page, roots: vec![first], place: Place { after: Some(empty), ..top } });
                }
            }
        }
        Ok(())
    }

    /// Whoever leaves a first block of nothing but properties has said them of the page.
    pub(crate) fn heads(&mut self, page: PageId, block: BlockId) -> Done {
        let Some(found) = self.find(page, block)? else { return Ok(()) };
        if let Some((_, edit)) = becomes_head(&found.page).filter(|(first, _)| *first == block) {
            self.make_all(edit);
        }
        Ok(())
    }

    /// A new message of a comment's thread says when it was written, once (chapter 11).
    pub(crate) fn dated(&mut self, page: PageId, block: BlockId, sent: Option<Moment>) -> Done {
        if let (Some(sent), Some(found)) = (sent, self.find(page, block)?)
            && found.meaning().property(&PropertyName::SENT).is_none()
        {
            let patch = set_property(found.block(), found.kind(), &PropertyName::SENT, Some(&sent.as_sent()));
            self.patch(&found, patch);
        }
        Ok(())
    }

    /// Does this block stand in a comment's thread, or begin one?
    pub(crate) fn is_in_thread(&mut self, page: PageId, block: Option<BlockId>) -> Done<bool> {
        let mut above = block;
        while let Some(block) = above {
            let Some(found) = self.find(page, block)? else { return Ok(false) };
            if found.meaning().property(&PropertyName::QUOTE).is_some() {
                return Ok(true);
            }
            above = found.parent();
        }
        Ok(false)
    }

    /// What a command has written is read from the file as it was meant (P3, chapter 16).
    pub(crate) fn is_said_well(&mut self, before: &Pages) -> Done {
        for page in self.pages.differing(before) {
            let (now, was) = (self.page(page)?.clone(), before.get(page));
            let is_new =
                |b: &&Arc<Block>| was.and_then(|p| p.remembered_block(b.id)).is_none_or(|old| old.text() != b.text());
            if now.blocks().filter(is_new).any(|b| is_left_open(b.text(), now.kind())) {
                return Err(Stop::Refused(Reason::DoesNotReadBack));
            }
        }
        Ok(())
    }

    /// What is put under a folded block unfolds it, so that one sees where it went.
    pub(crate) fn unfold(&mut self, page: PageId, block: Option<BlockId>) -> Done {
        let Some(block) = block else { return Ok(()) };
        let Some(found) = self.find(page, block)? else { return Ok(()) };
        let patch = set_property(found.block(), found.kind(), &PropertyName::COLLAPSED, None);
        if found.meaning().folded() {
            self.patch(&found, patch);
        }
        Ok(())
    }
}

/// These letters without those.
pub(crate) fn without(runs: &[Run], those: &[Run]) -> Vec<Run> {
    let mut left = runs.to_vec();
    for gone in those {
        let end = |r: Run| r.first.plus(r.len);
        left = left
            .into_iter()
            .flat_map(|run| {
                let before = Run::new(run.first, end(run).min(gone.first).since(run.first));
                let from = run.first.max(end(*gone));
                [before, Run::new(from, end(run).since(from))]
            })
            .filter(|r| r.len > 0)
            .collect();
        left.dedup();
    }
    left
}

//! One window: `near`, a screen that draws only what it is told, and the two ways between it and the core.

use crate::file_of;
use crate::words::{Words, is_whole, words_of};
use acts::{
    BackupId, Cut, Delete, DeletePage, Enter, Expects, Fold, Hello, Indent, Join, KeptText, Move, News, OfCore,
    Outdent, Paste, PasteAt, Press, PutBack, RenamePage, Restore, Sender, Shift, Step, Tick, Told, UndoWhich, What,
};
use authority::Message;
use near::{Caret, Done, Near, Row, RowState, Shown, Submission};
use page::Moment;
use rules::{BlockId, PageId, Place};
use sim_world::{Clock, Env};
use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

/// What a hand can do; the first is the simplest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Nothing,
    /// A new word, at the end of a row or at its beginning.
    Writes,
    WritesBefore,
    /// A new row behind this one, and a word in it.
    Enters,
    /// The row is split at its first blank.
    Splits,
    Joins,
    Indents,
    Outdents,
    MovesDown,
    MovesUp,
    ToTheOtherPage,
    /// The last word of the row, letter by letter from its end.
    Erases,
    Deletes,
    /// The clipboard has the blocks, and then they go.
    Cuts,
    /// What was cut last, wherever, behind this row; once.
    Pastes,
    /// One of the texts that Tine has kept.
    PutsBack,
    DeletesPage,
    /// `a` gets the name `c` and back, `b` the name `d`.
    /// The page goes into the other one.
    MergesPage,
    RenamesPage,
    /// The oldest backup there is, wholly.
    Restores,
    Folds,
    Ticks,
    Undoes,
    Redoes,
    /// The same, held to the page he is on.
    UndoesHere,
    RedoesHere,
    /// One of the last steps done here, whatever was done since: as by the button in a notice.
    TakesBack,
    /// The command of a plugin.
    Presses,
    /// The cursor goes to the end of the row, and nothing is written. For scripts; not among those by chance.
    Goes,
    /// He goes away from the page of this row, and back to it, whatever is still under way. For scripts too.
    GoesAway,
    ComesBack,
    /// Until what was done is in the files, and others have written. For scripts too.
    Waits,
}

impl Deed {
    pub const ALL: [Deed; 28] = {
        use Deed::*;
        [
            Nothing,
            Writes,
            WritesBefore,
            Enters,
            Splits,
            Joins,
            Indents,
            Outdents,
            MovesDown,
            MovesUp,
            ToTheOtherPage,
            Erases,
            Deletes,
            Cuts,
            Pastes,
            PutsBack,
            DeletesPage,
            MergesPage,
            RenamesPage,
            Restores,
            Folds,
            Ticks,
            Undoes,
            Redoes,
            UndoesHere,
            RedoesHere,
            TakesBack,
            Presses,
        ]
    };
}

/// How long a message may be under way.
const LAGS: [u64; 5] = [0, 5, 60, 300, 1500];
/// Without any news for so long, a window sends again what was not answered (T2).
const SILENCE: Duration = Duration::from_secs(2);

pub(crate) struct Window {
    env: Env,
    near: Near,
    pub(crate) me: Sender,
    sign: char,
    words: Words,
    /// By section; the screen draws nothing by itself but typed letters.
    rows: BTreeMap<u32, Vec<Row>>,
    pages: BTreeMap<PageId, u32>,
    /// So many it is to show.
    count: usize,
    caret: Option<Caret>,
    /// The rest of a word, and what of it was typed.
    to_type: VecDeque<char>,
    typed: String,
    word: String,
    waits: bool,
    /// When this window hears that all answers stand, which it has asked for after an Undo (W6); it shows none itself.
    stand_at: Option<Duration>,
    /// Both keep their order.
    to_core: VecDeque<(Duration, Message)>,
    to_me: VecDeque<(Duration, News)>,
    sent: BTreeMap<u64, (Submission, String)>,
    listens_to: Vec<PageId>,
    /// He has gone away from it, and will come back.
    away: Option<PageId>,
    heard: Duration,
    /// So many wishes may still be lost.
    losses: usize,
    /// The core knows that something was done here since it last asked.
    is_given: bool,
    /// The list of them, as it was told last.
    kept: Vec<KeptText>,
    /// What was done here, the newest last.
    steps: Vec<Step>,
    /// As it is called now.
    pub(crate) plugin: Sender,
}

impl Window {
    pub(crate) fn new(
        env: &Env,
        hello: Hello,
        sign: char,
        words: Words,
        losses: usize,
        names: Vec<String>,
        plugin: Sender,
    ) -> Self {
        let mut window = Window {
            env: env.clone(),
            me: hello.sender,
            near: Near::new(hello),
            sign,
            words,
            rows: BTreeMap::new(),
            pages: BTreeMap::new(),
            count: names.len(),
            caret: None,
            to_type: VecDeque::new(),
            typed: String::new(),
            word: String::new(),
            waits: false,
            stand_at: None,
            to_core: VecDeque::new(),
            to_me: VecDeque::new(),
            sent: BTreeMap::new(),
            listens_to: vec![],
            away: None,
            heard: env.elapsed(),
            losses,
            is_given: false,
            kept: vec![],
            steps: vec![],
            plugin,
        };
        window.says(Message::KeptTexts { sender: window.me });
        for name in names {
            window.says(Message::PageOf { sender: window.me, name });
        }
        window
    }

    // ---- The ways

    fn lag(&self) -> Duration {
        self.env.elapsed() + Duration::from_millis(LAGS[self.env.choose(LAGS.len())])
    }

    fn says(&mut self, message: Message) {
        let last = self.to_core.back().map_or(Duration::ZERO, |m| m.0);
        self.to_core.push_back((self.lag().max(last), message));
    }

    /// The core has said something to this window.
    pub(crate) fn is_told(&mut self, news: News) {
        let last = self.to_me.back().map_or(Duration::ZERO, |m| m.0);
        self.to_me.push_back((self.lag().max(last), news));
    }

    /// What has reached the core by now.
    pub(crate) fn arrives(&mut self) -> Option<Message> {
        let now = self.env.elapsed();
        self.to_core.pop_front_if(|m| m.0 <= now).map(|m| m.1)
    }

    /// Hears what has come by now, and sends again what may be lost.
    pub(crate) fn goes_on(&mut self) {
        let now = self.env.elapsed();
        while let Some((_, news)) = self.to_me.pop_front_if(|m| m.0 <= now) {
            self.heard = now;
            self.hears(news);
        }
        if self.stand_at.take_if(|at| *at <= now).is_some() {
            let shown = self.near.answers_stand();
            self.draws(shown);
        }
        if now >= self.heard + SILENCE {
            self.heard = now;
            for Submission { number, wish } in self.near.unanswered() {
                self.says(Message::Submit { sender: self.me, number, wish });
            }
        }
    }

    pub(crate) fn next(&self) -> Option<Duration> {
        let silence = (!self.near.unanswered().is_empty()).then(|| self.heard + SILENCE);
        let ways = [self.to_core.front().map(|m| m.0), self.to_me.front().map(|m| m.0), self.stand_at, silence];
        ways.into_iter().flatten().min()
    }

    /// Nothing is under way, and nothing unanswered.
    pub(crate) fn is_calm(&self) -> bool {
        let is_heard = self.to_core.is_empty() && self.to_me.is_empty() && self.stand_at.is_none();
        self.is_ready() && is_heard && self.near.unanswered().is_empty()
    }

    /// A press for the plugin that is not answered yet.
    pub(crate) fn has_pressed(&self) -> bool {
        self.near.unanswered().iter().any(|one| matches!(one.wish.what, What::OfCore(OfCore::Press(_))))
    }

    pub(crate) fn shown_pages(&self) -> impl Iterator<Item = PageId> {
        self.pages.keys().copied()
    }

    /// All its pages are there.
    pub(crate) fn is_ready(&self) -> bool {
        let is_there = |section: &u32| self.near.page(*section).is_some_and(|p| !p.waiting);
        self.pages.len() == self.count && self.pages.values().all(is_there)
    }

    fn hears(&mut self, news: News) {
        // It comes as text.
        let news: News = serde_json::from_str(&serde_json::to_string(&news).unwrap()).unwrap();
        match &news {
            News::Page(whole) if !self.listens_to.contains(&whole.page.id) => return, // as `takeIn` in window.ts
            News::Named { page, .. } => {
                let section = self.near.show(*page);
                self.rows.insert(section, vec![]);
                self.pages.insert(*page, section);
            }
            News::YourLast { request } => {
                self.is_given = false;
                self.says(Message::LastNumber { sender: self.me, request: *request, number: self.near.last_number() });
            }
            News::Next { number } => {
                let from = *number;
                for Submission { number, wish } in self.near.unanswered().into_iter().filter(|s| s.number >= from) {
                    self.says(Message::Submit { sender: self.me, number, wish });
                }
            }
            News::Kept(all) => self.kept.clone_from(all),
            News::StepsGone(gone) => self.steps.retain(|step| !gone.contains(step)),
            News::Refused(refused) => {
                if let acts::Answers::Wish { sender, number } = refused.answers
                    && sender == self.me
                    && let Some((Submission { wish: acts::Wish { what: What::Type(typed), .. }, .. }, word)) =
                        self.sent.get(&number)
                {
                    self.env.say(&format!("{:?} of {word} is refused: {:?}", typed.text, refused.reason));
                    self.words.is_gone(&self.env, word);
                    self.words.is_refused();
                }
            }
            _ => {}
        }
        let shown = self.near.hear(news);
        self.draws(shown);
    }

    // ---- The screen

    fn draws(&mut self, shown: Shown) {
        for change in shown.rows {
            let rows = self.rows.get_mut(&change.section).unwrap();
            rows.splice(change.at..change.at + change.gone, change.rows);
        }
        self.caret = shown.caret;
        self.waits = shown.waits;
        self.steps.extend(shown.step);
        if shown.asks_answers {
            self.stand_at = Some(self.lag()); // of several the last one counts, as in the real window
        }
        for (section, rows) in &self.rows {
            assert_eq!(*rows, self.near.rows(*section), "the screen is not what near thinks it is");
            let under_the_hand = |r: &Row| self.caret.is_some_and(|c| (c.section, c.block) == (*section, r.block));
            let left_over = rows.iter().find(|r| r.state == RowState::Removed && !under_the_hand(r));
            assert_eq!(left_over, None, "its block is gone, and no cursor holds it (W5)");
        }
        self.follows();
    }

    fn follows(&mut self) {
        let pages = self.near.follows();
        if pages != self.listens_to {
            self.listens_to = pages.clone();
            self.says(Message::Listen { sender: self.me, pages });
        }
    }

    /// Of the pages that this other one shows: one line for each row; without the one that is gone and stays only for the cursor (W5).
    pub(crate) fn shows(&self, other: &Window) -> String {
        let line = |r: &Row| {
            let sign = match r.state {
                RowState::Removed => return String::new(),
                RowState::Head => '=',
                RowState::Empty => '?',
                RowState::Block if r.folded => '+',
                RowState::Block => '-',
            };
            format!("{}{sign} {}\n", "\t".repeat(r.depth.into()), r.text.replace('\n', "/"))
        };
        self.rows_of(other).map(|rows| rows.iter().map(line).collect::<String>() + "--\n").collect()
    }

    fn rows_of(&self, other: &Window) -> impl Iterator<Item = &Vec<Row>> {
        self.pages.iter().filter(|(page, _)| other.pages.contains_key(page)).map(|(_, section)| &self.rows[section])
    }

    /// Whether it shows what a new window shows, its cursor being where it is. A row that only the cursor keeps in sight
    /// (W5: its block is gone from this page, or folded, or it is an empty page's) may stand there besides, and what is
    /// above it is open, with what the core has under that; and it says whether its block is gone. `is_on`: whether the core
    /// has the block on that page.
    pub(crate) fn shows_with_its_cursor(&self, new: &Window, is_on: impl Fn(PageId, BlockId) -> bool) -> bool {
        let held = self.caret.and_then(|at| {
            let page = *self.pages.iter().find(|(_, section)| **section == at.section)?.0;
            let is_it = |r: &&Row| r.block == at.block;
            let row = self.rows[&at.section].iter().find(is_it)?;
            new.rows[new.pages.get(&page)?].iter().all(|r| !is_it(&r)).then_some((page, row))
        });
        let Some((page, row)) = held else { return self.shows(new) == new.shows(self) };
        if row.state != RowState::Empty && (row.state == RowState::Removed) == is_on(page, row.block) {
            return false;
        }
        for (on, section) in self.pages.iter().filter(|(page, _)| new.pages.contains_key(page)) {
            let is_new = |r: &Row| {
                new.rows[&new.pages[on]]
                    .iter()
                    .any(|n| n.block == r.block || n.state == RowState::Empty && r.state == RowState::Empty)
            };
            let is_opened = |r: &Row| *on == page && (r.block == row.block || is_on(page, r.block));
            if !self.rows[section].iter().all(|r| is_new(r) || is_opened(r)) {
                return false;
            }
        }
        let mut mine = self.rows_of(new).flatten();
        let mut all = new.rows_of(self).flatten().filter(|r| r.state != RowState::Empty);
        all.all(|r| mine.any(|m| (m.block, m.depth, &m.text) == (r.block, r.depth, &r.text)))
    }

    // ---- The hand

    fn done(&mut self, done: Done) {
        if !done.submit.is_empty() && !std::mem::replace(&mut self.is_given, true) {
            // the app tells of a key before the page has it, and by a way of its own
            self.to_core.push_front((self.env.elapsed(), Message::Given { sender: self.me }));
        }
        for submission in done.submit {
            let (sender, Submission { number, wish }) = (self.me, submission.clone());
            self.env.say(&format!("{} {number}: {:?}", self.sign, wish.what));
            self.sent.insert(number, (submission, self.word.clone()));
            if self.losses > 0 && self.env.choose(12) == 11 {
                self.losses -= 1;
                self.env.say("  is lost on the way");
                continue;
            }
            self.says(Message::Submit { sender, number, wish });
        }
        self.draws(done.shown);
    }

    fn types(&mut self, at: Caret, to: usize, text: &str, now: Moment) {
        let rows = self.rows.get_mut(&at.section).unwrap();
        let row = rows.iter_mut().find(|r| r.block == at.block).unwrap();
        let mut units: Vec<_> = row.text.encode_utf16().collect();
        units.splice(at.at..to, text.encode_utf16());
        row.text = String::from_utf16(&units).expect("a letter was split");
        let done = self.near.typed(at, to, text, None, self.env.elapsed().as_millis() as u32, now);
        self.done(done);
    }

    /// The hand leaves the page.
    pub(crate) fn leaves(&mut self, now: Moment) {
        let done = self.near.go(None, now);
        self.done(done);
    }

    fn goes(&mut self, to: Caret, now: Moment) {
        let done = self.near.go(Some(to), now);
        self.done(done);
    }

    /// A new word, with blanks around it, so that no two can become one.
    fn begins_a_word(&mut self) {
        self.word = self.words.new_one(self.sign);
        self.to_type = format!(" {} ", self.word).chars().collect();
        self.typed.clear();
    }

    /// The hand is at a word, or its keys wait for what the core has to do first (W6).
    pub(crate) fn is_busy(&self) -> bool {
        self.waits || !self.to_type.is_empty()
    }

    /// The core has decided on a wish of this window, which may die before it hears of it. A letter that came too late for its
    /// row is among the kept texts by itself (C11), and its word nowhere.
    pub(crate) fn is_decided(&self, news: &News) {
        let News::Accepted(done) = news else { return };
        if let acts::Answers::Wish { sender, number } = done.answers
            && sender == self.me
            && done.told.iter().any(|t| matches!(t, Told::Kept { .. }))
            && let Some((Submission { wish: acts::Wish { what: What::Type(_), .. }, .. }, word)) =
                self.sent.get(&number)
        {
            self.env.say(&format!("a letter of {word} is kept"));
            self.words.is_gone(&self.env, word);
            self.words.is_refused();
        }
    }

    /// The word the hand is at, and those of which the core may not have all letters.
    pub(crate) fn begun(&self) -> Vec<String> {
        let sent = self.near.unanswered().into_iter().filter_map(|s| self.sent.get(&s.number)).map(|s| s.1.clone());
        let at_hand = (!self.to_type.is_empty()).then(|| self.word.clone());
        sent.chain(at_hand).collect()
    }

    /// The next letter, wherever the cursor has gone meanwhile.
    pub(crate) fn types_on(&mut self, now: Moment) {
        let Some(letter) = self.to_type.pop_front_if(|_| !self.waits) else {
            return;
        };
        let Some(at) = self.caret else {
            self.words.was_begun(&self.typed);
            return self.to_type.clear();
        };
        self.typed.push(letter);
        self.types(at, at.at, &letter.to_string(), now);
        if self.to_type.is_empty() {
            self.words.is_typed(&self.word);
        }
    }

    fn wishes(&mut self, what: What, now: Moment) {
        let done = self.near.wish(what, Expects::Nothing, None, &[], now);
        self.done(done);
    }

    /// `n` picks the row, among those of both pages. False if this can't be done there.
    pub(crate) fn does(&mut self, deed: Deed, n: usize, now: Moment) -> bool {
        if deed == Deed::ComesBack {
            let Some(page) = self.away.take() else { return false };
            let section = self.near.show(page);
            self.rows.insert(section, self.near.rows(section));
            self.pages.insert(page, section);
            self.follows();
            return true;
        }
        let sections: Vec<(u32, PageId)> = self.pages.iter().map(|(page, section)| (*section, *page)).collect();
        let is_shown = |r: &&Row| r.state != RowState::Removed;
        let all: Vec<(u32, PageId, Row)> = sections
            .iter()
            .flat_map(|(s, page)| self.rows[s].iter().filter(is_shown).map(|r| (*s, *page, r.clone())))
            .collect();
        if all.is_empty() {
            return false;
        }
        let (section, page, row) = all[n % all.len()].clone();
        let (begin, end) = (Caret { section, block: row.block, at: 0 }, row.text.encode_utf16().count());
        if !is_whole(&row.text) {
            return false; // somebody is just writing a word there: who types behind its half tears it
        }
        let is_block = row.state == RowState::Block;
        let blocks = vec![row.block];
        match deed {
            Deed::Nothing | Deed::Waits => return true,
            Deed::Goes => self.goes(Caret { at: end, ..begin }, now),
            Deed::GoesAway if self.away.is_some() => return false,
            Deed::GoesAway => {
                self.leaves(now);
                self.near.hide(section);
                self.rows.remove(&section);
                self.pages.remove(&page);
                self.away = Some(page);
                self.follows();
            }
            Deed::ComesBack => unreachable!("done above, as its page has no row"),
            Deed::Writes => {
                self.goes(Caret { at: end, ..begin }, now);
                self.begins_a_word();
            }
            Deed::WritesBefore => {
                self.goes(begin, now);
                self.begins_a_word();
            }
            Deed::Enters | Deed::Splits => {
                let blank = row.text.find(' ').filter(|_| deed == Deed::Splits);
                self.goes(Caret { at: blank.map_or(end, |b| row.text[..=b].encode_utf16().count()), ..begin }, now);
                let Some(spot) = self.caret.and_then(|at| self.near.spot(at)) else {
                    return false;
                };
                self.wishes(What::Enter(Enter { spot }), now);
                self.begins_a_word();
            }
            Deed::Joins => {
                let above = all.iter().rposition(|r| r.0 == section && r.2.block == row.block);
                let upper = above.and_then(|i| i.checked_sub(1)).map(|i| &all[i]).filter(|r| r.0 == section);
                let Some(upper) = upper.filter(|_| is_block) else {
                    return false;
                };
                self.goes(begin, now);
                let upper = Some(upper.2.block);
                self.wishes(What::Join(Join { page, upper, lower: row.block }), now);
            }
            Deed::Erases => {
                let Some(word) = row.text.trim_end().rsplit(' ').next().filter(|w| !words_of(w).is_empty()) else {
                    return false;
                };
                let to = row.text.trim_end().encode_utf16().count();
                let from = to - word.encode_utf16().count();
                self.words.is_gone(&self.env, word);
                self.goes(Caret { at: from, ..begin }, now);
                self.types(Caret { at: from, ..begin }, to, "", now);
            }
            Deed::Undoes => self.wishes(What::OfCore(OfCore::Undo(UndoWhich::default())), now),
            Deed::UndoesHere | Deed::RedoesHere => {
                let which = UndoWhich { page: Some(page), step: None };
                let what = if deed == Deed::UndoesHere { OfCore::Undo(which) } else { OfCore::Redo(which) };
                self.wishes(What::OfCore(what), now);
            }
            Deed::TakesBack => {
                let back = self.env.choose(4);
                let Some(step) = self.steps.iter().rev().nth(back) else { return false };
                self.wishes(What::OfCore(OfCore::Undo(UndoWhich { page: None, step: Some(*step) })), now);
            }
            Deed::Presses => {
                let press = Press { plugin: self.plugin, command: "done".into(), page: Some(page), block: None };
                self.wishes(What::OfCore(OfCore::Press(press)), now);
            }
            Deed::DeletesPage => {
                // which words go, `Tine` tells: whatever stands there by then
                let Some(print) = self.near.print(section) else { return false };
                let path = self.near.page(section).map(|p| file_of(&p.name));
                path.into_iter().for_each(|path| self.words.is_deleted(path));
                self.wishes(What::DeletePage(DeletePage { page, print, called: None }), now);
            }
            Deed::MergesPage => {
                let Some((other, into)) = sections.iter().find(|(s, _)| *s != section) else { return false };
                let named = |section| self.near.page(section).map(|p| p.name.clone());
                let (Some(was), Some(name)) = (named(section), named(*other)) else { return false };
                [&was, &name].into_iter().for_each(|name| self.words.gets_another_name(file_of(name)));
                self.words.is_merged();
                let merge = RenamePage { page, name, is_sure: true, into: vec![*into], takes_alias: false, had: None };
                self.wishes(What::RenamePage(merge), now);
            }
            Deed::RenamesPage => {
                let name = self.near.page(section).map(|p| other_name(&p.name));
                let Some(name) = name else { return false };
                [name, other_name(name)].into_iter().for_each(|name| self.words.gets_another_name(file_of(name)));
                self.wishes(
                    What::RenamePage(RenamePage {
                        page,
                        name: name.into(),
                        is_sure: true,
                        into: vec![],
                        takes_alias: false,
                        had: None,
                    }),
                    now,
                );
            }
            Deed::Restores => {
                let mut backups = self.env.files(crate::DRAWERS);
                backups.retain(|f| f.ends_with(".zip"));
                backups.sort();
                let Some((_, name)) = backups.first().and_then(|f| f.rsplit_once('/')) else { return false };
                let backup = BackupId { of: None, name: name.into() };
                self.words.is_restored();
                self.wishes(What::OfCore(OfCore::Restore(Restore::All(backup))), now);
            }
            Deed::PutsBack => {
                let Some(kept) = self.kept.get(n % self.kept.len().max(1)) else { return false };
                self.wishes(What::OfCore(OfCore::PutBack(PutBack { text: kept.id })), now);
            }
            Deed::Redoes => self.wishes(What::OfCore(OfCore::Redo(UndoWhich::default())), now),
            _ if !is_block => return false,
            Deed::Indents => self.wishes(What::Indent(Indent { page, blocks }), now),
            Deed::Outdents => self.wishes(What::Outdent(Outdent { page, blocks }), now),
            Deed::MovesDown => self.wishes(What::Shift(Shift { page, blocks, down: true, day: None }), now),
            Deed::MovesUp => self.wishes(What::Shift(Shift { page, blocks, down: false, day: None }), now),
            Deed::ToTheOtherPage => {
                let Some((_, other)) = sections.iter().find(|(s, _)| *s != section) else {
                    return false;
                };
                let to = Place { page: *other, under: None, after: None };
                self.wishes(What::Move(Move { page, blocks, to }), now);
            }
            Deed::Deletes => {
                if row.folded && row.has_children {
                    return false; // the hand does not see what it would delete
                }
                // What the core knows and this window does not, `Tine` tells; but what was typed just now only this one knows.
                let from = all.iter().position(|r| r.2.block == row.block).unwrap();
                let below = all[from + 1..].iter().take_while(|r| r.0 == section && r.2.depth > row.depth);
                below.chain([&all[from]]).for_each(|r| self.words.is_gone(&self.env, &r.2.text));
                let blocks = self.near.seen(section, &blocks);
                self.wishes(What::Delete(Delete { page, blocks, unseen: true }), now);
            }
            Deed::Cuts => {
                if row.folded && row.has_children {
                    return false;
                }
                let Some(near::Copied { text, clip }) = self.near.copied(section, &blocks) else { return false };
                self.words.are_cut(text, clip, self.me);
                let blocks = self.near.seen(section, &blocks);
                self.wishes(What::Cut(Cut { page, blocks, unseen: true }), now);
            }
            Deed::Pastes => {
                let Some((text, mut clip, by)) = self.words.pasted() else { return false };
                clip.is_mine = by == self.me;
                let at = PasteAt::Blocks { page, blocks };
                self.wishes(What::Paste(Paste { at, text, instead_of: None, clip: Some(clip), is_plain: false }), now);
            }
            Deed::Folds => self.wishes(What::Fold(Fold::one(page, row.block, !row.folded)), now),
            Deed::Ticks => self.wishes(What::Tick(Tick { page, block: row.block }), now),
        }
        true
    }
}

fn other_name(name: &str) -> &'static str {
    match name {
        "a" => "c",
        "b" => "d",
        "c" => "a",
        _ => "b",
    }
}

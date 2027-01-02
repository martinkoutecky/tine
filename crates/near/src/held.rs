use acts::{OfCore, Outcome, WaitsFor, What, Wish, World, act_and_count};
use page::{ReadOnly, Settings};
use rules::{BlockId, Page, PageId, Pages, Spot, Stamp, apply};
use std::collections::HashMap;
use std::sync::Arc;

use crate::{Submission, Waiting};

/// What the window has of the graph: what the core has accepted, and on it what the window has wished and has no answer
/// to yet (W1).
pub(crate) struct Held {
    pub(crate) settings: Settings,
    accepted: Pages,
    pub(crate) shown: Pages,
    unanswered: Vec<Unanswered>,
    pub(crate) about: HashMap<PageId, About>,
}

pub(crate) struct About {
    pub(crate) read_only: Option<ReadOnly>,
    pub(crate) unread: bool,
    /// Of the row a page without a bullet has (W7).
    pub(crate) empty: BlockId,
}

struct Unanswered {
    submission: Submission,
    /// Something was missing here when it was wished; only the core can do it (C3).
    waits: bool,
    /// The core has said that it holds it back.
    on: Option<WaitsFor>,
    /// The user has gone on without the answer.
    is_left: bool,
}

impl Held {
    pub(crate) fn new(settings: Settings) -> Self {
        let (accepted, shown) = (Pages::default(), Pages::default());
        Held { settings, accepted, shown, unanswered: vec![], about: HashMap::new() }
    }

    pub(crate) fn act(&self, wish: &Wish) -> Outcome {
        self.act_and_count(wish).0
    }
    pub(crate) fn act_and_count(&self, wish: &Wish) -> (Outcome, u32) {
        act_and_count(
            World {
                pages: &self.shown,
                directory: None,
                settings: &self.settings,
                stamps: None,
                uses: None,
                gone: None,
                shut: &[],
                home: None,
            },
            wish,
        )
    }

    /// A wish that goes to the core, and what it does here.
    pub(crate) fn add(&mut self, submission: Submission, outcome: &Outcome) {
        if let Outcome::Edited(done) = outcome {
            self.shown = apply(&self.shown, &done.edit);
        }
        self.unanswered.iter_mut().for_each(|w| w.is_left = true);
        let is_for_later = matches!(submission.wish.what, What::Attach(_) | What::OfCore(OfCore::Press(_))); // no key waits for a file or a plugin (T17)
        let waits = *outcome == Outcome::NotHere && !is_for_later;
        self.unanswered.push(Unanswered { submission, waits, on: None, is_left: false });
    }

    /// The accepted state is changed, and this wish is answered; what is left is done again on top. `true`: only the core
    /// could do the wish.
    pub(crate) fn accept(&mut self, change: impl FnOnce(&mut Pages), answered: Option<u64>) -> bool {
        change(&mut self.accepted);
        let wish = self.unanswered.iter().position(|w| Some(w.submission.number) == answered);
        let waited = wish.is_some_and(|i| self.unanswered.remove(i).waits);
        self.shown = self.accepted.clone();
        for i in 0..self.unanswered.len() {
            if let Outcome::Edited(done) = self.act(&self.unanswered[i].submission.wish) {
                self.shown = apply(&self.shown, &done.edit);
            }
        }
        waited
    }

    /// The spot as the core finds it. A wish of this window that has no answer yet may turn out otherwise there, so by
    /// nothing that only such a wish has brought about: a letter is named by the block for which it was typed, and a
    /// block by a page where the core has it, or which the wish named that has made it (C4).
    pub(crate) fn known_as(&self, spot: Spot) -> Spot {
        let with = |stamp: Stamp| self.unanswered().find(move |s| s.wish.given.stamps.holds(stamp));
        if let Some(What::Type(typed)) = spot.behind.and_then(with).map(|s| &s.wish.what) {
            return Spot { behind: spot.behind, ..typed.spot };
        }
        let has = |page: &Page| page.remembered_position(spot.block).is_some();
        if self.accepted.get(spot.page).is_some_and(|p| has(p)) {
            return spot;
        }
        let there = self.accepted.iter().find(|p| has(p)).map(|p| p.id);
        let named = || with(spot.block.0)?.wish.what.pages().first().copied();
        Spot { page: there.or_else(named).unwrap_or(spot.page), ..spot }
    }

    /// Keys wait no longer for what this one brings (T17).
    pub(crate) fn goes_on(&mut self, number: u64, on: WaitsFor) {
        if let Some(wish) = self.unanswered.iter_mut().find(|w| w.submission.number == number) {
            (wish.waits, wish.on) = (false, Some(on));
        }
    }

    /// Nobody waits for any answer any longer.
    pub(crate) fn all_go_on(&mut self) {
        self.unanswered.iter_mut().for_each(|w| (w.waits, w.is_left) = (false, true));
    }

    /// The user did not wait for the answer to this one.
    pub(crate) fn has_gone_on_since(&self, number: u64) -> bool {
        self.unanswered.iter().any(|w| w.submission.number == number && w.is_left)
    }

    pub(crate) fn waiting(&self) -> Vec<Waiting> {
        let name = |id: PageId| self.shown.get(id).map(|p| p.name.clone());
        let held_back = |w: &Unanswered| {
            let on = w.on.clone()?;
            let stopped_by = if let WaitsFor::Page(id) = on { name(id) } else { None };
            Some(Waiting {
                number: w.submission.number,
                pages: w.submission.wish.what.pages().into_iter().filter_map(name).collect(),
                on,
                stopped_by,
            })
        };
        self.unanswered.iter().filter_map(held_back).collect()
    }

    pub(crate) fn waits(&self) -> bool {
        self.unanswered.iter().any(|w| w.waits)
    }
    pub(crate) fn unanswered(&self) -> impl Iterator<Item = &Submission> {
        self.unanswered.iter().map(|w| &w.submission)
    }
    pub(crate) fn read_only(&self, page: PageId) -> Option<&ReadOnly> {
        self.about.get(&page)?.read_only.as_ref()
    }

    /// The page, if it can be drawn. `None`: it is on its way, also if an answer to somebody else has brought its text sooner.
    pub(crate) fn there(&self, page: PageId) -> Option<&Arc<Page>> {
        self.about.get(&page).and_then(|_| self.shown.get(page))
    }

    /// A page that nothing here needs any more.
    pub(crate) fn let_go(&mut self, page: PageId) {
        self.accepted.remove(page);
        self.shown.remove(page);
        self.about.remove(&page);
    }
}

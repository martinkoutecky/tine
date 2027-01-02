//! The user's own styles are saved (chapter 17, row 97). Their text is in no log: whoever wrote it keeps it until he hears that the file
//! holds it. So nothing is owed here but that answer, and the store's compare and exchange keeps what another program wrote.
use crate::added::Touched;
use crate::authority::{Authority, Writer};
use crate::running::STYLES;
use std::sync::mpsc::{self, Receiver};
use store::{Errand, FilePath, Held, Number};

/// What came of it; after `Waits` one of the others follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StylesSaved {
    Yes,
    /// Nothing was written: the file holds this, and not what he began with. `None`: it isn't there.
    Changed(Held),
    /// The drive refuses it, for this reason; it is tried again.
    Waits(String),
}

pub(crate) struct Saving {
    number: Number,
    to: Held,
    tells: mpsc::Sender<StylesSaved>,
}

pub(crate) fn is_styles(path: &FilePath) -> bool {
    path.as_str() == STYLES
}

impl<W: Writer> Authority<W> {
    /// `from`: what the file held when he began; `None`: it wasn't there.
    pub fn save_styles(&mut self, from: Held, to: Held) -> Receiver<StylesSaved> {
        let (tells, came) = mpsc::channel();
        // what is on its way is as good as there
        let other = self.saving_styles.last().filter(|last| last.to != from);
        let said = match other {
            Some(last) => Some(StylesSaved::Changed(last.to.clone())),
            None if from == to => Some(StylesSaved::Yes),
            None => None,
        };
        if let Some(said) = said {
            let _ = tells.send(said);
            return came;
        }
        let path = FilePath::new(STYLES).expect("a usual name");
        let number = self.store.loose(Errand { path, from, to: to.clone() });
        self.saving_styles.push(Saving { number, to, tells });
        came
    }

    pub(crate) fn styles_are_saved(&mut self, number: Number) {
        for saved in self.saving_styles.extract_if(.., |s| s.number <= number) {
            let _ = saved.tells.send(StylesSaved::Yes); // who has asked may be gone; the file stays
        }
        self.out.touched.push(Touched::File(STYLES.into()));
    }

    pub(crate) fn styles_are_late(&self, number: Number, why: &str) {
        for late in self.saving_styles.iter().filter(|s| s.number == number) {
            let _ = late.tells.send(StylesSaved::Waits(why.to_owned()));
        }
    }

    /// Another program was first: what he began with is no more, so all that builds on it is over.
    pub(crate) fn styles_are_others(&mut self, holds: &Held) {
        for over in self.saving_styles.drain(..) {
            let _ = over.tells.send(StylesSaved::Changed(holds.clone()));
        }
    }
}

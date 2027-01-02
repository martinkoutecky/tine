//! A page that was deleted, until its file is in the trash or the user wants it back (D10).
use crate::authority::{Authority, Writer};
use acts::{Back, Cursor, Edited, Told, Who};
use rules::{Change, Edit, PageId, apply};
use store::{Held, Number, Ticket};

pub(crate) struct Deletion {
    /// `None`: it is not handed in yet.
    pub(crate) number: Option<Number>,
    /// What the file held.
    pub(crate) held: Held,
    pub(crate) back: Return,
    /// No other file goes or comes with it: then it can come back by itself (D10).
    pub(crate) is_alone: bool,
}

/// How the page comes back if its file cannot be deleted.
pub(crate) enum Return {
    /// The step that deleted it is not accepted yet.
    NotKnown,
    Undoes(acts::Step, Back),
    /// It was deleted before the start, and its text is only in the file: whatever was written on the page and deleted since
    /// is no part of that.
    ReadsTheFile,
}

impl<W: Writer> Authority<W> {
    /// The user has the page back: its deletion is struck out, and what is wished for this page waits until that is certain.
    /// It may have been carried out just now; then nothing happens.
    pub(crate) fn undeletes(&mut self, page: PageId) {
        if let Some(number) = self.deletion_that_fails(page).filter(|_| !self.is_striking(page)) {
            let ticket = self.store.void(&[number]);
            self.striking.push((ticket, page, number));
        }
    }

    /// The last try has failed. It is never given up by itself.
    pub(crate) fn deletion_that_fails(&self, page: PageId) -> Option<Number> {
        let sheet = self.sheets.get(&page)?;
        let number = sheet.deletion.as_ref().filter(|d| d.is_alone && sheet.why.is_some())?.number?;
        let is_deleted = self.pages.get(page).is_some_and(|p| p.file.is_none());
        (is_deleted && sheet.owed.iter().any(|o| o.number == number)).then_some(number)
    }

    pub(crate) fn is_striking(&self, page: PageId) -> bool {
        self.striking.iter().any(|s| s.1 == page)
    }

    /// `numbers`: what never happens now; nothing, if it was done after all, or nobody knows.
    pub(crate) fn hear_void(&mut self, ticket: Ticket, numbers: &[Number]) {
        let Some(i) = self.striking.iter().position(|s| s.0 == ticket) else { return };
        let (_, page, number) = self.striking.remove(i);
        if numbers.contains(&number) {
            self.is_back(page, number);
        }
    }

    fn is_back(&mut self, id: PageId, number: Number) {
        let Some(sheet) = self.sheets.get_mut(&id) else { return };
        let Some(Deletion { held, back, .. }) = sheet.deletion.take() else { return };
        sheet.owed.retain(|o| o.number != number);
        let why = sheet.why.take().unwrap_or_default();
        let file = sheet.path.as_ref().map(|p| p.as_str().to_owned());
        sheet.held = held.clone();
        sheet.past.failed(number);
        let (edit, has_text) = match &back {
            Return::Undoes(step, back) => {
                self.steps.forget(*step);
                (back.reverse(&self.pages), true)
            }
            Return::NotKnown | Return::ReadsTheFile => (Edit(vec![Change::File { page: id, file }]), false),
        };
        let after = apply(&self.pages, &edit);
        let edited = Edited { edit, cursor: Cursor::Stays, told: vec![Told::NotDeleted { page: id, why }] };
        self.accept(edited, after, None, Who::Tine, None);
        self.count(id);
        if !has_text {
            self.is_read_anew(id, held);
        }
    }
}

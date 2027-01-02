//! An act over several files: accepted only when its entry is flushed, and the queue waits for that (T4).
use crate::authority::{Authority, Writer};
use crate::errands::Text;
use crate::prepare::Waiting;
use crate::renaming::Tried;
use crate::restoring::Besides;
use crate::senders::Answered;
use crate::wishes::{Done, accepted};
use acts::Reason;
use rules::{Change, Edit, PageId, apply};
use store::Ticket;

pub(crate) enum Deciding {
    /// Until the entry before it is answered, the act is not even computed (T15).
    Waits(Waiting),
    /// Its files are being written out, beside (T1).
    Writes(Box<Written>),
    Sent(Ticket, Waiting, Box<Done>, Box<Tried>),
}

/// An act on its way into the log.
pub(crate) struct Written {
    wish: Waiting,
    done: Done,
    tried: Tried,
    /// The pages with a file that it changes.
    files: Vec<PageId>,
}

impl<W: Writer> Authority<W> {
    pub(crate) fn go_on_deciding(&mut self) {
        if self.line.is_free()
            && let Some(Deciding::Waits(wish)) = self.deciding.take_if(|d| matches!(d, Deciding::Waits(_)))
        {
            self.do_wish(wish);
        }
    }

    /// `touched`: the pages whose files the act changes: more than one, or one whose file it gives or takes away.
    pub(crate) fn decide(&mut self, wish: Waiting, mut done: Done, touched: &[PageId], besides: Besides) {
        if !self.line.is_free() {
            self.deciding = Some(Deciding::Waits(wish));
            return;
        }
        // T2: the answer stands or falls with the act
        let revision = self.revision + 1;
        let by = Some((wish.sender, wish.ask));
        let accepted = accepted(revision, done.edited.clone(), by, wish.wish.from.clone(), None);
        self.logs_answer(&wish, &Answered::Accepted(accepted), revision, touched.to_vec());
        let besides_pages = wish.old.replaced().to_vec();
        self.begins_to_record(&wish.wish.what, touched, &besides_pages);
        let mut tried = self.tries(&mut done.after, touched, &wish.wish.what);
        self.tries_besides(besides, &mut tried, &mut done.handed);
        self.sets_aside(&wish, &mut done);
        self.are_begun(&done.edited.edit, true);
        let changed = done.after.differing(&self.pages);
        let files: Vec<PageId> = changed.iter().copied().filter(|p| self.has_file(*p)).collect();
        let slip = self.slip_goes_with(&changed);
        let before = std::mem::replace(&mut self.pages, done.after.clone());
        self.writes_for_an_act(&files.iter().copied().chain(slip).collect::<Vec<_>>());
        self.pages = before;
        self.deciding = Some(Deciding::Writes(Box::new(Written { wish, done, tried, files })));
    }

    /// Nothing else has happened since: the queue has waited (T1). Gives the texts back if no act waits for them.
    pub(crate) fn are_written_for_an_act(&mut self, texts: Vec<Text>) -> Option<Vec<Text>> {
        let is_it = |d: &mut Deciding| matches!(d, Deciding::Writes(_));
        let Some(Deciding::Writes(written)) = self.deciding.take_if(is_it) else { return Some(texts) };
        let Written { wish, mut done, tried, files } = *written;
        let before = std::mem::replace(&mut self.pages, done.after.clone());
        let handed_in = self.log_the_act(texts, &files, &done.edited.edit);
        self.pages = before;
        if files.len() > 1 {
            // none of its files comes back by itself (D10)
            for page in &files {
                let deletion = self.sheets.get_mut(page).and_then(|s| s.deletion.as_mut());
                deletion.into_iter().for_each(|d| d.is_alone = false);
            }
        }
        match handed_in {
            Err(reason) => {
                self.is_not_done(&wish, done, tried, reason);
            }
            Ok((ticket, closing)) => {
                done.after = apply(&done.after, &closing);
                done.files.0.extend(closing.0);
                match ticket {
                    Some(ticket) => self.deciding = Some(Deciding::Sent(ticket, wish, Box::new(done), Box::new(tried))),
                    None => {
                        self.has_recorded(true);
                        self.accept_wish(&wish, done);
                    }
                }
            }
        }
        None
    }

    pub(crate) fn is_deciding(&self, ticket: Ticket) -> bool {
        matches!(&self.deciding, Some(Deciding::Sent(sent, ..)) if *sent == ticket)
    }

    pub(crate) fn is_decided(&mut self, ticket: Ticket, is_done: bool) {
        let is_it = |d: &mut Deciding| matches!(d, Deciding::Sent(sent, ..) if *sent == ticket);
        let Some(Deciding::Sent(_, wish, done, tried)) = self.deciding.take_if(is_it) else { return };
        if is_done {
            self.has_recorded(true);
            self.accept_wish(&wish, *done);
        } else {
            self.is_not_done(&wish, *done, *tried, Reason::CannotLog);
        }
    }

    /// All that was handed in for it goes, or stays with what it was handed in to before (T4).
    fn is_not_done(&mut self, wish: &Waiting, done: Done, tried: Tried, reason: Reason) {
        self.has_recorded(false);
        self.are_begun(&done.edited.edit, false);
        self.slip_goes_with(&[]);
        self.is_not_handed_in(done.handed);
        self.takes_back(tried);
        self.refuse(wish, reason);
    }

    /// The pages to which this edit gives a file while they have none.
    fn are_begun(&mut self, edit: &Edit, are: bool) {
        for change in &edit.0 {
            if let Change::File { page, file: Some(_) } = change
                && self.pages.get(*page).is_some_and(|page| page.file.is_none())
                && let Some(sheet) = self.sheets.get_mut(page)
            {
                sheet.is_begun = are;
            }
        }
    }
}

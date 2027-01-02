//! The user wants every file read again, whatever its length and time say. What has changed is taken in as always; who has
//! asked is told when all have been read and taken in: a page that has just been made private is so from then on.
use crate::authority::{Authority, Writer};
use crate::settings::FILE;
use crate::wishes::accepted;
use acts::{Cursor, Edited, News, Sender, Told, Who};
use page::Kind;
use rules::Edit;
use std::time::Duration;
use store::{FilePath, Look, Ticket};

/// Before those that are not sure yet are looked at again.
const AGAIN: Duration = Duration::from_millis(200);

pub(crate) struct Reread {
    sender: Sender,
    ticket: Ticket,
    /// Those that can't be read, also folders.
    unread: Vec<String>,
    /// The store waits whether these become longer again, or had told of a change and not looked since.
    unsure: Vec<FilePath>,
    stands: Stands,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stands {
    Asked,
    /// To be asked again at this time.
    Waits(Duration),
    Done,
}

impl<W: Writer> Authority<W> {
    pub(crate) fn reads_again(&mut self, sender: Sender) {
        let mut first = self.looks_at_all();
        first.extend(FilePath::new(FILE)); // also if there was none so far
        self.rereads.push(Reread {
            sender,
            ticket: self.store.reread(&first),
            unread: vec![],
            unsure: vec![],
            stands: Stands::Asked,
        });
    }

    pub(crate) fn hear_reread(&mut self, ticket: Ticket, answers: &[(FilePath, Look)]) {
        let now = self.now();
        let Some(reread) = self.rereads.iter_mut().find(|r| r.ticket == ticket) else { return };
        let may_say = |path: &FilePath| {
            let path = path.as_str();
            path == FILE || self.settings.is_page(path) || Kind::of(path).is_none() && self.settings.has_pages(path)
        };
        let cannot = |look: &Look| matches!(look, Look::CannotBeRead(_));
        let unread = answers.iter().filter(|(path, look)| cannot(look) && may_say(path));
        let unsure = answers
            .iter()
            .filter(|(_, look)| matches!(look, Look::Waiting | Look::Changed))
            .map(|(path, _)| path.clone());
        let names = unread.map(|(path, _)| match self.paths.get(path).and_then(|page| self.directory.name_of(*page)) {
            Some(name) => name.to_owned(),
            None => path.as_str().to_owned(),
        });
        reread.unread.extend(names);
        reread.unsure = unsure.collect();
        reread.stands = if reread.unsure.is_empty() { Stands::Done } else { Stands::Waits(now + AGAIN) };
    }

    pub(crate) fn next_reread(&self) -> Option<Duration> {
        self.rereads.iter().filter_map(|r| if let Stands::Waits(until) = r.stands { Some(until) } else { None }).min()
    }

    /// Files that had come unnoticed are read after those.
    pub(crate) fn tells_what_was_reread(&mut self) {
        let now = self.now();
        for reread in self.rereads.iter_mut().filter(|r| matches!(r.stands, Stands::Waits(until) if until <= now)) {
            (reread.ticket, reread.stands) = (self.store.look(&reread.unsure), Stands::Asked);
        }
        if self.rereads.iter().all(|r| r.stands != Stands::Done)
            || self.is_reading()
            || self.sheets.values().any(|sheet| !sheet.taking.is_empty())
        {
            return;
        }
        for Reread { sender, unread, .. } in self.rereads.extract_if(.., |r| r.stands == Stands::Done) {
            let told = vec![Told::ReadAgain { unread }];
            let edited = Edited { edit: Edit::default(), cursor: Cursor::Stays, told };
            self.out.news.push((sender, News::Accepted(accepted(self.revision, edited, None, Who::Tine, None))));
        }
    }
}

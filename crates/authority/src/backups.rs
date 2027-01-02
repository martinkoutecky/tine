//! Backups that nobody asks for (chapter 12): one after each opening, once every file is read, so that no page waits for
//! it; then one a day. The store makes none if nothing has changed since the last one, and it copies in a thread of its
//! own, so nothing here waits either.

use crate::authority::{Authority, Writer};
use acts::{BackupIs, BackupList, BackupSeen, News, Sender, Told};
use std::time::{Duration, UNIX_EPOCH};
use store::{Backup, BackupState, BackupWish, FilePath, Ticket, Why};

const DAY: Duration = Duration::from_secs(24 * 3600);
const AGAIN: Duration = Duration::from_secs(3600);
/// Until it is said how many (chapter 12).
const KEPT: usize = 10;

pub(crate) struct Backups {
    making: Option<Ticket>,
    next: Duration,
    /// The user knows that there was none the last time.
    is_told: bool,
    pub(crate) keep: usize,
    /// Who waits for the list.
    pub(crate) asked: Vec<(Ticket, Sender)>,
}

impl Default for Backups {
    fn default() -> Self {
        Backups { making: None, next: Duration::ZERO, is_told: false, keep: KEPT, asked: Vec::new() }
    }
}

impl<W: Writer> Authority<W> {
    pub(crate) fn makes_backup(
        &self,
        why: &str,
        lasting: bool,
        spares: Option<String>,
        first: Vec<FilePath>,
    ) -> Ticket {
        let page::Moment { hour, minute, second, .. } = self.time.moment;
        let since_midnight = Duration::from_secs((u64::from(hour) * 60 + u64::from(minute)) * 60 + u64::from(second));
        let keep = self.backups.keep;
        self.store.backup(BackupWish { why: why.to_owned(), lasting, keep, since_midnight, spares, first })
    }

    pub(crate) fn next_backup(&self) -> Option<Duration> {
        let is_read = self.opened.is_none() && self.unread.is_empty();
        let can = is_read && self.ending.is_none() && self.backups.making.is_none();
        can.then_some(self.backups.next)
    }

    pub(crate) fn backs_up(&mut self) {
        if self.next_backup().is_some_and(|next| next <= self.now()) {
            let why = if self.backups.next.is_zero() { "after the graph was opened" } else { "once a day" };
            self.backups.making = Some(self.makes_backup(why, false, None, vec![]));
        }
    }

    pub(crate) fn wants_backups(&mut self, sender: Sender) {
        self.backups.asked.push((self.store.backups(), sender));
    }

    pub(crate) fn hear_backups(&mut self, ticket: Ticket, all: Result<Vec<Backup>, Why>) {
        let Some(at) = self.backups.asked.iter().position(|(asked, _)| *asked == ticket) else { return };
        let (_, sender) = self.backups.asked.remove(at);
        self.out.news.push((sender, News::Backups(listed(all))));
    }

    /// The last one, whoever wanted it, is good for a day; if a file could not be read, only until the next try.
    /// `is_awaited`: by an act, which is refused if it failed.
    pub(crate) fn is_backed_up(&mut self, ticket: Ticket, made: &Result<Backup, Why>, is_awaited: bool) {
        let is_own = self.backups.making == Some(ticket);
        if is_own {
            self.backups.making = None;
        }
        match made {
            Ok(made) => {
                let good_for = if made.missing.is_empty() { DAY } else { AGAIN };
                (self.backups.next, self.backups.is_told) = (self.now() + good_for, false);
            }
            Err(why) if is_own => {
                self.backups.next = self.now() + AGAIN;
                if !std::mem::replace(&mut self.backups.is_told, true) && self.ending.is_none() {
                    self.tell_all(vec![Told::NoBackup { why: why.detail.clone(), of_act: false }]);
                }
            }
            // the act has gone on already
            Err(why) if !is_awaited && self.ending.is_none() => {
                self.tell_all(vec![Told::NoBackup { why: why.detail.clone(), of_act: true }]);
            }
            Err(_) => {} // the act that wanted it says so
        }
    }
}

pub(crate) fn listed(all: Result<Vec<Backup>, Why>) -> BackupList {
    match all {
        Ok(mut all) => {
            all.sort_by(|a, b| b.name.cmp(&a.name)); // a name begins with the time
            BackupList::Listed(all.into_iter().map(seen).collect())
        }
        Err(why) => BackupList::Failed(why.detail),
    }
}

fn seen(backup: Backup) -> BackupSeen {
    let Backup { name, state, made, lasting, files, missing, .. } = backup;
    let made = made.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64);
    let is = match state {
        BackupState::Whole => BackupIs::Whole,
        BackupState::Damaged => BackupIs::Damaged,
        BackupState::Unreadable => BackupIs::Unreadable,
        BackupState::Newer => BackupIs::Newer,
    };
    BackupSeen { name, made, is, before_restoring: lasting, files, missing }
}

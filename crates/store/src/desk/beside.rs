//! What takes its time and touches no page: files that are added or come back from the trash, and backups. Each kind has a lane of its own.

use super::*;
use std::io::Read;

pub(crate) enum FileWish {
    Add {
        name: String,
        content: Box<dyn Read + Send>,
        approved: Option<PathBuf>,
    },
    ListTrash,
    PutBack {
        name: String,
        to: FilePath,
    },
    Discard(FilePath),
    Replace {
        files: Vec<(FilePath, Arc<[u8]>)>,
        note: Arc<[u8]>,
    },
    /// The note is not needed any more.
    Strike,
}

pub(crate) struct Adding {
    pub(crate) ticket: Ticket,
    pub(crate) number: Number,
    pub(crate) wish: FileWish,
    /// Deletions that are still owed: what lies in the trash under their numbers says how far they have come (D5).
    pub(crate) owed: Vec<Number>,
}

/// What the lane of what takes its time does next.
pub(crate) enum SlowJob {
    Backup(Ticket, BackupJob),
    /// A log that was given up goes to the history; `is_last`: no other waits.
    SortIn {
        log: u32,
        is_last: bool,
    },
    HowFar {
        ticket: Ticket,
        page: Option<Whose>,
        waiting: usize,
    },
    Versions(Ticket, Whose, Reading),
    Version(Ticket, Whose, VersionId),
    TookBack(Ticket, Vec<(Older, Whose)>, fn(&FilePath, &[u8]) -> Words),
    /// `past`: the logs that wait.
    Empty {
        emptying: Emptying,
        up_to: UpTo,
        past: Vec<u32>,
    },
}

/// What stood in the files goes, because the user said so: all of it, or that of this page.
pub(crate) struct Emptying {
    pub(crate) ticket: Ticket,
    pub(crate) page: Option<Whose>,
    /// Of the page's kept texts.
    pub(crate) belongs_to: String,
    /// `None`: the wish does not stand in the drawer yet.
    pub(crate) up_to: Option<UpTo>,
    /// A kept text that may have to go could not be read, so he is not told that all is gone.
    pub(crate) left: Option<Why>,
}

/// What came after the wish stays, whoever carries it out and however late: it goes by these numbers, never by a clock.
#[derive(Clone, Copy)]
pub(crate) struct UpTo {
    /// The last log that goes.
    pub(crate) log: u32,
    /// The kept texts before this one go. Under it the wish stands in the drawer until it is done or has failed.
    pub(crate) number: Number,
}

/// What becomes of old logs (D11).
pub(crate) struct ToSort {
    /// Given up, and not in the history yet; the oldest first.
    pub(crate) past: Vec<u32>,
    /// Not before.
    pub(crate) from: Moment,
    /// Why the last try failed.
    pub(crate) why: Option<Why>,
}

pub(crate) enum BackupJob {
    Make(BackupWish),
    List,
    /// Of this graph, or of the one with this drawer.
    /// All its files, or this one.
    Read(Option<String>, String, Option<FilePath>),
    Remove(String),
    ThatHold(FilePath),
    OfOthers,
    RemoveAllOf(String),
}

impl Desk {
    pub(crate) fn add(&mut self, name: &str, content: Box<dyn Read + Send>, approved: Option<PathBuf>) -> Ticket {
        self.wishes_for(FileWish::Add { name: name.into(), content, approved })
    }

    pub(crate) fn trash(&mut self) -> Ticket {
        self.wishes_for(FileWish::ListTrash)
    }

    pub(crate) fn put_back(&mut self, name: &str, to: FilePath) -> Ticket {
        self.wishes_for(FileWish::PutBack { name: name.into(), to })
    }

    pub(crate) fn discard(&mut self, path: FilePath) -> Ticket {
        self.wishes_for(FileWish::Discard(path))
    }

    pub(crate) fn replace(&mut self, files: Vec<(FilePath, Arc<[u8]>)>, note: Arc<[u8]>) -> Ticket {
        self.wishes_for(FileWish::Replace { files, note })
    }
    pub(crate) fn strike(&mut self) {
        self.wishes_for(FileWish::Strike);
    }

    fn wishes_for(&mut self, wish: FileWish) -> Ticket {
        let (ticket, number) = (self.ticket(), self.number());
        self.adding.push_back(Adding { ticket, number, wish, owed: vec![] });
        ticket
    }

    pub(crate) fn about_backups(&mut self, job: BackupJob) -> Ticket {
        let ticket = self.ticket();
        self.slow.push_back(SlowJob::Backup(ticket, job));
        ticket
    }

    pub(crate) fn next_for_adding(&mut self, now: Moment) -> Next<Adding> {
        if self.closing {
            self.lanes -= 1;
            return Next::End;
        }
        // The list of the trash, and a note that goes, change nothing in the graph.
        let changes = |a: &Adding| !matches!(a.wish, FileWish::ListTrash | FileWish::Strike);
        if self.waits_for_copy() && self.adding.front().is_some_and(changes) {
            return Next::Wait(NEVER);
        }
        if now < self.may_write_from && !self.adding.is_empty() {
            return Next::Wait(self.may_write_from - now);
        }
        // Whoever had the file open when it was deleted may still write into it, and that is looked for there (D3).
        if let Some(FileWish::PutBack { name, .. }) = self.adding.front().map(|a| &a.wish)
            && self.asides.iter().any(|aside| aside.in_trash && crate::trash::number_of(name) == Some(aside.number))
        {
            return Next::Wait(SECOND);
        }
        let Some(mut adding) = self.adding.pop_front() else { return Next::Wait(NEVER) };
        let owed = self.owing.iter().flat_map(|path| &self.files[path].owed);
        adding.owed = owed.filter(|o| o.errand.to.is_none()).map(|o| o.number).collect();
        Next::Do(adding)
    }

    pub(crate) fn next_slow(&mut self, now: Moment) -> Next<SlowJob> {
        if self.closing {
            self.lanes -= 1;
            return Next::End;
        }
        if let Some(job) = self.slow.pop_front() {
            return Next::Do(job);
        }
        let ToSort { past, from, why } = &self.to_sort;
        // A log after a wish that waits may give the page another name, under which its history would not be found.
        let up_to = self.emptying.iter().filter_map(|e| Some(e.up_to?.log)).min().unwrap_or(u32::MAX);
        let may_go = |log: &&u32| !self.replaced && **log <= up_to;
        let log = past.first().filter(may_go);
        // It asks what is sorted, so it comes after that, unless that fails.
        if (log.is_none() || why.is_some())
            && let Some(job) = self.after_sorting.pop_front()
        {
            return Next::Do(job);
        }
        let Some(log) = log else { return Next::Wait(NEVER) };
        if now < *from && !(past.len() > PILE && why.is_none()) {
            return Next::Wait(from - now);
        }
        Next::Do(SlowJob::SortIn { log: *log, is_last: past.len() == 1 })
    }

    pub(crate) fn sorted_in(&mut self, log: u32, result: Result<(), Why>, now: Moment) {
        if self.may_go_on().is_err() {
            return; // that is why, and the next start goes on
        }
        match &result {
            Ok(()) => self.to_sort.past.retain(|n| *n != log),
            Err(_) => self.to_sort.from = now + LONGEST_RETRY,
        }
        self.is_history_late(result.err());
    }

    /// Said at once, but only once.
    pub(super) fn is_history_late(&mut self, why: Option<Why>) {
        if self.to_sort.why.is_some() != why.is_some() {
            self.post(Message::HistoryLate(why.clone()));
        }
        self.to_sort.why = why;
    }

    pub(crate) fn history(&mut self, page: Option<&FilePath>) -> Ticket {
        let (ticket, waiting) = (self.ticket(), self.to_sort.past.len());
        let page = page.map(|page| self.files.whose(page));
        self.slow.push_back(SlowJob::HowFar { ticket, page, waiting });
        ticket
    }

    pub(crate) fn versions(&mut self, page: &FilePath, reading: Reading) -> Ticket {
        let ticket = self.ticket();
        self.slow.push_back(SlowJob::Versions(ticket, self.files.whose(page), reading));
        ticket
    }

    pub(crate) fn took_back(&mut self, all: Vec<Older>, words: fn(&FilePath, &[u8]) -> Words) -> Ticket {
        let ticket = self.ticket();
        let all =
            all.into_iter().map(|older| (self.files.whose(&older.path), older)).map(|(whose, older)| (older, whose));
        self.after_sorting.push_back(SlowJob::TookBack(ticket, all.collect(), words));
        ticket
    }

    pub(crate) fn version(&mut self, page: &FilePath, id: &VersionId) -> Ticket {
        let ticket = self.ticket();
        self.slow.push_back(SlowJob::Version(ticket, self.files.whose(page), id.clone()));
        ticket
    }

    pub(crate) fn empty(&mut self, page: Option<&FilePath>, belongs_to: &str) -> Ticket {
        let ticket = self.ticket();
        self.hurry(page.map(std::slice::from_ref));
        let (page, belongs_to) = (page.map(|page| self.files.whose(page)), belongs_to.into());
        self.emptying.push(Emptying { ticket, page, belongs_to, up_to: None, left: None });
        ticket
    }

    /// The kept texts are gone, and all logs up to this one given up; or why not.
    pub(crate) fn half_empty(
        &mut self,
        mut emptying: Emptying,
        up_to: UpTo,
        result: Result<(u32, Option<Why>), Why>,
        now: Moment,
    ) {
        match result {
            Ok((last, left)) => {
                emptying.left = left;
                self.gave_up_logs(last, Ok(()), now);
                self.slow.push_back(SlowJob::Empty { emptying, up_to, past: self.to_sort.past.clone() });
            }
            Err(why) => self.post(Message::Failed(emptying.ticket, why)),
        }
    }

    /// `result`: whether the wish stands in the drawer.
    pub(crate) fn noted_emptying(&mut self, emptying: Emptying, result: Result<UpTo, Why>) {
        match result {
            Ok(up_to) => self.emptying.push(Emptying { up_to: Some(up_to), ..emptying }),
            Err(why) => self.post(Message::Failed(emptying.ticket, why)),
        }
    }

    pub(crate) fn emptied(&mut self, Emptying { ticket, left, .. }: Emptying, past: &[u32], result: Result<(), Why>) {
        if result.is_ok() {
            self.to_sort.past.retain(|n| !past.contains(n));
        }
        let why = result.err().or(left);
        self.post(why.map_or(Message::Emptied(ticket), |why| Message::Failed(ticket, why)));
    }

    /// May something that takes long go on? Not if the graph is being closed, is gone, or has another writer.
    pub(crate) fn may_go_on(&self) -> Result<(), Why> {
        self.may_be_finished()?;
        if self.closing {
            return Err(Why { kind: Hindrance::Failed, detail: "the graph is being closed".into() });
        }
        Ok(())
    }

    /// May a backup that an act has relied on already be finished? Also while the graph is being closed.
    pub(crate) fn may_be_finished(&self) -> Result<(), Why> {
        if self.replaced { Err(Hindrance::Replaced.into()) } else { Ok(()) }
    }
}

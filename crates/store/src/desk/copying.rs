//! The copy of the whole folder before the first write (M7): what comes next, and what waits for it.

use super::*;
use crate::drawer::{CopyNote, Stage};

pub(crate) struct Copying {
    pub(crate) stage: Stage,
    /// After a failure, not before.
    from: Moment,
    /// Why, as the user knows it.
    why: Option<Why>,
    /// The user was told where it is, by this process.
    is_told: bool,
    /// He has read it, or goes on without it.
    is_struck: bool,
}

pub(crate) enum CopyJob {
    GoOn,
    /// The note goes, and with it all that waits for the copy. `is_first`: nothing was written into the graph before.
    Strike {
        is_first: bool,
    },
}

impl Copying {
    pub(crate) fn from(stage: Stage) -> Copying {
        Copying { stage, from: Moment::MIN, why: None, is_told: false, is_struck: false }
    }
}

impl Desk {
    /// Nothing may be written into the graph yet.
    pub(crate) fn waits_for_copy(&self) -> bool {
        self.copying.as_ref().is_some_and(|copying| copying.stage == Stage::Notes)
    }

    /// What is owed meanwhile stands in the log; whoever asks why it isn't in its file hears this.
    pub(super) fn says_why_it_waits(&mut self, now: Moment) {
        for path in self.owing.clone() {
            let file = self.file(&path);
            if let (None, Some(number)) = (&file.trouble, file.owed.first().map(|o| o.number)) {
                let why = Why::from(Hindrance::NotCopied);
                file.trouble = Some(Trouble { why: Some(why.clone()), again: now, tries: 0 });
                self.post(Message::Late(path, number, why));
            }
        }
    }

    pub(crate) fn strike_copy(&mut self) {
        self.copying.iter_mut().for_each(|copying| copying.is_struck = true);
    }

    pub(crate) fn next_to_copy(&mut self, now: Moment) -> Next<CopyJob> {
        let copying = self.copying.as_ref().filter(|_| !self.closing);
        let Some(Copying { stage, from, is_told, is_struck, .. }) = copying else {
            self.lanes -= 1;
            return Next::End;
        };
        match stage {
            _ if self.replaced => Next::Wait(NEVER),
            _ if *is_struck => Next::Do(CopyJob::Strike { is_first: *stage == Stage::Notes }),
            Stage::Whole if *is_told => Next::Wait(NEVER),
            _ if now < *from => Next::Wait(from - now),
            _ => Next::Do(CopyJob::GoOn),
        }
    }

    pub(crate) fn may_copy_on(&self) -> Result<(), Why> {
        if self.copying.as_ref().is_none_or(|copying| copying.is_struck) {
            return Err(Hindrance::NotCopied.into());
        }
        self.may_go_on()
    }

    /// `folder`: where it lies when all is there.
    pub(crate) fn copied(&mut self, result: Result<CopyNote, Why>, folder: PathBuf, now: Moment) {
        let is_cut_off = self.may_copy_on().is_err();
        let Some(copying) = &mut self.copying else { return };
        let told = match result {
            Ok(CopyNote { stage, missing, links }) => {
                (copying.stage, copying.is_told) = (stage, stage == Stage::Whole);
                let was_stuck = copying.why.take().is_some();
                match stage {
                    Stage::Whole => Some(FirstCopy::Whole { folder, missing, links }),
                    _ if was_stuck => None,
                    _ => return,
                }
            }
            Err(_) if is_cut_off => return, // by his word, or because the graph is closed
            Err(why) => {
                copying.from = now + LONGEST_RETRY;
                if copying.why.replace(why.clone()).as_ref() == Some(&why) {
                    return;
                }
                Some(FirstCopy::Stuck { why, has_notes: copying.stage != Stage::Notes })
            }
        };
        self.post(Message::FirstCopy(told));
    }

    pub(crate) fn struck_copy(&mut self, result: Result<(), Why>, now: Moment) {
        match (result, &mut self.copying) {
            (Ok(()), _) => {
                self.copying = None;
                self.post(Message::FirstCopy(None));
            }
            // it would be made at the next start, of what was changed meanwhile: so he goes on with it, and may say it again
            (Err(_), Some(copying)) => (copying.is_struck, copying.why, copying.from) = (false, None, now),
            (Err(_), None) => {}
        }
    }
}

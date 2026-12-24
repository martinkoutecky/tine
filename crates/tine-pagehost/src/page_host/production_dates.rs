//! The dates that tell whether a page was saved after a record of it was made
//! (`docs/storage-contract.md`).
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// The date a temp gets: after that of another file, or the same.
#[derive(Clone, Copy)]
pub(super) enum Date {
    After(Option<SystemTime>),
    As(Option<SystemTime>),
}

impl Date {
    pub fn is_set(self) -> bool {
        !matches!(self, Self::After(None) | Self::As(None))
    }

    /// The time to give a file the file system dated `own`, if another.
    pub fn given(self, own: SystemTime) -> Option<SystemTime> {
        match self {
            Self::After(other) => {
                (other.filter(|other| own <= *other)).and_then(|other| other.checked_add(LATER))
            }
            Self::As(other) => other,
        }
    }
}

/// How much later a file is dated whose own time is not after the other's:
/// the coarsest modification time a graph's file system keeps (FAT) is 2 s.
const LATER: Duration = Duration::from_secs(2);

/// When a page's file was put there: a file another program moved into place
/// can keep an older modification time, but not its creation time.
pub(super) fn page_date(path: &Path) -> Option<SystemTime> {
    let file = fs::metadata(path).ok()?;
    file.modified().ok().max(file.created().ok())
}

//! How one drive behaves. Every oddity is a switch of its own; the functions give the sets that real systems have.
//! What they are taken from stands in `world.md`; "believed" marks what does not stand there.

use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Settings {
    // What a loss of power does to what was not flushed. Content that was not flushed may always be lost, in part too.
    pub names_lost: NamesLost,
    /// A rename may be kept by half: the file has both names, or neither. Only with `NamesLost::Any`.
    pub rename_tears: bool,
    /// Flushing a file also keeps every change of names made before.
    pub flush_keeps_names: bool,
    /// A rename is on the medium when the call returns.
    pub rename_is_kept: bool,
    /// A rename over a file is kept only together with the content of the file that was renamed.
    pub rename_takes_content: bool,
    /// Closing a file that was written flushes it.
    pub close_flushes: bool,
    /// How long each flush takes, of a file or a folder: a busy drive. The caller stands still, others go on.
    pub flush_takes: Duration,

    // Calls that are refused.
    pub rename_if_free: bool,
    pub rename_swap: bool,
    pub hard_links: bool,
    /// The error of flushing a folder, if it is refused. 0: it is said to be done, and nothing is.
    pub folder_flush: Option<i32>,
    pub locks: Locks,

    // Names.
    pub fold: Fold,
    pub accents: Accents,
    /// Renaming a file to other capitals reports success and does nothing.
    pub keeps_old_capitals: bool,
    pub longest_name: Longest,
    /// Dots and blanks at the end of a name are dropped, `:` and the like refused, a path below a file is "not found".
    pub windows_names: bool,

    // Numbers and times.
    pub numbers: Numbers,
    /// File times are cut to this.
    pub time_step: Duration,
    pub birth_time: bool,
    /// Setting a modification time before the birth time moves the birth time back.
    pub birth_follows: bool,
    /// After a rename over a file, the new one shows the replaced one's modification time.
    pub replaced_time_stays: bool,

    /// A file another program holds (`Env::hold`) can't be opened, renamed, replaced or removed.
    pub held_refuses: bool,
    /// Bytes for all files together.
    pub space: Option<u64>,

    // What may happen at any call or notice, if chance or the search chooses it.
    pub notices: Notices,
    pub short_io: bool,
    /// A list is read in two halves, with time for others in between.
    pub list_in_halves: bool,
    pub faults: Vec<Fault>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NamesLost {
    /// They are on the medium when the call returns.
    Never,
    /// In the order they were made: the newest may be missing, never an older one alone (a journal).
    Newest,
    /// Any of them; only changes of one and the same name keep their order.
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Locks {
    Work,
    /// Asking gives `ErrorKind::Unsupported`.
    Unsupported,
    /// Everybody gets it.
    NoEffect,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fold {
    No,
    /// Letter by letter, `ß` is not `SS` (NTFS).
    Letters,
    /// `ß` is `SS` (APFS).
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Accents {
    /// Composed and decomposed letters make different names.
    Differ,
    /// They make the same name, which keeps the spelling it was given.
    Same,
    /// As `Same`, and every name is given back decomposed.
    Decomposed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Longest {
    Bytes(usize),
    Utf16(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Numbers {
    /// Never used again.
    Fresh,
    /// The lowest free one is used again at once.
    Reused,
    /// A file that is looked at again may have a new one.
    Changing,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Notices {
    /// None ever comes. Changes made on another machine are never announced anyway.
    pub silent: bool,
    pub missing: bool,
    pub doubled: bool,
    /// Three seconds late, so after newer ones.
    pub late: bool,
    /// Only the folder is named.
    pub merged: bool,
    /// All that were waiting, and this one, become one `Everywhere`.
    pub overflow: bool,
    /// The system gives no more watches (EMFILE, ENOSPC): a new one is refused, and one that is there does not reach
    /// into folders made from now on.
    pub used_up: bool,
}

/// A single call that fails, once. (What lasts is done with `space`, `Env::set_writable`, `Env::hold`.)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    NoSpace,
    Denied,
    Busy,
    Io,
    /// The name was made, changed or removed, and still the call says EIO.
    LostAnswer,
}

impl Settings {
    /// A Linux or macOS drive that promises only what POSIX does, and has no oddity. The hardest one for power loss.
    pub fn plain() -> Settings {
        Settings {
            names_lost: NamesLost::Any,
            rename_tears: false,
            flush_keeps_names: false,
            rename_is_kept: false,
            rename_takes_content: false,
            close_flushes: false,
            flush_takes: Duration::ZERO,
            rename_if_free: true,
            rename_swap: true,
            hard_links: true,
            folder_flush: None,
            locks: Locks::Work,
            fold: Fold::No,
            accents: Accents::Differ,
            keeps_old_capitals: false,
            longest_name: Longest::Bytes(255),
            windows_names: false,
            numbers: Numbers::Fresh,
            time_step: Duration::from_nanos(1),
            birth_time: true,
            birth_follows: false,
            replaced_time_stays: false,
            held_refuses: false,
            space: None,
            notices: Notices::default(),
            short_io: false,
            list_in_halves: false,
            faults: Vec::new(),
        }
    }

    /// With its default mount options (data=ordered, auto_da_alloc, which make a rename without a flush safe).
    /// Believed: the time step, one tick of the kernel.
    pub fn ext4() -> Settings {
        Settings {
            names_lost: NamesLost::Newest,
            flush_keeps_names: true,
            rename_takes_content: true,
            numbers: Numbers::Reused,
            time_step: Duration::from_millis(4),
            ..Settings::plain()
        }
    }

    /// Believed: that names are lost in order.
    pub fn apfs() -> Settings {
        Settings {
            names_lost: NamesLost::Newest,
            fold: Fold::Full,
            accents: Accents::Same,
            birth_follows: true,
            ..Settings::plain()
        }
    }

    /// Without a swap: Windows has no such call. Believed: that names are lost in order, and that a flushed file keeps its
    /// name. Microsoft says only that the flush writes the file's metadata too, and names no folder:
    /// https://learn.microsoft.com/windows/win32/fileio/file-caching and `NtFlushBuffersFileEx` (flags 0). SQLite flushes the
    /// folder on Unix and only the file on Windows (`syncDir`, "Not used on win32", in its os_win.c).
    pub fn ntfs() -> Settings {
        Settings {
            names_lost: NamesLost::Newest,
            flush_keeps_names: true,
            rename_is_kept: true,
            rename_swap: false,
            folder_flush: Some(0), // Windows has no such call, and the store's system there says so to nobody
            fold: Fold::Letters,
            longest_name: Longest::Utf16(255),
            windows_names: true,
            time_step: Duration::from_nanos(100),
            held_refuses: true,
            ..Settings::plain()
        }
    }

    /// The server is another machine: names reach it at once, content when it is flushed or the file closed.
    pub fn nfs() -> Settings {
        Settings {
            names_lost: NamesLost::Never,
            close_flushes: true,
            rename_if_free: false,
            rename_swap: false,
            folder_flush: Some(crate::errno::EINVAL),
            numbers: Numbers::Changing,
            birth_time: false,
            ..Settings::plain()
        }
    }

    /// The shared storage of Android 11 to 14. (An app's private storage: `ext4()` without hard links.)
    /// Believed: that names may be lost in any order, and that numbers may change.
    pub fn android() -> Settings {
        Settings {
            rename_if_free: false,
            rename_swap: false,
            hard_links: false,
            fold: Fold::Full,
            keeps_old_capitals: true,
            numbers: Numbers::Changing,
            replaced_time_stays: true,
            ..Settings::plain()
        }
    }

    /// A stick. Believed: all but the refusal of links and the folding.
    pub fn exfat() -> Settings {
        Settings {
            rename_tears: true,
            rename_swap: false,
            hard_links: false,
            fold: Fold::Letters,
            longest_name: Longest::Utf16(255),
            time_step: Duration::from_millis(10),
            ..Settings::plain()
        }
    }

    /// Everything that may happen at a call or a notice, may.
    pub fn troubled(self) -> Settings {
        Settings {
            notices: Notices {
                silent: self.notices.silent,
                missing: true,
                doubled: true,
                late: true,
                merged: true,
                overflow: true,
                used_up: self.notices.used_up,
            },
            short_io: true,
            list_in_halves: true,
            faults: vec![Fault::NoSpace, Fault::Denied, Fault::Busy, Fault::Io, Fault::LostAnswer],
            ..self
        }
    }
}

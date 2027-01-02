//! Other programs: each reads a page once and writes it back once, in one of the ways `world.md` tells of.

use crate::text::{File, MINE, NOTHING, THEIRS, Text};
use crate::world::{Name, Path, World};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum How {
    /// A new file, renamed over the old one: Syncthing, most editors.
    Replaces,
    /// Empties the file, then writes it: Logseq.
    InPlace,
    /// Empties it, then writes one block after the other, and may rest after each.
    InPieces,
    /// As in place, but into the file it had opened when it read, wherever that is now.
    HeldOpen,
    /// The file goes away and comes back: some sync services.
    AwayAndBack,
    /// The same, but it stays away for a long time.
    AwayForLong,
    /// A sync service brings `.tine-tmp` from another device, whose first errand is called 101, too.
    Syncs,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum What {
    /// Adds a block of its own.
    Adds(Text),
    /// Words this block differently.
    Changes(Text),
    Drops(Text),
    /// Writes back what it had read.
    Nothing,
    /// Deletes the file.
    Deletes,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Other {
    pub path: Path,
    pub how: How,
    pub what: What,
    /// It has read. `Some(None)`: there was no file.
    read: Option<File>,
    pub handle: Option<usize>,
    /// Its next step in writing; `None`: not begun.
    writing: Option<u8>,
    /// What it read is more than ten minutes old.
    pub old: bool,
    pub ended: bool,
}

/// What a step meant for the words, for the witness.
#[derive(Default)]
pub struct Written {
    /// Words it removed, and it had read them; or that it may take away as other programs do among themselves.
    pub gone: Text,
    pub new: Text,
    pub deleted: bool,
}

impl Other {
    pub fn new(path: Path, how: How, what: What) -> Other {
        Other { path, how, what, read: None, handle: None, writing: None, old: false, ended: false }
    }
    pub fn is_writing(&self) -> bool {
        self.writing.is_some() && !self.ended
    }
    /// The file it writes into now is this one.
    pub fn writes_into(&self, id: Option<usize>) -> bool {
        self.is_writing() && self.handle.is_some() && self.handle == id
    }
    pub fn has_read(&self) -> bool {
        self.read.is_some()
    }

    fn result(&self) -> File {
        let read = self.read.unwrap();
        let text = read.unwrap_or(NOTHING);
        match self.what {
            What::Adds(block) => Some(text | (block.blocks() & THEIRS)),
            What::Changes(block) if (text & block.blocks()).is_empty() => read,
            What::Changes(block) => Some(text.with(block, THEIRS)),
            What::Drops(block) => read.map(|t| t - block.blocks()),
            What::Nothing => read,
            What::Deletes => None,
        }
    }

    /// One step. `None`: there is no more.
    pub fn step(&mut self, world: &mut World) -> Option<Written> {
        if self.ended {
            return None;
        }
        let page = Name::Page(self.path);
        if self.how == How::Syncs {
            (self.read, self.ended) = (Some(None), true);
            world.sync(Name::Temp(101), self.result());
            return Some(Written::default());
        }
        if self.read.is_none() {
            self.read = Some(world.holds(page));
            if self.how == How::HeldOpen {
                self.handle = world.id(page);
            }
            return Some(Written::default());
        }
        let there = world.page(self.path).unwrap_or(NOTHING);
        let Some(result) = self.result() else {
            // It deletes the file, or had found none and has nothing to write.
            self.ended = true;
            let deletes = self.what == What::Deletes && world.page(self.path).is_some();
            if deletes {
                world.put(self.path, None, NOTHING);
            }
            let gone = if deletes { there - MINE } else { NOTHING } | self.seen_and_removed(NOTHING);
            return Some(Written { gone: if deletes { gone } else { NOTHING }, new: NOTHING, deleted: deletes });
        };
        let step = self.writing.map_or(1, |s| s + 1);
        self.writing = Some(step);
        let mut written = Written::default();
        let last = match (self.how, step) {
            (How::Replaces, _) => {
                world.put(self.path, Some(result), result & THEIRS);
                true
            }
            (How::AwayAndBack | How::AwayForLong, 1) => {
                world.put(self.path, None, NOTHING);
                false
            }
            (How::AwayAndBack | How::AwayForLong, _) => {
                world.put(self.path, Some(result), result - MINE); // it had taken that away itself
                true
            }
            (_, 1) => {
                if self.how != How::HeldOpen || self.handle.is_none() {
                    if world.id(page).is_none() {
                        world.put(self.path, Some(NOTHING), NOTHING);
                    }
                    self.handle = world.id(page);
                }
                world.write_into(self.handle.unwrap(), NOTHING);
                false
            }
            (How::InPieces, _) if result.first(step - 1) != result => {
                world.write_into(self.handle.unwrap(), result.first(step - 1));
                false
            }
            _ => {
                let id = self.handle.unwrap();
                world.write_into(id, result);
                if !world.is_open(id) {
                    written.gone = result - MINE; // too late, by its own fault
                }
                true
            }
        };
        if step == 1 {
            // Words of other programs that it overwrites unseen are theirs to lose.
            written.gone = (there & THEIRS) - result;
        }
        if last {
            self.ended = true;
            written.new = (result & THEIRS) - written.gone;
            written.gone = written.gone | self.seen_and_removed(result);
        }
        Some(written)
    }

    fn seen_and_removed(&self, result: Text) -> Text {
        // A copy read more than ten minutes ago counts as if it had seen everything (01, "Where protection ends").
        let seen = if self.old { MINE } else { self.read.unwrap().unwrap_or(NOTHING) };
        seen - result
    }

    /// The computer has died, and this program with it. What it leaves unwritten is its own loss.
    pub fn dies(&mut self) -> Text {
        let lost = if self.is_writing() { self.read.unwrap().unwrap_or(NOTHING) - MINE } else { NOTHING };
        self.ended = true;
        self.handle = None;
        lost
    }
}

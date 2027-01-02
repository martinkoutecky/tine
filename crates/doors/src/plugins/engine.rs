//! What runs a plugin's program, as the door sees it. `app` is one (a hidden web view for each), a test another.
use std::sync::mpsc::SyncSender;

/// Takes what one running program says, in its order. It has no store: while the door has not taken the last, the next ones wait
/// with the program.
pub type Says = SyncSender<Said>;

pub trait Engine: Send + Sync {
    /// The program begins. Returns at once; what fails comes by `says`.
    fn start(&self, program: &str, says: Says) -> Box<dyn Runs>;
}

/// A program that runs. Dropped: it ends, even in a loop; this returns at once.
pub trait Runs: Send {
    /// A line for it. Returns at once. If it runs no more, `Ended` is on the way.
    fn hears(&self, line: &str);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    Line(String),
    /// It is through with its beginning, or with one line that it was given.
    DoneWith,
    /// It has thrown this and nobody caught it. It runs on.
    Fault(String),
    /// It runs no more, and nothing comes after this.
    Ended(Why),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// It had nothing to do for a while, and begins again when it is needed.
    Rests,
    /// It held more memory than a plugin may.
    Ate,
    /// Its process has gone by itself, or somebody outside has ended it.
    Died,
    /// It could not begin, and why.
    NotBegun(String),
}

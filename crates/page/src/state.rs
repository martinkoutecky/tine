//! The states of a task: the word at the start of a block.
use crate::every::every;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum State {
    Todo,
    Doing,
    Now,
    Later,
    Waiting,
    Wait,
    Started,
    InProgress,
    Done,
    Canceled,
    Cancelled,
}

impl State {
    pub const ALL: &'static [State] =
        every!(State: Todo, Doing, Now, Later, Waiting, Wait, Started, InProgress, Done, Canceled, Cancelled);

    pub fn word(self) -> &'static str {
        match self {
            State::Todo => "TODO",
            State::Doing => "DOING",
            State::Now => "NOW",
            State::Later => "LATER",
            State::Waiting => "WAITING",
            State::Wait => "WAIT",
            State::Started => "STARTED",
            State::InProgress => "IN-PROGRESS",
            State::Done => "DONE",
            State::Canceled => "CANCELED",
            State::Cancelled => "CANCELLED",
        }
    }
    pub fn of_word(word: &str) -> Option<State> {
        State::ALL.iter().copied().find(|state| state.word() == word)
    }
    /// Neither done nor cancelled.
    pub fn is_open(self) -> bool {
        !matches!(self, State::Done | State::Canceled | State::Cancelled)
    }
    /// Its time record runs (C7).
    pub fn is_running(self) -> bool {
        matches!(self, State::Doing | State::Now)
    }
}

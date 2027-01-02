use acts::{Accepted, Answers, Refused, Sender};
use rules::{Edit, PageId, TYPED_NOW};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use store::{Answer, Number};

/// How a wish was answered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Answered {
    Accepted(Accepted),
    Refused(Refused),
}

/// By what a sender knows his wish again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Ask {
    /// In his row (T2).
    Number(u64),
    /// Outside of it.
    Ticket(u64),
}

/// So many answers to the wishes of a row are remembered here; a sender keeps far fewer without an answer.
const REMEMBERED: usize = 1000;

pub(crate) struct Senders {
    log: u32,
    ever: u32,
    windows: u32,
    /// So many times windows were asked for their last number.
    requests: u64,
    /// In a fixed order, or a run in the simulator could not be repeated.
    all: BTreeMap<Sender, One>,
    answers: HashMap<(Sender, Ask), Answered>,
}

#[derive(Default)]
pub(crate) struct One {
    /// Of his row: the last number that came, and the last that was answered.
    pub(crate) came: u64,
    pub(crate) done: u64,
    pub(crate) shows: Vec<PageId>,
    /// He wishes in a row of his own, says his last number when asked and owing, and hears what every window is told; else he is a
    /// command.
    pub(crate) is_window: bool,
    /// The window has said that it isn't seen. Until it says so it is in front: it need not say that it is.
    pub(crate) is_at_the_back: bool,
    /// The user has done something there that may not be here yet: it is, when a request with this number or a later one is
    /// answered. `None`: there is nothing to ask him for.
    pub(crate) owes: Option<u64>,
    /// He has asked for the kept texts, and hears whenever they change.
    pub(crate) hears_kept: bool,
    pub(crate) knows: VecDeque<u64>,
}

impl Senders {
    pub(crate) fn new(log: u32, answers: &[Answer]) -> Self {
        let mut senders =
            Senders { log, ever: 0, windows: 0, requests: 0, all: BTreeMap::new(), answers: HashMap::new() };
        for answer in answers {
            let sender = Sender { log: answer.sender.log, count: answer.sender.count };
            if let Ok(answered) = serde_json::from_slice(&answer.bytes) {
                senders.answers.insert((sender, Ask::of_log(answer.number)), answered);
            }
        }
        senders
    }

    /// The sender, and his number as a maker of letters: each window has its own.
    pub(crate) fn connect(&mut self, is_window: bool) -> (Sender, u32) {
        self.ever += 1;
        let sender = Sender { log: self.log, count: self.ever };
        self.all.insert(sender, One { is_window, ..One::default() });
        if is_window {
            self.windows += 1;
        }
        (sender, if is_window { TYPED_NOW + self.windows } else { TYPED_NOW })
    }

    pub(crate) fn get(&mut self, sender: Sender) -> Option<&mut One> {
        self.all.get_mut(&sender)
    }
    /// A command, or a plugin. `false` also of one that has gone.
    pub(crate) fn is_no_window(&self, sender: Sender) -> bool {
        self.all.get(&sender).is_some_and(|one| !one.is_window)
    }
    pub(crate) fn iter(&self) -> impl Iterator<Item = (Sender, &One)> {
        self.all.iter().map(|(s, one)| (*s, one))
    }
    pub(crate) fn gone(&mut self, sender: Sender) {
        self.all.remove(&sender);
    }
    /// The pages his window shows.
    pub(crate) fn shows(&self, sender: Sender) -> &[PageId] {
        self.all.get(&sender).map_or(&[], |one| &one.shows)
    }
    /// The last number done in the row of this sender; `None`: he is gone.
    pub(crate) fn done(&self, sender: Sender) -> Option<u64> {
        self.all.get(&sender).map(|one| one.done)
    }
    /// Something was given to this window: a key, a press, a paste.
    pub(crate) fn is_given(&mut self, sender: Sender) {
        let next = self.requests + 1; // one that is under way may have been answered before this came
        if let Some(one) = self.all.get_mut(&sender) {
            one.owes = Some(next);
        }
    }
    /// The number of a new request, and the windows it goes to: those that may owe something.
    pub(crate) fn asks(&mut self, but: Option<Sender>) -> (u64, Vec<Sender>) {
        self.requests += 1;
        let owes = |(s, one): &(&Sender, &One)| one.is_window && one.owes.is_some() && Some(**s) != but;
        (self.requests, self.all.iter().filter(owes).map(|(s, _)| *s).collect())
    }
    pub(crate) fn has_answered(&mut self, sender: Sender, request: u64) {
        if let Some(one) = self.all.get_mut(&sender) {
            one.owes = one.owes.filter(|since| *since > request);
        }
    }
    pub(crate) fn has_window_in_front(&self) -> bool {
        self.all.values().any(|one| one.is_window && !one.is_at_the_back)
    }
    pub(crate) fn shown(&self) -> BTreeSet<PageId> {
        self.all.values().flat_map(|o| o.shows.iter().copied()).collect()
    }

    pub(crate) fn answered(&self, sender: Sender, ask: Ask) -> Option<Answered> {
        self.answers.get(&(sender, ask)).cloned()
    }

    /// What follows this wish in his row is done without it (T17).
    pub(crate) fn goes_on(&mut self, sender: Sender, ask: Ask) {
        if let (Ask::Number(number), Some(one)) = (ask, self.all.get_mut(&sender)) {
            one.done = one.done.max(number);
        }
    }

    pub(crate) fn remember(&mut self, sender: Sender, ask: Ask, answered: Answered) {
        if let (Ask::Number(number), Some(one)) = (ask, self.all.get_mut(&sender)) {
            one.done = one.done.max(number);
            one.knows.push_back(number);
            if one.knows.len() > REMEMBERED
                && let Some(old) = one.knows.pop_front()
            {
                self.answers.remove(&(sender, Ask::Number(old)));
            }
        }
        self.answers.insert((sender, ask), ask.in_short(answered));
    }
}

impl Ask {
    pub(crate) fn answers(self, sender: Sender) -> Answers {
        match self {
            Ask::Number(number) => Answers::Wish { sender, number },
            Ask::Ticket(ticket) => Answers::Ticket { sender, ticket },
        }
    }
    /// Of a wish in a row only whether it was done is remembered: whoever asks again gets the pages whole.
    fn in_short(self, answered: Answered) -> Answered {
        match (self, answered) {
            (Ask::Number(_), Answered::Accepted(a)) => {
                Answered::Accepted(Accepted { edit: Edit::default(), whole: vec![], ..a })
            }
            (_, answered) => answered,
        }
    }

    /// The answer as the log remembers it.
    pub(crate) fn answer(self, sender: Sender, answered: Answered) -> Answer {
        let bytes = serde_json::to_vec(&self.in_short(answered)).expect("an answer is JSON").into();
        Answer { sender: Number { log: sender.log, count: sender.count }, number: self.for_log(), bytes }
    }

    pub(crate) fn for_log(self) -> u64 {
        match self {
            Ask::Number(n) => 2 * n,
            Ask::Ticket(n) => 2 * n + 1,
        }
    }
    fn of_log(number: u64) -> Self {
        if number.is_multiple_of(2) { Ask::Number(number / 2) } else { Ask::Ticket(number / 2) }
    }
}

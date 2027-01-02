//! The thread that answers questions about a graph. It alone holds the lists and the questions that are shown, and asks
//! these again when something has changed (15, F2 and F4). All it knows can be thrown away at any moment.
use crate::{ToWindow, trial};
use authority::{Changed, Running, Sender, Snapshot};
use facts::{Answer, Asked, Clock, Liking, Lists, Meanwhile, Question, answer_and};
use page::Day;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// While somebody types, the answers wait for a pause of this length,
const PAUSE: Duration = Duration::from_millis(300);
/// but never longer than this.
const LATEST: Duration = Duration::from_secs(2);
/// So often it is looked whether a new day has begun, while a query is shown; a computer that slept did not count the hours.
const GLANCE: Duration = Duration::from_secs(20);

/// By who asks and his number: the question, and the flag that he wants no more of it.
type Waiting = HashMap<(Sender, u64), (Question, Arc<AtomicBool>)>;

/// Hands questions to the thread.
pub(crate) struct Questions {
    queue: mpsc::Sender<Message>,
    /// What each one who asks waits for, by his number.
    waiting: Mutex<Waiting>,
}

/// Where an answer goes. `None`: Tine broke down over the question, by a fault of its own.
pub(crate) enum To {
    Window(mpsc::Sender<ToWindow>),
    /// With the graph as it was then, as the blocks in it are to be named.
    Command(mpsc::Sender<(Arc<Snapshot>, Option<Answer>)>),
}

enum Message {
    Ask(Box<Shown>),
    /// Nobody waits for some question any more.
    Gone,
    Changed(Changed),
    /// To be told by this number when all that is shown has been answered of the graph as it is now, or later.
    Stand {
        number: u64,
        to: mpsc::Sender<ToWindow>,
    },
}

struct Shown {
    number: u64,
    asked: Asked,
    to: To,
    is_new: bool,
}

impl Questions {
    pub(crate) fn of(graph: &Running) -> Self {
        let (queue, come) = mpsc::channel();
        let changes = graph.changes();
        let (lists, shown, today) = (Lists::default(), Vec::new(), Running::now().day);
        let answering =
            Answering { graph: graph.clone(), lists, shown, early: vec![], due: None, stand: vec![], today };
        thread::spawn(move || answering.run(&come));
        let changed = queue.clone();
        thread::spawn(move || changes.into_iter().all(|c| changed.send(Message::Changed(c)).is_ok()));
        Questions { queue, waiting: Mutex::default() }
    }

    /// What is asked by this number next takes the place of what the old one asked.
    pub(crate) fn goes_on_as(&self, by: Sender, old: u64, number: u64) {
        let mut waiting = self.waiting();
        if let Some(asked) = waiting.remove(&(by, old)) {
            waiting.insert((by, number), asked);
        }
    }

    /// Answered now and after each change, until this number asks something else or `no_more` comes. The same question with
    /// another `most` gives more or fewer rows of it.
    pub(crate) fn ask(&self, by: Sender, number: u64, question: Question, liking: Liking, most: usize, to: To) {
        let mut asked = Asked::new(question.clone(), most);
        asked.liking = liking;
        {
            let mut waiting = self.waiting();
            match waiting.get(&(by, number)) {
                Some((before, gone)) if before.same_source(&question) => {
                    asked.gone = gone.clone();
                    waiting.insert((by, number), (question, asked.gone.clone()));
                }
                before => {
                    before.iter().for_each(|(_, gone)| gone.store(true, Relaxed));
                    waiting.insert((by, number), (question, asked.gone.clone()));
                }
            }
        }
        self.tell(Message::Ask(Box::new(Shown { number, asked, to, is_new: true })));
    }

    /// Tells by this number when no answer is older than this moment.
    pub(crate) fn stand(&self, number: u64, to: mpsc::Sender<ToWindow>) {
        self.tell(Message::Stand { number, to });
    }

    pub(crate) fn no_more(&self, by: Sender, number: u64) {
        self.gone(|who, n| who == by && n == number);
    }

    /// He is gone, with all his questions.
    pub(crate) fn has_gone(&self, by: Sender) {
        self.gone(|who, _| who == by);
    }

    fn gone(&self, is_gone: impl Fn(Sender, u64) -> bool) {
        self.waiting().retain(|(who, number), (_, gone)| {
            let goes = is_gone(*who, *number);
            if goes {
                gone.store(true, Relaxed);
            }
            !goes
        });
        self.tell(Message::Gone);
    }

    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self, message: Message) {
        self.queue.send(message).expect("the thread ends only when nobody can tell it anything");
    }
}

struct Answering {
    graph: Running,
    lists: Lists,
    shown: Vec<Shown>,
    /// Came while others were answered, and was not heard yet.
    early: Vec<Message>,
    due: Option<Due>,
    /// Who waits for `Message::Stand`.
    stand: Vec<(u64, mpsc::Sender<ToWindow>)>,
    /// The day of the answers.
    today: Day,
}

/// When what is shown is to be asked again.
#[derive(Clone, Copy)]
pub(crate) struct Due {
    pub(crate) at: Instant,
    latest: Instant,
}

impl Due {
    /// After letters only a pause brings the answers, after anything else they come at once.
    pub(crate) fn after(before: Option<Due>, may_wait: bool, now: Instant) -> Due {
        if !may_wait {
            return Due { at: now, latest: now };
        }
        let latest = before.map_or(now + LATEST, |d| d.latest);
        Due { at: (now + PAUSE).min(latest), latest }
    }
}

impl Answering {
    fn run(mut self, come: &Receiver<Message>) {
        store::outside::steps_back();
        loop {
            let glance = self.rests_on_the_day().then(|| Instant::now() + GLANCE);
            let first = match self.due.map(|due| due.at).into_iter().chain(glance).min() {
                _ if !self.early.is_empty() => Ok(None),
                None => come.recv().map(Some).map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => come.recv_timeout(at.saturating_duration_since(Instant::now())).map(Some),
            };
            let first = match first {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let early = std::mem::take(&mut self.early);
            for message in early.into_iter().chain(first).chain(come.try_iter()) {
                self.hear(message);
            }
            // put away only when the others have their answers: a letter may be in every block of the graph
            let _gone: Vec<Shown> = self.shown.extract_if(.., |one| one.asked.gone.load(Relaxed)).collect();
            let before = std::mem::replace(&mut self.today, Running::now().day);
            if before != self.today && self.rests_on_the_day() {
                self.due = Some(Due::after(self.due, false, Instant::now()));
            }
            if self.shown.is_empty() {
                self.due = None;
            }
            // the snapshot is taken after they have asked, so it has all that they knew
            let stand = std::mem::take(&mut self.stand);
            if !stand.is_empty() {
                self.due = Some(Due::after(self.due, false, Instant::now()));
            }
            let all = self.due.take_if(|due| due.at <= Instant::now()).is_some();
            let mut these: Vec<&mut Shown> = self.shown.iter_mut().filter(|one| all || one.is_new).collect();
            if !these.is_empty() {
                let (graph, early) = (self.graph.snapshot(), &mut self.early);
                answer_these(&graph, &mut self.lists, &mut these, &mut |lists| {
                    early.extend(come.try_iter().map(|new| answered_from(lists, &graph, new)));
                });
                these.into_iter().for_each(|one| one.is_new = false);
            }
            for (number, to) in stand {
                drop(to.send(ToWindow::AnswersStand(number)));
            }
        }
    }

    /// Is a query among what is shown?
    fn rests_on_the_day(&self) -> bool {
        self.shown.iter().any(|one| one.asked.question().query().is_some())
    }

    fn hear(&mut self, message: Message) {
        match message {
            Message::Ask(new) => {
                let same = self.shown.iter_mut().find(|one| Arc::ptr_eq(&one.asked.gone, &new.asked.gone));
                match same {
                    Some(one) => {
                        let most = new.asked.most;
                        one.asked.retarget(new.asked.into_question());
                        one.asked.most = most;
                        one.asked.is_told_anew();
                        (one.number, one.to, one.is_new) = (new.number, new.to, new.is_new);
                    }
                    None => self.shown.push(*new),
                }
            }
            Message::Gone => {}
            Message::Stand { number, to } => self.stand.push((number, to)),
            Message::Changed(changed) => {
                // while the files are being read, one change comes after the other
                let may_wait = changed.by_letters || changed.reading;
                self.due = Some(Due::after(self.due, may_wait, Instant::now()));
            }
        }
    }
}

/// A name that is typed while others are answered waits for none of their walks. Whatever is no such question, or breaks Tine,
/// has its turn when they are done.
fn answered_from(lists: &Lists, graph: &Arc<Snapshot>, new: Message) -> Message {
    let Message::Ask(mut one) = new else { return new };
    let Shown { number, asked, to, is_new } = &mut *one;
    if !asked.gone.load(Relaxed) {
        let done = catch_unwind(AssertUnwindSafe(|| {
            trial::breaks_down_over(asked.question(), *number);
            asked.answers_from(lists, graph, clock(), |answer| say(to, *number, graph, Some(answer)))
        }));
        *is_new = !done.unwrap_or(false);
    }
    Message::Ask(one)
}

fn clock() -> Clock {
    Clock { now: Running::now(), since_1970: Running::since_1970 }
}

/// Whoever has gone does not hear it.
fn say(to: &To, number: u64, graph: &Arc<Snapshot>, answer: Option<Answer>) {
    match to {
        To::Window(window) => drop(window.send(ToWindow::Answer { number, answer })),
        To::Command(command) => drop(command.send((graph.clone(), answer))),
    }
}

/// If Tine breaks down over them, each is asked by itself, so that one costs no other.
fn answer_these(graph: &Arc<Snapshot>, lists: &mut Lists, these: &mut [&mut Shown], meanwhile: Meanwhile) {
    let (mut asked, to): (Vec<&mut Asked>, Vec<(&To, u64)>) =
        these.iter_mut().map(|one| (&mut one.asked, (&one.to, one.number))).unzip();
    let say = |i: usize, answer: Option<Answer>| say(to[i].0, to[i].1, graph, answer);
    let done = catch_unwind(AssertUnwindSafe(|| {
        for (one, (_, number)) in asked.iter().zip(&to) {
            trial::breaks_down_over(one.question(), *number);
        }
        answer_and(graph, clock(), lists, &mut asked, |i, answer| say(i, Some(answer)), meanwhile);
    }));
    match done {
        Ok(()) => {}
        Err(_) if to.len() == 1 => {
            say(0, None);
            asked[0].is_told_anew();
        }
        Err(_) => these.iter_mut().for_each(|one| answer_these(graph, lists, &mut [one], meanwhile)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In the middle of a walk: `facts` hands out the lists.
    #[test]
    fn a_name_waits_for_no_walk() {
        let (pages, directory, settings) = Default::default();
        let graph = Snapshot {
            revision: 1,
            pages,
            directory,
            settings,
            settings_broken: false,
            reading: false,
            not_read: vec![],
        };
        let (graph, mut lists) = (Arc::new(graph), Lists::default());
        answer_and(&graph, clock(), &mut lists, &mut [], |_, _| {}, &mut |_| {});
        let (tell, hears) = mpsc::channel();
        let asks = |question| {
            let (number, asked, to) = (7, Asked::new(question, 9), To::Window(tell.clone()));
            Message::Ask(Box::new(Shown { number, asked, to, is_new: true }))
        };
        let is_done = |message| matches!(message, Message::Ask(one) if !one.is_new);
        assert!(is_done(answered_from(&lists, &graph, asks(Question::Names { typed: "a".into() }))));
        assert!(matches!(hears.try_recv(), Ok(ToWindow::Answer { number: 7, answer: Some(_) })));
        let words = Question::Words { typed: "a".into(), on: None };
        assert!(!is_done(answered_from(&lists, &graph, asks(words))), "its own walk is still to come");
        assert!(hears.try_recv().is_err());
    }

    #[test]
    fn letters_wait_for_a_pause_but_not_for_ever() {
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        let mut due = Due::after(None, true, start);
        assert_eq!(due.at, ms(300));
        for typed in (100..=2000).step_by(100) {
            due = Due::after(Some(due), true, ms(typed));
            assert_eq!(due.at, ms((typed + 300).min(2000)));
        }
        // what an agent did meanwhile does not wait, and letters behind it do not hold it up
        due = Due::after(Some(Due::after(None, true, start)), false, ms(50));
        assert_eq!(Due::after(Some(due), true, ms(60)).at, ms(50));
    }
}

//! A plugin whose command somebody has pressed: it answers late, with no change or up to three, and sometimes it is switched off
//! in the middle and on again.

use crate::words::Words;
use acts::{Add, Answers, Cause, Cursor, Expects, Given, Hello, MayChange, News, Sender, What, Who, Wish};
use authority::Message;
use page::Moment;
use rules::{PageId, Run};
use sim_world::{Clock, Env};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::Duration;

const LAGS: [u64; 5] = [0, 20, 300, 1500, 4000];

/// By the sender and the number of its press.
type Pressed = (Sender, u64);

pub(crate) struct Plugin {
    env: Env,
    words: Words,
    /// As it is called since it was switched on last.
    pub(crate) me: Sender,
    writer: u32,
    number: u64,
    /// They keep their order.
    to_core: VecDeque<(Duration, Message)>,
    /// What has no answer yet, with the word it brings.
    unanswered: BTreeMap<(Sender, u64), (Pressed, String)>,
    /// The words that came because of each press: they go and come back together.
    brought: BTreeMap<Pressed, BTreeSet<String>>,
}

impl Plugin {
    pub(crate) fn new(env: &Env, hello: Hello, words: &Words) -> Self {
        Plugin {
            env: env.clone(),
            words: words.clone(),
            me: hello.sender,
            writer: hello.writer,
            number: 0,
            to_core: VecDeque::new(),
            unanswered: BTreeMap::new(),
            brought: BTreeMap::new(),
        }
    }

    /// What it was going to do is not done any more.
    pub(crate) fn is_switched_on_again(&mut self, hello: Hello) {
        (self.me, self.writer, self.number) = (hello.sender, hello.writer, 0);
        for (_, message) in std::mem::take(&mut self.to_core) {
            if let Message::Submit { sender, number, .. } = message {
                self.is_refused((sender, number));
            }
        }
    }

    fn says(&mut self, message: Message) {
        let last = self.to_core.back().map_or(Duration::ZERO, |m| m.0);
        let lag = self.env.elapsed() + Duration::from_millis(LAGS[self.env.choose(LAGS.len())]);
        self.to_core.push_back((lag.max(last), message));
    }

    pub(crate) fn arrives(&mut self) -> Option<Message> {
        let now = self.env.elapsed();
        self.to_core.pop_front_if(|m| m.0 <= now).map(|m| m.1)
    }
    pub(crate) fn next(&self) -> Option<Duration> {
        self.to_core.front().map(|m| m.0)
    }
    pub(crate) fn is_calm(&self) -> bool {
        self.to_core.is_empty() && self.unanswered.is_empty()
    }

    fn is_refused(&mut self, change: (Sender, u64)) -> Option<Pressed> {
        let (pressed, word) = self.unanswered.remove(&change)?;
        self.words.is_gone(&self.env, &word);
        Some(pressed)
    }

    /// It adds to one of these pages. Answers with all the words that came by the press of which this is another change.
    pub(crate) fn is_told(&mut self, news: &News, pages: &[PageId], now: Moment) -> Option<BTreeSet<String>> {
        let mut words = None;
        let is_answered = match news {
            News::Pressed { cause: Cause { sender, number }, .. } => {
                let changes = self.env.choose(4);
                for _ in 0..changes {
                    self.adds((*sender, *number), pages[self.env.choose(pages.len())], now);
                }
                if self.env.choose(6) == 5 {
                    self.env.say("the plugin is switched off");
                    self.says(Message::Gone { sender: self.me });
                }
                (changes == 0).then_some((*sender, *number))
            }
            News::Accepted(done) => {
                let Answers::Wish { sender, number } = done.answers else { return None };
                let (pressed, word) = self.unanswered.remove(&(sender, number))?;
                let all = self.brought.entry(pressed).or_default();
                all.insert(word);
                words = Some(all.clone());
                Some(pressed)
            }
            News::Refused(refused) => {
                let Answers::Wish { sender, number } = refused.answers else { return None };
                let pressed = self.is_refused((sender, number))?;
                self.env.say(&format!("a change of the plugin is refused: {:?}", refused.reason));
                Some(pressed)
            }
            _ => None,
        };
        // its run is over: if nothing came of it, the press waits for nothing any more
        if let Some((sender, number)) = is_answered
            && self.unanswered.values().all(|(pressed, _)| *pressed != (sender, number))
        {
            self.says(Message::IsOver(Cause { sender, number }));
        }
        words
    }

    fn adds(&mut self, (sender, number): Pressed, page: PageId, now: Moment) {
        let word = self.words.new_one('c');
        self.words.is_typed(&word);
        let given = Given {
            time: now,
            stamps: Run::none_of(self.writer),
            cursor: Cursor::Stays,
            within: None,
            composition: None,
            pressed: None,
            links: vec![],
        };
        let wish = Wish {
            what: What::Add(Add { page, place: None, text: word.clone(), author: None, sent: None }),
            given,
            from: Who::Plugin("dates".into()),
            because_of: Some(Cause { sender, number }),
            expects: Expects::Nothing,
            may_change: MayChange::Page(page),
        };
        self.number += 1;
        self.env.say(&format!("the plugin will put {word} there because of {number} of {sender:?}"));
        self.unanswered.insert((self.me, self.number), ((sender, number), word));
        self.says(Message::Submit { sender: self.me, number: self.number, wish });
    }
}

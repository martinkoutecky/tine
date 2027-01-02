//! `tine add WORD --page a`: it comes as a sender of its own, wishes one thing, waits until the files hold it, and goes.

use crate::words::Words;
use acts::{Add, Cursor, Expects, Given, Hello, MayChange, News, Sender, What, Who, Wish};
use authority::Message;
use page::Moment;
use rules::{PageId, Run};
use sim_world::Env;
use std::collections::VecDeque;

pub(crate) struct Command {
    env: Env,
    words: Words,
    pub(crate) me: Sender,
    word: String,
    to_core: VecDeque<Message>,
    pub(crate) is_answered: bool,
}

impl Command {
    pub(crate) fn new(env: &Env, hello: Hello, words: &Words, page: PageId, now: Moment) -> Self {
        let word = words.new_one('c');
        words.is_typed(&word);
        let what = What::Add(Add { page, place: None, text: word.clone(), author: None, sent: None });
        let stamps = Run::none_of(hello.writer);
        let given = Given {
            time: now,
            stamps,
            cursor: Cursor::Stays,
            within: None,
            composition: None,
            pressed: None,
            links: vec![],
        };
        let wish = Wish {
            what,
            given,
            from: Who::Agent,
            because_of: None,
            expects: Expects::Nothing,
            may_change: MayChange::Everything,
        };
        env.say(&format!("add {word}"));
        let me = hello.sender;
        let to_core =
            [Message::Listen { sender: me, pages: vec![page] }, Message::AskFor { sender: me, ticket: 1, wish }];
        Command { env: env.clone(), words: words.clone(), me, word, to_core: to_core.into(), is_answered: false }
    }

    pub(crate) fn arrives(&mut self) -> Option<Message> {
        self.to_core.pop_front()
    }

    pub(crate) fn is_told(&mut self, news: &News) {
        match news {
            News::Refused(refused) => {
                self.env.say(&format!("add {} is refused: {:?}", self.word, refused.reason));
                self.words.is_gone(&self.env, &self.word);
            }
            News::InFiles { all, .. } => {
                self.env.say(&format!("add {} is in the files: {all}", self.word));
                self.words.is_safe(&self.env, if *all { &self.word } else { "" });
            }
            _ => return,
        }
        self.is_answered = true;
        self.to_core.push_back(Message::Gone { sender: self.me });
    }
}

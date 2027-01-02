//! What a command is (O6): one text says how it is called, what it is given and what it does; the help, the reading of the
//! line, the message on the socket and the choice of what to run come from it.
use super::asked::{Doctor, Query, Refs, Search, Status};
use super::blocks::{Add, BlockShow, Delete, Edit, Embed, Move, PropRemove, PropSet, Ref};
use super::desk::{Desk, PATIENCE, Result, but_done, not_in_file, refusal, uncertain};
use super::given::Words;
use super::pages::{Journal, PageCreate, PageCurrent, PageDelete, PageRename, PageShow, Pages};
use super::publishing::{ExportLive, ExportQuery, ExportStatic};
use super::runs::{RunBegin, RunEnd, RunRevert, RunShow, alone};
use crate::report::{self, Printed, Recorded};
use crate::wire::{Asked, Begun, Failure};
use authority::{Accepted, Answered, Change, Expects, PageId, What};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub(crate) trait Described: Sized + Serialize + DeserializeOwned {
    /// How it is called, for the help. Its name are the small words at the start.
    const CALL: &'static str;
    const SAYS: &'static str;
    /// Its options that have their value as the next word.
    fn with_value() -> Vec<String>;
    fn given(words: &mut Words) -> std::result::Result<Self, String>;
}

/// It changes nothing: asked again, it answers again.
pub(crate) trait Reads: Described {
    type Answer: Said;
    fn answer(&self, desk: &mut Desk) -> Result<Self::Answer>;
}

/// It makes one wish.
pub(crate) trait Wishes: Described {
    /// What the answer needs and nobody can find once the wish is done: names and texts. The caller has it before the wish is
    /// made, and brings it back if Tine was started anew meanwhile; stamps mean nothing then.
    type Kept: Clone;
    type Answer: Said;
    /// The answer, if there is nothing to wish for.
    fn already(&self, _: &mut Desk) -> Result<Option<Self::Answer>> {
        Ok(None)
    }
    /// Looks, and refuses or says what to wish for.
    fn plan(&self, desk: &mut Desk) -> Result<Plan<Self::Kept>>;
    /// It is done and in the files: what to say, now or after a restart.
    fn told(&self, desk: &mut Desk, kept: Self::Kept, accepted: &Accepted) -> Result<Self::Answer>;
}

/// It touches more than the graph, so only the command line has it, until somebody decides otherwise.
pub(crate) trait Outside: Described {
    type Answer: Said;
    /// `begun`: to be told if it makes a wish, before that. If it doesn't, it is simply done again when it is asked again.
    fn answer(&self, desk: &mut Desk, begun: &mut dyn FnMut(Begun)) -> Result<Self::Answer>;
    /// What is said if its wish was accepted, and Tine was started anew before the answer.
    fn when_lost(&self) -> Failure {
        uncertain("Tine was started anew before it could answer")
    }
}

pub(crate) struct Plan<Kept> {
    pub what: What,
    pub expects: Expects,
    /// The page the answer is about.
    pub page: PageId,
    pub kept: Kept,
}

/// An answer: the same fields as data, or as a text to read.
pub(crate) trait Said: Serialize + Sized {
    fn as_text(&self) -> String;
    fn as_data(&self) -> String {
        report::line(self)
    }
    /// What a reader of the text has to know beside it.
    fn remarks(&self) -> Vec<String> {
        vec![]
    }
    /// What of it did not come, while the rest did.
    fn failures(&self) -> Vec<Failure> {
        vec![]
    }
    fn exit(&self) -> u8 {
        self.failures().first().map_or(0, Failure::exit)
    }
    /// What Git got of it.
    fn recorded(&mut self, _by_git: Recorded) {}
}

/// `NAME "how it is called": "what it does" { field: Type = "what is missing if it is not there" }`. The type says how a
/// field is read (`Given`).
macro_rules! command {
    ($name:ident $call:literal: $says:literal { $($field:ident: $type:ty $(= $what:literal)?),* $(,)? }) => {
        #[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        pub(crate) struct $name { $(pub $field: $type),* }

        impl $crate::commands::frame::Described for $name {
            const CALL: &'static str = $call;
            const SAYS: &'static str = $says;
            fn with_value() -> Vec<String> {
                let of_each: &[Vec<String>] =
                    &[$(<$type as $crate::commands::given::Given>::with_value(stringify!($field))),*];
                of_each.concat()
            }
            fn given(words: &mut $crate::commands::given::Words) -> std::result::Result<Self, String> {
                let _ = &words; // some are given nothing
                Ok($name { $($field: $crate::commands::given::Given::read(stringify!($field), concat!($($what)?), words)?),* })
            }
        }
    };
}
pub(super) use command;

/// All commands, by their kinds.
macro_rules! all {
    (
        Reads { $($reads:ident),* $(,)? }
        Wishes { $($wishes:ident),* $(,)? }
        Outside { $($outside:ident),* $(,)? }
    ) => {
        #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub(crate) enum Command { $($reads($reads),)* $($wishes($wishes),)* $($outside($outside),)* }

        pub(crate) const ALL: &[Entry] = &[
            $(all!(entry $reads, may_be_in_run: false),)*
            $(all!(entry $wishes, may_be_in_run: true),)*
            $(all!(entry $outside, may_be_in_run: false),)*
        ];

        /// What a wish has to have again (`Wishes::Kept`).
        #[derive(Clone, Debug, Serialize, Deserialize)]
        pub(crate) enum Kept { $($wishes(<$wishes as Wishes>::Kept),)* }

        impl Desk {
            pub(super) fn does(&mut self, command: &Command, turn: Turn) -> Result<Printed> {
                match command {
                    $(Command::$reads(command) => self.reads(command, turn),)*
                    $(Command::$wishes(command) => {
                        let own = |kept| if let Kept::$wishes(kept) = kept { Some(kept) } else { None };
                        self.wishes(command, turn, Kept::$wishes, own)
                    })*
                    $(Command::$outside(command) => self.outside(command, turn),)*
                }
            }
        }
    };
    (entry $name:ident, may_be_in_run: $may:literal) => {
        Entry {
            call: $name::CALL,
            says: $name::SAYS,
            may_be_in_run: $may,
            with_value: $name::with_value,
            given: |words| $name::given(words).map(Command::$name),
        }
    };
}
all! {
    Reads { Status, Doctor, PageShow, PageCurrent, Journal, BlockShow, Pages, Search, Refs, Query }
    Wishes { PageCreate, PageRename, PageDelete, Ref, Embed, Add, Edit, PropSet, PropRemove, Move, Delete }
    Outside { RunBegin, RunShow, RunEnd, RunRevert, ExportStatic, ExportLive, ExportQuery }
}

/// A command in the list, before anything was given to it.
pub(crate) struct Entry {
    pub call: &'static str,
    pub says: &'static str,
    /// Its wish may be recorded in Git, as an agent's.
    pub may_be_in_run: bool,
    pub with_value: fn() -> Vec<String>,
    pub given: fn(&mut Words) -> std::result::Result<Command, String>,
}

impl Entry {
    /// One word, or two: `page delete`.
    pub(crate) fn name(&self) -> impl Iterator<Item = &'static str> {
        self.call.split(' ').take_while(|word| word.bytes().all(|b| b.is_ascii_lowercase()))
    }
}

/// A command as it was called.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Call {
    pub command: Command,
    pub run: Option<InRun>,
    pub as_data: bool,
}

/// Git gets what this writes, as an entry of a run, under this name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct InRun {
    pub run: String,
    pub agent: String,
}

/// What goes with a command while it is carried out.
pub(super) struct Turn<'a> {
    pub run: Option<InRun>,
    pub as_data: bool,
    /// It was sent to an earlier holder, who had told this and was gone then.
    pub again: Option<Begun>,
    /// Tells the caller, before the wish is made.
    pub begun: &'a mut dyn FnMut(Begun),
}

/// What the caller has of a wish while it is made; it means nothing to him.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Carried {
    /// The names of the pages it is about.
    pages: Vec<String>,
    kept: Kept,
}

impl Desk {
    fn reads<C: Reads>(&mut self, command: &C, turn: Turn) -> Result<Printed> {
        Ok(Printed::of(&command.answer(self)?, turn.as_data))
    }

    /// `into` and `own`: its kind of `Kept`, and back.
    fn wishes<C: Wishes>(
        &mut self,
        command: &C,
        turn: Turn,
        into: fn(C::Kept) -> Kept,
        own: fn(Kept) -> Option<C::Kept>,
    ) -> Result<Printed> {
        let Turn { run, as_data, again, begun } = turn;
        let answered =
            again.and_then(|Begun { asked, kept }| Some((self.graph.answered(asked.sender, asked.ticket)?, kept)));
        let answer = match answered {
            Some((Answered::Refused(refused), _)) => return Err(refusal(refused.reason)),
            Some((Answered::Accepted(accepted), carried)) => {
                let carried = carried.and_then(|Carried { pages, kept }| Some((pages, own(kept)?)));
                let (pages, kept) = carried.ok_or_else(|| uncertain("another version of Tine has done it"))?;
                self.is_new_start = true;
                self.until_carried_out(pages, &accepted).map_err(but_done)?;
                let mut answer = command.told(self, kept, &accepted).map_err(but_done)?;
                if run.is_some() {
                    let lost = "Tine was started anew before it could say whether Git has it; see `run show`";
                    answer.recorded(Recorded::not(lost));
                }
                answer
            }
            None => match command.already(self)? {
                Some(answer) => answer,
                None => self.first_time(command, run, begun, into)?,
            },
        };
        Ok(Printed::of(&answer, as_data))
    }

    fn outside<C: Outside>(&mut self, command: &C, turn: Turn) -> Result<Printed> {
        let Turn { as_data, again, begun, .. } = turn;
        match again.and_then(|Begun { asked, .. }| self.graph.answered(asked.sender, asked.ticket)) {
            Some(Answered::Accepted(_)) => Err(command.when_lost()),
            Some(Answered::Refused(refused)) => Err(refusal(refused.reason)),
            None => Ok(Printed::of(&command.answer(self, begun)?, as_data)),
        }
    }

    fn first_time<C: Wishes>(
        &mut self,
        command: &C,
        run: Option<InRun>,
        begun: &mut dyn FnMut(Begun),
        into: fn(C::Kept) -> Kept,
    ) -> Result<C::Answer> {
        let ledger = run.map(|InRun { run, agent }| self.ledger(run, agent)).transpose()?;
        let _alone = ledger.is_some().then(alone);
        let Plan { what, expects, page, kept } = command.plan(self)?;
        let mut on = what.pages();
        on.push(page);
        on.sort_unstable();
        on.dedup();
        if let Some(ledger) = &ledger {
            self.is_recordable(ledger, on.iter().map(|page| (*page, None)))?;
        }
        let subject = self.subject(&what, page);
        let graph = self.graph.snapshot();
        let pages = on.into_iter().filter_map(|page| graph.directory.name_of(page).map(str::to_owned)).collect();
        let kept_there = Some(Carried { pages, kept: into(kept.clone()) });
        let (accepted, on_pages) =
            self.do_wish(what, expects, |asked: Asked| begun(Begun { asked, kept: kept_there }))?;
        let (true, on_pages) = on_pages.ok_or_else(|| not_in_file(&self.graph))? else {
            return Err(not_in_file(&self.graph));
        };
        let mut answer = command.told(self, kept, &accepted).map_err(but_done)?;
        if let Some(ledger) = ledger {
            answer.recorded(self.record(&ledger, subject, &on_pages, None));
        }
        Ok(answer)
    }

    /// The wish was accepted by an earlier holder of the graph, who could not say so any more: until the files have it.
    fn until_carried_out(&mut self, mut pages: Vec<String>, accepted: &Accepted) -> Result<()> {
        self.until_read()?;
        pages.extend(accepted.edit.0.iter().filter_map(|change| match change {
            Change::Name { name, .. } => Some(name.clone()),
            _ => None,
        }));
        let mut on = Vec::new();
        for page in pages {
            on.push(self.page_named(page)?.page.id);
        }
        let until = Instant::now() + PATIENCE;
        while self.graph.standing().owed.iter().any(|o| on.contains(&o.page)) {
            if Instant::now() > until {
                return Err(not_in_file(&self.graph));
            }
            sleep(Duration::from_millis(20));
        }
        Ok(())
    }
}

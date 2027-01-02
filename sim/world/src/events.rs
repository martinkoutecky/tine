//! What happened in a run, one after the other, for a test that compares it with something else: `Sim::record`, then
//! `Sim::events`. Only what changes something; and flushes, deaths, and whatever a program wants noted between these.

use crate::Rename;
use crate::run::{Env, Program, Sim, World};
use std::any::Any;
use std::path::Path;

pub struct Event {
    /// The program.
    pub by: String,
    pub tested: bool,
    pub what: Happened,
    /// The program was told so.
    pub failed: bool,
    /// It happened, whatever the program was told.
    pub done: bool,
}

/// Paths are from `/`.
pub enum Happened {
    /// Or made. `holds`: all that the file holds now. The path is the one it has now, wherever it was opened.
    Wrote {
        path: String,
        holds: Vec<u8>,
    },
    /// A file, or a folder.
    Flushed(String),
    Renamed(String, String, Rename),
    Removed(String),
    Killed,
    /// And these files are left.
    PowerLost(Vec<(String, Vec<u8>)>),
    /// By `Env::note`.
    Noted(Box<dyn Any + Send>),
}

impl Sim {
    pub fn record(&self) {
        self.world().events = Some(vec![]);
    }

    /// All since `record`.
    pub fn events(&self) -> Vec<Event> {
        self.world().events.take().unwrap_or_default()
    }
}

impl Env {
    pub fn note(&self, what: impl Any + Send) {
        self.with(|w| w.happened(self.program, true, || Some(Happened::Noted(Box::new(what)))));
    }

    pub(crate) fn event<T>(&self, result: &std::io::Result<T>, what: impl FnOnce(&World) -> Option<Happened>) {
        self.with(|w| {
            if w.events.is_some() {
                let what = what(w);
                w.happened(self.program, result.is_ok(), || what);
            }
        });
    }

    pub(crate) fn full(&self, w: &World, path: &Path) -> Option<String> {
        self.place(w, path, false).ok()
    }
}

impl World {
    pub(crate) fn happened(&mut self, by: usize, told_well: bool, what: impl FnOnce() -> Option<Happened>) {
        let done = self.last_done || told_well;
        let Program { name, tested, .. } = &self.programs[by];
        let (by, tested) = (name.clone(), *tested);
        if let Some(events) = &mut self.events
            && let Some(what) = what()
        {
            events.push(Event { by, tested, what, failed: !told_well, done });
        }
    }
}

//! All ways in and out of the process; each translates, none decides. design/18-doors.md
//!
//! `start` reads what the program was called with. Either that was a command, and it is done when `start` answers; or a
//! window is wanted and this process holds the graph now: the app makes the window and wires it to `Windows`.

mod answers;
mod arguments;
mod arrangement;
mod attachments;
mod begun;
mod bringing;
mod changes;
mod client;
mod coming;
mod commands;
mod device;
mod devices;
mod diagnostics;
mod files;
mod find;
mod found;
mod git;
mod graphs;
mod guide;
mod habits;
mod holder;
mod links;
mod pdf;
mod places;
pub mod plugins;
mod print;
mod publish;
mod queried;
mod report;
mod socket;
mod styles;
mod trial;
mod turns;
mod windows;
mod wire;
mod workspaces;
#[rustfmt::skip] // generated: tools/words writes it, in its own form
mod words;

pub use arrangement::{
    Arrangement, DraftLeft, Line, Parked, ReferencesOf, SectionLeft, SideBar, Size, Split, Tab, Visit, Where,
};
pub use attachments::Outside;
pub use bringing::{Given, Offered, OnClipboard, Piece, content};
pub use device::{
    AuthorMarks, Device, DeviceSetting, Dress, InLanguage, Look, MissingLinks, PdfTone, Spoken, Style, Theme, Thread,
    ThreadColour, WebLinks,
};
pub use devices::DeviceResult;
pub use diagnostics::{Activity, Inspection};
pub use files::{File, NoFile, Stretch, decoded};
pub use git::{GitAction, GitStatus, GitStop};
pub use graphs::{Cannot, Choice, First, Graphs, Led, Listed, Opened, Stands};
pub use holder::{Held, LastQuestion, Wanted, Wants};
pub use links::TineLink;
pub use pdf::{FromReader, OpenHow, PdfFile, PdfPlace, ReaderBounds, ReaderCommand, ReaderEvent, ToReader};
pub use print::{
    PreparedPrint, PrintMargins, PrintOutcome, PrintPayload, PrintRefusal, PrintRequest, PrintSides, PrintSize,
    PrintStart, PrintTarget,
};
pub use publish::{PublishChoice, PublishRequest, PublishedSite, SitePlace, ToPublish};
pub use styles::{OwnStyles, StylesTrouble};
pub use turns::Turns;
pub use windows::{
    About, Begin, CaptureKey, Closing, Died, ForTheApp, FromWindow, IsAt, LinkTo, NotYet, Opening, Planned, Show,
    ToWindow, Windows, Zoomed, leads_to_no_file,
};

pub use workspaces::{Woken, Workspace, WorkspaceWish, Workspaces};

/// How the splits share the window.
pub use arrangement::Area;

use arguments::{Called, Goal};
use report::Printed;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use wire::Code;
pub use wire::Failure;

/// What is left to do for the app.
pub enum Start {
    Done(ExitCode),
    /// The windows to begin with.
    App(Arc<Graphs>, First),
}

/// `arguments`: without the program's name.
pub fn start(arguments: impl Iterator<Item = String>) -> Start {
    let arguments: Vec<String> = arguments.collect();
    let as_data = arguments.iter().take_while(|a| *a != "--").any(|a| a == arguments::AS_DATA);
    let done = match arguments::read(arguments) {
        Ok(Called { goal: Goal::Text(text), .. }) => Ok(text),
        Ok(Called { graph, goal: Goal::Open { debug, wants } }) => return app(Some(&graph), debug, wants, as_data),
        Ok(Called { goal: Goal::Start { debug, wants }, .. }) => return app(None, debug, wants, as_data),
        Ok(Called { graph, goal: Goal::Serve }) => holder::serve(&graph).map(|()| String::new()),
        Ok(Called { graph, goal: Goal::Stop }) => client::stop(&graph).map(|()| String::new()),
        Ok(Called { graph, goal: Goal::Command(call) }) => match client::ask(&graph, call) {
            Ok(Printed { out, err, exit }) => {
                print!("{out}");
                eprint!("{err}");
                return Start::Done(ExitCode::from(exit));
            }
            Err(failure) => Err(failure),
        },
        Err(what) => Err(Failure::new(Code::BadArgs, what)),
    };
    Start::Done(match done {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(failure) => failed(&failure, as_data),
    })
}

fn failed(failure: &Failure, as_data: bool) -> ExitCode {
    eprint!("{}", if as_data { failure.as_data() } else { failure.as_text() });
    ExitCode::from(failure.exit())
}

fn app(graph: Option<&Path>, debug: bool, wants: Wants, as_data: bool) -> Start {
    match graphs::start(graph, debug, wants) {
        Ok(Some((graphs, first))) => Start::App(Arc::new(graphs), first),
        Ok(None) => Start::Done(ExitCode::SUCCESS), // the app that runs opens the window
        Err(failure) => Start::Done(failed(&failure, as_data)),
    }
}

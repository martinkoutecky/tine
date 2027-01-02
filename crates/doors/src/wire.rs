//! What goes over the socket between two processes of Tine: one line of JSON for each message.
use crate::Wants;
use crate::commands::{Call, Carried};
use crate::report::{self, Printed};
use authority::Sender;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum Request {
    Do(Call),
    /// The connection was lost after `Begun`: do it, or say what came of it.
    Again {
        begun: Begun,
        call: Call,
    },
    /// Another start of the program wants this on the graph this process holds.
    Window(Wants),
    /// To the app itself (`socket::app`): another start wants this on this graph, or if it names none, on the one in front.
    Start {
        graph: Option<PathBuf>,
        wants: Wants,
        #[serde(default)]
        token: Option<String>,
    },
    /// `tine serve` is to save, let the graph go and end.
    Stop,
}

/// Under which name the wish of a command goes (T2): the same when it is sent again.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct Asked {
    pub sender: Sender,
    pub ticket: u64,
}

/// A wish is about to be made.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Begun {
    pub asked: Asked,
    /// What the command wants to have again if it is asked again.
    pub kept: Option<Carried>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum Reply {
    Begun(Begun),
    Done(Answer),
    /// The window is there.
    Opened,
    /// `tine serve` has let the graph go: take it.
    Yours,
    /// The answer to `Stop`. `false`: this is the app, which ends with its last window.
    Stopped(bool),
}

pub(crate) type Answer = Result<Printed, Failure>;

/// Why a command was not done, or that nobody knows whether it was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub(crate) code: Code,
    pub(crate) message: String,
    /// The name to use, where one without proof was given.
    pub(crate) handle: Option<String>,
    /// The revision the page is at.
    pub(crate) rev: Option<String>,
    /// The pages that could be meant; of a link, the graphs.
    pub(crate) candidates: Vec<String>,
    /// The blocks that would refer to nothing.
    pub(crate) broken_refs: Box<[String]>,
}

/// The codes scripts depend on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Code {
    Internal,
    /// A website, as nobody can tell whether a page is private.
    NotExported,
    BadArgs,
    NotFound,
    Ambiguous,
    Busy,
    NotReached,
    Stale,
    Refused(Refusal),
    NotSafe,
    Uncertain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Refusal {
    Confirmation,
    PageExists,
    ReadOnly,
    RenamesPage,
    BrokenRef,
    RevisionRequired,
    DoesNotReadBack,
    WouldBeOfPage,
    CannotBeDone,
    Git,
    NotBuilt,
}

/// Why a graph, or a window on it, can't be there.
impl From<String> for Failure {
    fn from(why: String) -> Self {
        Failure::new(Code::NotReached, why)
    }
}

impl Failure {
    pub(crate) fn new(code: Code, message: impl std::fmt::Display) -> Self {
        Failure {
            code,
            message: message.to_string(),
            handle: None,
            rev: None,
            candidates: vec![],
            broken_refs: Box::default(),
        }
    }

    pub(crate) fn exit(&self) -> u8 {
        match self.code {
            Code::Internal => 1,
            Code::BadArgs => 2,
            Code::NotFound | Code::Ambiguous => 3,
            Code::Busy => 4,
            Code::NotReached => 5,
            Code::Stale | Code::Refused(_) | Code::NotExported => 6,
            Code::NotSafe => 7,
            Code::Uncertain => 8,
        }
    }

    fn word(&self) -> &'static str {
        match self.code {
            Code::Internal | Code::NotReached | Code::NotSafe => "internal",
            Code::BadArgs => "bad-args",
            Code::NotFound => "not-found",
            Code::Ambiguous => "ambiguous",
            Code::Busy => "busy",
            Code::Stale => "stale",
            Code::Refused(_) | Code::NotExported => "refused",
            Code::Uncertain => "uncertain",
        }
    }

    fn reason(&self) -> Option<&'static str> {
        let refusal = match self.code {
            Code::Refused(refusal) => refusal,
            Code::NotExported => return Some("export"),
            _ => return None,
        };
        Some(match refusal {
            Refusal::Confirmation => "confirmation",
            Refusal::PageExists => "page-exists",
            Refusal::ReadOnly => "read-only",
            Refusal::RenamesPage => "renames-page",
            Refusal::BrokenRef => "broken-ref",
            Refusal::RevisionRequired => "revision-required",
            Refusal::DoesNotReadBack => "does-not-round-trip",
            Refusal::WouldBeOfPage => "page-properties",
            Refusal::CannotBeDone => "cannot-be-done",
            Refusal::Git => "git",
            Refusal::NotBuilt => "not-built",
        })
    }

    pub(crate) fn as_text(&self) -> String {
        let reason = self.reason().map(|reason| format!(":{reason}")).unwrap_or_default();
        let candidates: String = self.candidates.iter().map(|page| format!("  {page}\n")).collect();
        format!("tine: {}{reason}: {}\n{candidates}", self.word(), self.message)
    }

    pub(crate) fn as_data(&self) -> String {
        report::line(&self.said())
    }

    /// `{"error":…}`, the fields scripts depend on.
    pub(crate) fn said(&self) -> impl Serialize {
        #[derive(Serialize)]
        struct Said<'a> {
            error: Error<'a>,
        }
        #[derive(Serialize)]
        struct Error<'a> {
            code: &'a str,
            message: &'a str,
            detail: Detail<'a>,
        }
        #[derive(Serialize)]
        struct Detail<'a> {
            #[serde(skip_serializing_if = "Option::is_none")]
            reason: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            handle: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            rev: Option<&'a str>,
            #[serde(skip_serializing_if = "<[String]>::is_empty")]
            candidates: &'a [String],
            #[serde(skip_serializing_if = "<[String]>::is_empty")]
            broken_refs: &'a [String],
            /// `false`: nothing was changed; `null`: nobody knows.
            admitted: Option<bool>,
        }
        let detail = Detail {
            reason: self.reason(),
            handle: self.handle.as_deref(),
            rev: self.rev.as_deref(),
            candidates: &self.candidates,
            broken_refs: &self.broken_refs,
            admitted: (self.code != Code::Uncertain).then_some(false),
        };
        Said { error: Error { code: self.word(), message: &self.message, detail } }
    }
}

pub(crate) fn say<T: Serialize>(to: &mut impl Write, message: &T) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    to.write_all(&line)
}

/// `None`: the other side has gone, or its last line is not whole.
pub(crate) fn hear<T: DeserializeOwned>(from: &mut impl BufRead) -> io::Result<Option<T>> {
    let mut line = String::new();
    from.read_line(&mut line)?;
    if !line.ends_with('\n') {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(&line)?))
}

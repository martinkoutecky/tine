//! Print and PDF in `doors`: a page of one snapshot is made ready for the paper, or it is said why not; the file that the web view
//! has written goes to its place whole, by `outside::save_as`.
use crate::answers::To;
use crate::device::Arrows;
use crate::files;
use crate::windows::{ToWindow, Windows};
use authority::{PageId, Sender};
use facts::{Found, Liking, PrintLabels, PrintPage, PrintState, Question, Whole};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{MutexGuard, PoisonError, mpsc};
use store::outside;
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PrintSize {
    Small,
    Normal,
    Large,
    Huge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PrintMargins {
    Narrow,
    Normal,
    Wide,
}

impl PrintMargins {
    pub fn mm(self) -> f64 {
        match self {
            Self::Narrow => 10.0,
            Self::Normal => 18.0,
            Self::Wide => 28.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PrintTarget {
    Printer,
    Pdf,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PrintRequest {
    #[ts(as = "page::PageName")]
    pub name: String,
    pub page: Option<PageId>,
    pub target: PrintTarget,
    pub expand_folded: bool,
    pub comments: bool,
    pub size: PrintSize,
    pub margins: PrintMargins,
    pub labels: PrintLabels,
    pub sides: PrintSides,
    pub save_label: String,
    pub cancel_label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PrintStart {
    Started { ticket: u32 },
    Cancelled,
    Refused(PrintRefusal),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PrintRefusal {
    StillReading,
    Absent,
    Empty,
    Unreadable(String),
    Unsaved(String),
    TooLarge,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PrintOutcome {
    Printed,
    Saved,
    Cancelled,
    /// The system's window in which he was asked has gone, and the system doesn't say what he chose.
    NotTold,
    /// The PDF is made, but may not or can't be written where he said.
    NotThere,
    Failed(String),
}

/// On which sides things stand in the window that asks (chapter 18).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PrintSides {
    pub is_mirrored: bool,
    pub outline_from_right: bool,
}

#[derive(Clone, Debug, Serialize, TS)]
pub struct PrintPayload {
    pub title: String,
    pub html: String,
    pub size: PrintSize,
    pub margins: PrintMargins,
    pub target: PrintTarget,
    pub sides: PrintSides,
    pub pictures: BTreeMap<String, Option<String>>,
}

pub struct PreparedPrint {
    pub ticket: u32,
    pub title: String,
    pub target: PrintTarget,
    pub margins: PrintMargins,
    pub save_label: String,
    pub cancel_label: String,
}

#[derive(Default)]
pub(crate) struct PendingPrints {
    jobs: HashMap<u32, PrintJob>,
}

struct PrintJob {
    window: String,
    payload: PrintPayload,
    destination: Option<PathBuf>,
    temp_pdf: Option<PathBuf>,
}

/// The file in between goes with its job, however that has ended.
impl Drop for PrintJob {
    fn drop(&mut self) {
        if let Some(file) = &self.temp_pdf {
            let _ = outside::remove_printed(file);
        }
    }
}

struct AskGuard<'a> {
    questions: &'a crate::answers::Questions,
    sender: Sender,
    number: u64,
}

impl Drop for AskGuard<'_> {
    fn drop(&mut self) {
        self.questions.no_more(self.sender, self.number);
    }
}

impl Windows {
    fn prints(&self) -> MutexGuard<'_, PendingPrints> {
        self.prints.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Prepares one frozen snapshot for printing/PDF on a worker thread. Refuses cleanly when the graph is still
    /// reading, the page is absent/empty/unreadable/too large, or any participating page has unsaved changes.
    pub fn prepare_print(&self, window_name: &str, req: PrintRequest) -> Result<PreparedPrint, PrintRefusal> {
        let snap = self.graph.snapshot();
        if snap.reading {
            return Err(PrintRefusal::StillReading);
        }
        let target_id = match req.page {
            Some(id) if snap.pages.get(id).is_some() => id,
            Some(_) => return Err(PrintRefusal::Absent),
            None => match snap.directory.page_named(&req.name) {
                page::Answer::Is(Some(id)) if snap.pages.get(id).is_some() => id,
                page::Answer::Is(_) => return Err(PrintRefusal::Absent),
                page::Answer::NotYet => return Err(PrintRefusal::StillReading),
            },
        };
        if snap.not_read.iter().any(|(p, _)| *p == target_id) {
            let name = snap.directory.name_of(target_id).unwrap_or(&req.name).to_owned();
            return Err(PrintRefusal::Unreadable(name));
        }
        let sender = self.window_sender(window_name).ok_or_else(|| PrintRefusal::Failed(String::new()))?;
        let ticket = u32::try_from(self.one_more()).map_err(|e| PrintRefusal::Failed(e.to_string()))?;
        let dev = self.device.with_what_is_wished();
        let question = Question::Print(Box::new(PrintPage {
            name: req.name.clone(),
            page: Some(target_id),
            expand_folded: req.expand_folded,
            comments: req.comments,
            short_names: dev.short_names,
            shows_arrows: dev.arrows == Arrows::Shown,
            document_mode: dev.document_mode,
            labels: req.labels,
        }));

        let ask_num = u64::MAX - u64::from(ticket);
        let (to, come) = mpsc::channel();
        let _guard = AskGuard { questions: &self.questions, sender, number: ask_num };
        self.questions.ask(sender, ask_num, question, Liking::default(), usize::MAX, To::Command(to));

        // it ends also when the window goes: then nobody can answer any more
        let mut got = None;
        while let Ok((_, ans)) = come.recv() {
            let Some(ans) = ans else { return Err(PrintRefusal::Failed(String::new())) };
            let whole = ans.whole;
            got = Some(ans);
            if whole != facts::Whole::StillLooking {
                break;
            }
        }
        drop(_guard);
        let answer = got.ok_or_else(|| PrintRefusal::Failed(String::new()))?;
        if answer.whole == Whole::StillReading {
            return Err(PrintRefusal::StillReading);
        }
        let Found::Printed(printable) = answer.rows else {
            return Err(PrintRefusal::Failed(String::new()));
        };
        let html = match printable.state {
            PrintState::Absent => return Err(PrintRefusal::Absent),
            PrintState::Empty => return Err(PrintRefusal::Empty),
            PrintState::TooLarge => return Err(PrintRefusal::TooLarge),
            PrintState::Ready { html } => html,
        };
        if let Some(nr) = answer.not_read.iter().find(|nr| printable.pages.contains(&nr.page)) {
            return Err(PrintRefusal::Unreadable(nr.name.clone()));
        }
        self.can_be_saved(&printable.pages)?;

        let pictures: BTreeMap<String, Option<String>> = printable
            .pictures
            .into_iter()
            .map(|file| {
                let ver = files::version(&self.graph, &file);
                (file, ver)
            })
            .collect();
        let title = printable.title;
        let payload = PrintPayload {
            title: title.clone(),
            html,
            size: req.size,
            margins: req.margins,
            target: req.target,
            sides: req.sides,
            pictures,
        };
        self.prints()
            .jobs
            .insert(ticket, PrintJob { window: window_name.to_owned(), payload, destination: None, temp_pdf: None });
        Ok(PreparedPrint {
            ticket,
            title,
            target: req.target,
            margins: req.margins,
            save_label: req.save_label,
            cancel_label: req.cancel_label,
        })
    }

    /// The paper holds what is on the page, whether or not it is in the file yet. Refused if it can't get there (chapter 15).
    fn can_be_saved(&self, pages: &[PageId]) -> Result<(), PrintRefusal> {
        let owed = self.graph.standing().owed;
        match owed.into_iter().find(|o| !o.why.is_empty() && pages.contains(&o.page)) {
            Some(owed) => Err(PrintRefusal::Unsaved(owed.name)),
            None => Ok(()),
        }
    }

    /// Records the user-chosen destination PDF path and allocates a private temp path in `socket_folder`.
    pub fn set_print_destination(&self, ticket: u32, dest: PathBuf) -> Result<PathBuf, PrintRefusal> {
        let folder = outside::socket_folder(crate::places::OURS, &self.drawers)
            .map_err(|e| PrintRefusal::Failed(e.to_string()))?;
        let tmp = folder.join(format!("print-{}-{}.pdf", std::process::id(), outside::new_id()));
        let mut prints = self.prints();
        let Some(job) = prints.jobs.get_mut(&ticket) else {
            return Err(PrintRefusal::Failed(String::new()));
        };
        job.destination = Some(dest);
        job.temp_pdf = Some(tmp.clone());
        Ok(tmp)
    }

    pub fn cancel_print(&self, ticket: u32) {
        self.prints().jobs.remove(&ticket);
    }

    pub fn print_payload(&self, ticket: u32) -> Option<PrintPayload> {
        self.prints().jobs.get(&ticket).map(|j| j.payload.clone())
    }

    /// No other graph has one with the same number.
    pub fn has_print(&self, ticket: u32) -> bool {
        self.prints().jobs.contains_key(&ticket)
    }

    /// Whose window asked for it, and into which file it goes for now, if into one.
    pub fn print_job(&self, ticket: u32) -> Option<(String, PrintMargins, Option<PathBuf>)> {
        self.prints().jobs.get(&ticket).map(|job| (job.window.clone(), job.payload.margins, job.temp_pdf.clone()))
    }

    /// What the web view has written goes to where he said, and his window hears of it.
    pub fn commit_pdf(&self, ticket: u32) {
        let Some(mut job) = self.prints().jobs.remove(&ticket) else { return };
        let (tmp, dest) = match (job.temp_pdf.clone(), job.destination.take()) {
            (Some(tmp), Some(dest)) => (tmp, dest),
            _ => return self.notify_print(&job.window, ticket, PrintOutcome::Failed(String::new())),
        };
        let outcome = match read_temp(&tmp) {
            Ok(raw) if raw.starts_with(b"%PDF-") => match outside::save_as(&self.drawers, &dest, &raw[..]) {
                Ok(()) => PrintOutcome::Saved,
                Err(_) => PrintOutcome::NotThere,
            },
            Ok(_) => PrintOutcome::Failed(String::new()),
            Err(e) => PrintOutcome::Failed(e.to_string()),
        };
        self.notify_print(&job.window, ticket, outcome);
    }

    /// Finishes a print job once, and notifies the originating window.
    pub fn finish_print(&self, ticket: u32, outcome: PrintOutcome) {
        let Some(job) = self.prints().jobs.remove(&ticket) else { return };
        self.notify_print(&job.window, ticket, outcome);
    }

    fn notify_print(&self, window_name: &str, ticket: u32, outcome: PrintOutcome) {
        self.send_to_window(window_name, ToWindow::Printed { ticket, outcome });
    }
}

fn read_temp(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut reader = outside::file(path)?;
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    Ok(bytes)
}

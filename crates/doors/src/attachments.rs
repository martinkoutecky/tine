//! An attachments folder outside the graph, to which its `assets` leads (chapter 03): the user is asked once, for this folder. What
//! he has said stays on this device, in the graph's drawer: whoever changes the graph can't agree for him. After a no each picture
//! that is not shown and each file that is not added leads to the question again.
use crate::ToWindow;
use authority::Running;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread;
use store::outside;
use ts_rs::TS;

/// Where it lies in the drawer.
const FILE: &str = "attachments";
/// The folder that he doesn't want here.
const NOT_HERE: &str = "attachments-not-here";

/// The folder outside that he has not allowed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct Outside {
    pub folder: String,
    /// `false`: he has said no, and is not asked by himself.
    pub asks: bool,
}

pub(crate) struct Attachments {
    graph: PathBuf,
    running: Running,
}

impl Attachments {
    pub(crate) fn of(graph: PathBuf, running: Running) -> Arc<Self> {
        let attachments = Arc::new(Attachments { graph, running });
        if let Some(approved) = attachments.remembered(FILE) {
            attachments.running.approves(approved); // if the graph leads elsewhere by now, the store refuses
        }
        attachments
    }

    fn remembered(&self, file: &str) -> Option<PathBuf> {
        serde_json::from_slice(&self.running.own().remembered(file)?).ok()
    }

    /// Asks this window, if there is something to ask; `again`: also if he has said no. By a thread of its own, as that drive may
    /// be slow.
    pub(crate) fn ask(self: &Arc<Self>, to_window: Sender<ToWindow>, again: bool) {
        let this = self.clone();
        thread::spawn(move || {
            if let Some(folder) = this.not_approved() {
                let asks = again || this.remembered(NOT_HERE).as_ref() != Some(&folder);
                let _ =
                    to_window.send(ToWindow::Attachments(Some(Outside { folder: folder.display().to_string(), asks })));
            }
        });
    }

    pub(crate) fn not_approved(&self) -> Option<PathBuf> {
        let there = outside::attachments(&self.graph).ok()??;
        (self.remembered(FILE).as_ref() != Some(&there)).then_some(there)
    }

    /// The user has seen this folder and agrees. `false`: the graph leads elsewhere by now.
    pub(crate) fn approve(&self, shown: &str) -> bool {
        let Some(folder) = self.answered(shown, FILE) else { return false };
        self.running.approves(folder);
        true
    }

    /// He doesn't want this folder here. `false`: as above.
    pub(crate) fn refuse(&self, shown: &str) -> bool {
        self.answered(shown, NOT_HERE).is_some()
    }

    fn answered(&self, shown: &str, file: &str) -> Option<PathBuf> {
        let folder = self.not_approved().filter(|folder| folder.display().to_string() == shown)?;
        if let Ok(bytes) = serde_json::to_vec(&folder) {
            let _ = self.running.own().remember(file, &bytes); // else he is asked once more at the next start
        }
        Some(folder)
    }
}

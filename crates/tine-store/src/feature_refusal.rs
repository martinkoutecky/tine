//! Typed refusals for feature page writes.
//! Refusal scenarios are in `docs/storage-contract.md` I-8.

use std::io;
use tine_names::PageId;

#[path = "store/host_write_messages.gen.rs"]
mod messages;

/// Keep the feature refusal's type for callers that know more about the page.
#[derive(Debug)]
pub enum FeatureRefusal {
    /// Retry inner host plan after a concurrent page change.
    Replan,
    /// Restart outer discovery after a scope mismatch.
    Rediscover,
    /// Host busy with another operation.
    Busy(Option<&'static str>),
    /// Preflight planning was blocked by a busy writer.
    PlanningBusy(String),
    /// Participant holds unsaved input.
    Unsaved {
        /// The page ID of the refused participant.
        participant: PageId,
        /// The held page's current spelling for display.
        spelling: PageId,
    },
    /// Rename refused due to unsaved input on a named page.
    RenameUnsaved(String),
    /// Durable draft record could not be written.
    DraftFailed(&'static str),
}

impl std::fmt::Display for FeatureRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Replan | Self::Rediscover => f.write_str("concurrent graph write"),
            Self::Busy(operation) => messages::busy(f, *operation),
            Self::PlanningBusy(message) => f.write_str(message),
            Self::Unsaved { spelling, .. } => messages::unsaved(f, spelling.as_str(), false),
            Self::RenameUnsaved(page) => messages::unsaved(f, page, true),
            Self::DraftFailed(what) => write!(
                f,
                "{} could not be recorded; nothing changed.",
                capitalized(what)
            ),
        }
    }
}
impl std::error::Error for FeatureRefusal {}

impl FeatureRefusal {
    /// The host is busy. Supply the operation's name when the caller knows it.
    pub fn busy(operation: Option<&'static str>) -> io::Error {
        io::Error::new(io::ErrorKind::WouldBlock, FeatureRefusal::Busy(operation))
    }

    /// An unsaved-input diagnostic for the CLI. A graph-wide flush may have
    /// no page label. Formats the supplied label without reading the graph.
    pub fn unsaved_in_app(page: Option<&str>) -> String {
        std::fmt::from_fn(|f| messages::unsaved_in_app(f, page)).to_string()
    }

    /// Unsaved input refused a rename; keep the chosen page label for the window.
    pub fn rename_unsaved(name: String) -> io::Error {
        io::Error::new(
            io::ErrorKind::WouldBlock,
            FeatureRefusal::RenameUnsaved(name),
        )
    }

    /// Downcast an I/O error to a typed [`FeatureRefusal`], if it carries one.
    pub fn of(error: &io::Error) -> Option<&FeatureRefusal> {
        error.get_ref()?.downcast_ref()
    }

    /// The operation was refused because its draft could not be recorded.
    pub fn draft_failed(error: &io::Error) -> bool {
        matches!(Self::of(error), Some(FeatureRefusal::DraftFailed(_)))
    }

    /// The feature operation's own page ID for the refused participant.
    pub fn unsaved_page(error: &io::Error) -> Option<&PageId> {
        match Self::of(error) {
            Some(FeatureRefusal::Unsaved { participant, .. }) => Some(participant),
            _ => None,
        }
    }

    /// Contextualize a rename's host refusal: reword the busy answer, and fetch
    /// the page label only when the host reports unsaved input. All other errors
    /// pass through.
    pub fn rename_refusal(error: io::Error, unsaved: impl FnOnce(&str) -> io::Error) -> io::Error {
        match Self::of(&error) {
            Some(FeatureRefusal::Busy(_) | FeatureRefusal::PlanningBusy(_)) => {
                Self::busy(Some("rename"))
            }
            Some(FeatureRefusal::Unsaved { spelling, .. }) => unsaved(spelling.as_str()),
            _ => error,
        }
    }
}

/// Capitalize the first Unicode scalar of a refusal subject.
pub fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

use crate::Why;
use serde::Serialize;

/// Why a command did not admit its request. Nothing was sent: the window
/// keeps its text and shows the reason (§3.2, B′).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "reason", rename_all = "kebab-case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum PageRefusal {
    /// Not a page path, unsafe nesting, or a virtual Guide page.
    InvalidTarget {
        /// What was refused.
        message: String,
    },
    /// The file cannot be rewritten safely (an Org file that does not
    /// round-trip, unresolved VCS markers, a read-only file).
    ReadOnly {
        /// Why.
        message: String,
    },
    /// Another file already claims the page's name (`.md` ↔ `.org`).
    Twin {
        /// The claiming file.
        existing: String,
    },
    /// Several files hold the journal day; the user must pick one.
    DayFiles {
        /// The files, the day's page first.
        files: Vec<String>,
    },
    /// The page's bytes are not decodable.
    Undecodable,
    /// An unreadable file owns the name.
    UnreadableOwner {
        /// The owning file.
        file: String,
    },
    /// A content firewall or read failed (the GH #163 page-header check,
    /// parse validation, an I/O error).
    Failed {
        /// What failed.
        message: String,
    },
    /// The host did not admit the request: admission closed (a switch), a
    /// stale session, an id out of order, or a stopped host.
    NotAdmitted,
}

impl From<Why> for PageRefusal {
    fn from(why: Why) -> Self {
        use crate::Refusal as R;
        match why {
            Why::Refused(R::ReadOnly(message)) => Self::ReadOnly { message },
            Why::Refused(R::Twin { existing }) => Self::Twin {
                existing: existing.as_str().into(),
            },
            Why::Refused(R::Undecodable) => Self::Undecodable,
            Why::Refused(R::UnreadableOwner { file }) => Self::UnreadableOwner {
                file: file.as_str().into(),
            },
            Why::Refused(R::InvalidTarget(message)) => Self::InvalidTarget { message },
            Why::Refused(other) => Self::InvalidTarget {
                message: format!("{other:?}"),
            },
            Why::Failed(error) => Self::Failed {
                message: error.to_string(),
            },
            Why::Conflict { file, .. } => Self::Failed {
                message: format!("{} changed on disk", file.as_str()),
            },
        }
    }
}

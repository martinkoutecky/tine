//! One typed window boundary for rename and file-merge refusals. Other I/O
//! failures retain their existing wire strings, including rollback failures.
use tine_ops::pages;
use tine_pagehost::host_write::HostRefusal;

/// Every reason a rename or merge gives the window: the one list its messages
/// are checked against (`renameRefusalMessage`).
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(untagged)]
pub(crate) enum RenameRefusal {
    Rename(pages::RenameBlocked),
    Rewrite(pages::RewriteBlocked),
    Host(HostRefusal),
}

#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub(crate) enum RewriteError {
    Message(String),
    Refused { refused: RenameRefusal },
}

impl From<String> for RewriteError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}
impl From<&str> for RewriteError {
    fn from(message: &str) -> Self {
        Self::Message(message.into())
    }
}
impl std::fmt::Display for RewriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Message(message) => f.write_str(message),
            Self::Refused { refused } => write!(f, "{}", serde_json::json!(refused)),
        }
    }
}

impl RewriteError {
    pub(crate) fn of(error: std::io::Error) -> Self {
        let refused = (pages::RenameBlocked::of(&error).cloned())
            .map(RenameRefusal::Rename)
            .or_else(|| (pages::RewriteBlocked::of(&error).cloned()).map(RenameRefusal::Rewrite))
            .or_else(|| HostRefusal::of(&error).map(RenameRefusal::Host));
        match refused {
            Some(refused) => Self::Refused { refused },
            None => Self::Message(error.to_string()),
        }
    }
}

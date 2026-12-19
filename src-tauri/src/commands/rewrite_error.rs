//! One typed window boundary for rename and file-merge refusals. Other I/O
//! failures retain their existing wire strings, including rollback failures.
use tine_ops::pages;

#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub(crate) enum RewriteError {
    Message(String),
    Refused { refused: serde_json::Value },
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
            Self::Refused { refused } => write!(f, "{refused}"),
        }
    }
}

impl RewriteError {
    pub(crate) fn of(error: std::io::Error) -> Self {
        let refused = if let Some(blocked) = pages::RenameBlocked::of(&error) {
            Some(serde_json::json!(blocked))
        } else if let Some(blocked) = pages::RewriteBlocked::of(&error) {
            Some(serde_json::json!(blocked))
        } else {
            tine_pagehost::host_write::rewrite_refusal(&error)
        };
        match refused {
            Some(refused) => Self::Refused { refused },
            None => Self::Message(error.to_string()),
        }
    }
}

use std::io;

/// I/O error with a stable kind for handling and a message for display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IoError {
    /// Platform-independent I/O error category.
    pub kind: io::ErrorKind,
    /// Human-readable cause.
    pub message: String,
}

impl From<io::Error> for IoError {
    fn from(error: io::Error) -> Self {
        Self {
            kind: error.kind(),
            message: error.to_string(),
        }
    }
}

impl IoError {
    /// Platform-independent error category for caller dispatch.
    pub fn kind(&self) -> io::ErrorKind {
        self.kind
    }
}

impl std::fmt::Display for IoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for IoError {}

impl From<IoError> for io::Error {
    fn from(error: IoError) -> Self {
        Self::new(error.kind, error.message)
    }
}

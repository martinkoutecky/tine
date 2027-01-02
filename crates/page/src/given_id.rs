//! The `id::` of a block, by which references find it (P6).
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Letter case and the blanks around it make no other id.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(from = "String")]
#[ts(type = "{ readonly \"the id of a block\": never }")]
pub struct GivenId(String);

impl GivenId {
    pub fn of(said: &str) -> Self {
        GivenId(said.trim().to_lowercase())
    }

    /// One that the programs give: eight, four, four, four and twelve hexadecimal digits. Files may have others.
    pub fn is_usual(&self) -> bool {
        let parts: Vec<_> = self.0.split('-').collect();
        parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12])
            && parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_hexdigit()))
    }

    pub fn as_written(&self) -> &str {
        &self.0
    }

    /// How one refers to the block, or shows it whole in another place.
    pub fn reference(&self, whole: bool) -> String {
        if whole { format!("{{{{embed (({}))}}}}", self.0) } else { format!("(({}))", self.0) }
    }
}

impl std::fmt::Display for GivenId {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<String> for GivenId {
    fn from(said: String) -> Self {
        GivenId::of(&said)
    }
}

impl From<&str> for GivenId {
    fn from(said: &str) -> Self {
        GivenId::of(said)
    }
}

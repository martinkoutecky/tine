//! Here syntax is at home. Edits are not applied here.
use rules::apply as put; //~ only
use rules::*; //~ only
use rules::{Pages, each};

pub fn is_link(text: &str) -> bool {
    text.starts_with("[[") || text.contains("::")
}

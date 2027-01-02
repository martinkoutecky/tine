//! Tine as it is, without a screen: `authority` over `store` in a simulated world (`sim-world`), and before it windows
//! over `near`, whose messages come late, and whose wishes are sometimes lost. Hands type words, no two alike, and move,
//! join, erase and delete what they see.
//!
//! What must hold afterwards (`Case::run`): every window shows what a new one would show; the files say what the pages
//! say; every word that was safe once is on a page, in the trash or among the kept texts, unless somebody who saw it
//! took it away; and no word is torn.
//!
//! `TIMES=20` makes twenty times as many runs; `AGAIN="[0, 3, ...]"`, with the numbers of a run that failed by chance and
//! the name of its test, makes that one alone.

mod case;
mod command;
mod plugin;
mod tine;
mod window;
mod words;

pub use case::{Case, NOTHING, USUAL};
pub use window::Deed;
pub use words::{Words, words_of};

pub const GRAPH: &str = "/graph";
pub const DRAWERS: &str = "/home/drawers";
/// The two pages all of it is about.
pub const PAGES: [&str; 2] = ["a", "b"];

pub fn file_of(page: &str) -> String {
    format!("{GRAPH}/pages/{page}.md")
}

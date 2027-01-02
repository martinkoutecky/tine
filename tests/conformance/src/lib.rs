//! Checks the example files of `fixtures/` against a finished Tine, from outside.
//!
//! `cli` drives a `tine` program. `abilities` compares what one small trait (`abilities::Subject`) answers,
//! for what no command reaches.

pub mod abilities;
pub mod cli;
pub mod dates;
pub mod fixtures;
pub mod report;
pub mod system;

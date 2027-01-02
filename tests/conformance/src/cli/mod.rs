//! Everything that is checked by running `tine`.

mod cases;
mod commands;
mod examples;
mod harness;
mod queries;
mod roundtrip;
mod writes;

use std::path::Path;

use crate::report::Report;
pub use harness::Tine;

/// Runs all command line checks against the program at `tine`.
pub fn run(tine: &Path, report: &mut Report) {
    let tine = Tine::new(tine);
    cases::run(&tine, report);
    commands::run(&tine, report);
    writes::run(&tine, report);
    examples::run(&tine, report);
    queries::run(&tine, report);
    roundtrip::run(&tine, report);
}

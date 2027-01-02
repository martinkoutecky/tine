//! `TINE_BIN=/path/to/tine-next cargo test --test cli [-- NAME-PART...]`

use conformance::report::Report;
use std::path::Path;

/// What the cases with these beginnings need.
const NOT_BUILT: &[(&str, &str)] = &[("cli/export/live", "export live")];

fn main() {
    let only: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let Some(tine) = std::env::var_os("TINE_BIN").filter(|v| !v.is_empty()) else {
        println!("SKIPPED, not passed: no program to check. Set TINE_BIN to a `tine` binary.");
        std::process::exit(2);
    };
    // each case has a graph and a home of its own, so they run side by side; it is mostly waiting for the drive
    let threads = std::env::var("THREADS").ok().and_then(|n| n.parse().ok()).unwrap_or(12);
    let share = &|n| {
        let mut report = Report {
            only: only.clone(),
            verbose: true,
            not_built: NOT_BUILT,
            share: Some((n, threads)),
            ..Default::default()
        };
        conformance::cli::run(Path::new(&tine), &mut report);
        report
    };
    let report = std::thread::scope(|scope| {
        let all: Vec<_> = (0..threads).map(|n| scope.spawn(move || share(n))).collect();
        let done = all.into_iter().map(|one| one.join().expect("a case has broken down the checks"));
        done.reduce(Report::and).expect("there is one thread at least")
    });
    report.finish("command line");
    // what is skipped was named; it does not make this red
    std::process::exit(i32::from(!report.failed.is_empty() || report.passed.is_empty()));
}

//! cargo test -p conformance --test abilities [-- NAME-PART...]

mod connected;
#[allow(dead_code)]
#[rustfmt::skip]
#[path = "../../../crates/facts/tests/facts/small.rs"]
mod small;

use conformance::abilities::Subject;
use conformance::report::{indent, Report};
use std::process::ExitCode;

// subagent-tasks/21-rows.tsv. Only an unanswered question can wait.
const WAITING: &[(&str, &str)] = &[
    ("names/pdf/", "71 PDF notes page"),
    ("graphs/highlights", "71 read and recolour highlights"),
    ("export/copied-cells/", "61 spreadsheet clipboard"),
    ("export/capture/3-phone share", "109 phone share"),
    ("export/set-aside/conflicted copy/", "76 conflict copies"),
    ("export/gitignore/", "83 automatic Git history"),
    ("export/commit-message/", "83 automatic Git history"),
];

fn main() -> ExitCode {
    if std::env::args().nth(4).as_deref() == Some("--conformance-window") {
        return connected::in_window();
    }
    let only: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let mut report = Report { only, ..Default::default() };
    conformance::abilities::run(&mut connected::Program, &mut report);
    for (format, bullet) in [("md", "-"), ("org", "*")] {
        report.case(format!("round-trip/unchanged/numbered-words.{format}"), || {
            let before: String =
                (0..sim_signs::SAMPLES.len()).map(|n| format!("{bullet} word{}\n", sim_signs::word(n))).collect();
            let after = connected::Program.open_and_save(format, before.as_bytes()).ok_or("open_and_save")?;
            conformance::report::same("bytes", before.as_bytes(), after.as_slice())
        });
    }
    for (name, why) in &mut report.skipped {
        let (_, row) = WAITING
            .iter()
            .find(|(prefix, _)| name.starts_with(prefix))
            .unwrap_or_else(|| panic!("unexpected skip {name}: {why}"));
        *why = format!("waiting for row {row}");
    }
    for (name, why) in &report.failed {
        println!("FAIL {name}\n{}", indent(why));
    }
    report.finish("abilities");
    if report.failed.is_empty() && report.passed.is_empty() {
        return ExitCode::from(2);
    }
    ExitCode::from(u8::from(!report.failed.is_empty()))
}

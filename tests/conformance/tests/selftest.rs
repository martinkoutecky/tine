//! Proves the runners on stand-ins: right answers pass, each wrong one is reported, what cannot be asked is skipped.

use std::collections::BTreeMap;
use std::path::Path;

use conformance::abilities::{self, Calc, Formula, NothingConnected, Subject};
use conformance::report::Report;

fn cli(only: &str) -> Report {
    let mut report = Report { only: vec![only.into()], ..Default::default() };
    conformance::cli::run(Path::new(env!("CARGO_BIN_EXE_fake-tine")), &mut report);
    report
}

/// Each wrong answer is reported, for its own reason; each right one passes.
#[test]
fn command_line_runner() {
    let report = cli("cli/cases/");
    let failed: BTreeMap<&str, &str> = report.failed.iter().map(|(n, w)| (n.as_str(), w.as_str())).collect();
    let mut passed: Vec<&str> = report.passed.iter().map(|n| n.trim_start_matches("cli/cases/")).collect();
    passed.sort();
    assert_eq!(passed, ["add-without-author", "block-reference", "read-page", "refs-page", "unknown-command"]);
    for (case, reason) in [
        ("read-page-other-capitals", "standard output should begin"),
        ("block-embed", "file pages/Proof.md"),
        ("add-to-page", "file pages/Proof.md"),
        ("add-to-journal", "pages/Stray.md appeared"),
        ("read-missing-page", "wanted exit 3"),
        ("read-page-json", "the JSON does not hold"),
        ("pages", "\"Shed/Tools\" is not listed"),
        // Not known to the fake at all.
        ("add-under", "wanted exit 0"),
    ] {
        let why = failed.get(format!("cli/cases/{case}").as_str()).unwrap_or_else(|| panic!("{case} was not reported"));
        assert!(why.contains(reason), "{case}: wanted {reason:?} in:\n{why}");
    }
    assert!(report.skipped.is_empty());
    assert_eq!(report.finish("cases"), 1);
}

/// A check that a program doing nothing would pass checks nothing. These few may: they ask only that a command
/// ends well (`doctor-clean` is so in `cases.json`) or that no file changes.
#[test]
#[cfg_attr(windows, ignore = "no script is a program there")]
fn a_program_that_does_nothing_passes_next_to_nothing() {
    std::env::set_var("CONFORMANCE_TIMEOUT", "20");
    let dir = std::env::temp_dir().join(format!("tine-conf-silent-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("tine");
    std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
    conformance::system::set_mode(&script, 0o755).unwrap();
    let mut report = Report::default();
    conformance::cli::run(&script, &mut report);
    std::fs::remove_dir_all(dir).unwrap();
    let allowed = |n: &str| {
        ["cli/status/nothing-runs", "cli/cases/doctor-clean"].contains(&n) || n.starts_with("cli/round-trip/unchanged/")
    };
    let odd: Vec<&String> = report.passed.iter().filter(|n| !allowed(n)).collect();
    assert!(odd.is_empty(), "passed by doing nothing: {odd:#?}");
    assert!(report.failed.len() > 200);
}

#[test]
fn nothing_connected_passes_nothing() {
    let mut report = Report::default();
    abilities::run(&mut NothingConnected, &mut report);
    assert!(report.passed.is_empty() && report.failed.is_empty(), "{:?} {:?}", report.passed, report.failed);
    assert!(report.skipped.len() > 300);
    assert_eq!(report.finish("abilities"), 2);
}

/// Answers by rules that are right for some rows of each file and wrong for the others.
struct Naive;

impl Subject for Naive {
    fn file_stem(&mut self, name: &str, _legacy: bool) -> Option<String> {
        Some(name.into())
    }
    fn journal_title(&mut self, _format: &str, day: &str) -> Option<String> {
        Some(format!("{}th Jan 2026", day[8..].trim_start_matches('0')))
    }
    fn query(&mut self, _: &Path, _: &str, _: Option<&str>, _: &str) -> Option<abilities::queries::Answer> {
        Some(Default::default())
    }
    fn formula(&mut self, _: &str, _: &BTreeMap<String, String>, _: &abilities::Row, _: &str) -> Option<Formula> {
        Some(Formula::Number(14.0))
    }
    fn calculate(&mut self, lines: &[String]) -> Option<Vec<Option<Calc>>> {
        Some(lines.iter().map(|_| Some(Calc::Value("8".into()))).collect())
    }
    fn copy_reference(&mut self, id: &str, _embed: bool) -> Option<String> {
        Some(format!("(({id}))"))
    }
    fn copy_cells(&mut self, cells: &[Vec<String>]) -> Option<(String, String)> {
        let flat = |c: &String| c.replace(['\n', '\t'], " ");
        let text: Vec<String> = cells.iter().map(|r| r.iter().map(flat).collect::<Vec<_>>().join("\t")).collect();
        let row = |r: &Vec<String>| r.iter().map(|c| format!("<td>{}</td>", flat(c))).collect::<String>();
        // Wrong for the cell that looks like markup: it is not escaped.
        let html =
            format!("<table>{}</table>", cells.iter().map(|r| format!("<tr>{}</tr>", row(r))).collect::<String>());
        Some((text.join("\n"), html))
    }
    fn open_and_save(&mut self, _format: &str, content: &[u8]) -> Option<Vec<u8>> {
        Some(content.to_vec())
    }
    fn edit(&mut self, case: &abilities::roundtrip::Case) -> Option<Vec<u8>> {
        // Right for one edit, the file untouched for all others.
        Some(if case.name == "fold" { case.after.clone() } else { case.before.clone() })
    }
}

#[test]
fn comparisons_tell_right_from_wrong() {
    let mut report = Report::default();
    abilities::run(&mut Naive, &mut report);
    let count = |list: &[String], prefix: &str| list.iter().filter(|n| n.starts_with(prefix)).count();
    let failed: Vec<String> = report.failed.iter().map(|f| f.0.clone()).collect();
    for prefix in [
        "names/name-to-file",
        "dates/ordinal",
        "queries/",
        "formulas/expression",
        "formulas/calculator",
        "export/copy-reference",
        "export/copied-cells",
        "round-trip/",
    ] {
        assert!(count(&report.passed, prefix) > 0, "nothing passed under {prefix}");
        assert!(count(&failed, prefix) > 0, "nothing failed under {prefix}");
    }
    for right in ["dates/ordinal/5", "export/copy-reference/reference", "export/copied-cells/1", "round-trip/fold"] {
        assert!(report.passed.iter().any(|n| n == right), "{right} should pass");
    }
    for wrong in ["dates/ordinal/21", "export/copy-reference/embed", "export/copied-cells/2", "round-trip/unfold"] {
        assert!(failed.iter().any(|n| n == wrong), "{wrong} should be reported");
    }
    // 8 of the 30 days do not end in `th`.
    assert_eq!(count(&failed, "dates/ordinal/"), 7);
}

#[test]
fn the_comparing_of_text_and_of_new_ids() {
    use conformance::abilities::roundtrip::matches_uuid;
    assert!(matches_uuid(b"- a\n  id:: <UUID>\n", b"- a\n  id:: 6a3f0c1e-0041-4c2b-9d5a-7e10b2c40041\n"));
    assert!(!matches_uuid(b"- a\n  id:: <UUID>\n", b"- a\n  id:: not-an-id\n"));
    assert!(!matches_uuid(b"- a\n", b"- a\r\n"));
    assert_eq!(conformance::dates::title(conformance::dates::parse_iso("2028-02-29")), "Feb 29th, 2028");
    assert_eq!(
        conformance::dates::shift("<2026-12-09 Wed> [[Dec 8th, 2026]] 2026_12_10.md", 30),
        "<2027-01-08 Fri> [[Jan 7th, 2027]] 2027_01_09.md"
    );
}

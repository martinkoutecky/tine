//! Print pipeline in `doors`: snapshot prep, refusals, picture versions, and safe atomic commit.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]
use authority::Running;
use doors::{
    Begin, PrintMargins, PrintOutcome, PrintRefusal, PrintRequest, PrintSides, PrintSize, PrintTarget, Show, ToWindow,
    Windows,
};
use facts::PrintLabels;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn labels() -> PrintLabels {
    PrintLabels {
        comment: "Comment".into(),
        resolved: "resolved".into(),
        missing: "gone".into(),
        empty_block: "(empty)".into(),
        cycle: "cycle".into(),
        query_title: "Query".into(),
        query_empty: "empty".into(),
        query_no_results: "No results".into(),
        hours: "{n} h".into(),
        minutes: "{n} min".into(),
        answer: facts::AnswerLabels {
            pages: "Pages".into(),
            blocks: "Blocks".into(),
            count_one: "1 result".into(),
            count_other: "{n} results".into(),
            sampled: "{n} of {of}".into(),
            not_counted: "not counted: {n}".into(),
            too_many: "More queries".into(),
            not_run: "Not run".into(),
            not_run_why: BTreeMap::new(),
            left_out_why: BTreeMap::new(),
            filter_off: "Filter off.".into(),
            digits: "0123456789".into(),
            thousands: ",".into(),
        },
        box_names: BTreeMap::new(),
        fields: BTreeMap::new(),
    }
}

fn req(name: &str) -> PrintRequest {
    PrintRequest {
        name: name.into(),
        page: None,
        target: PrintTarget::Pdf,
        expand_folded: true,
        comments: false,
        size: PrintSize::Normal,
        margins: PrintMargins::Normal,
        labels: labels(),
        sides: PrintSides::default(),
        save_label: "Save as PDF".into(),
        cancel_label: "Cancel".into(),
    }
}

#[test]
fn prepare_refusals_and_atomic_pdf_commit() {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    // on Windows only what lies in the user's own folder is his alone
    let all = if cfg!(windows) { std::env::temp_dir() } else { env!("CARGO_TARGET_TMPDIR").into() };
    let root: PathBuf = all.join(format!("print-{now}"));
    for d in ["graph/pages", "graph/assets", "graph/logseq", "drawers", "out"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    fs::write(root.join("graph/pages/Note.md"), "- Hello ![pic](../assets/pic.png)\n").unwrap();
    fs::write(root.join("graph/pages/Empty.md"), "").unwrap();
    fs::write(root.join("graph/assets/pic.png"), b"\x89PNG\r\n\x1a\n").unwrap();

    let graph = Running::open(&root.join("graph"), &root.join("drawers"), false).unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    while graph.snapshot().reading && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    let windows = Windows::new(graph.clone(), &root.join("graph"), root.join("drawers"));
    let win = windows.planned(Begin::With(Show::Page("Note".into()))).name;
    let (_, come) = windows.opened(&win).unwrap();

    // Absent & Empty refuse cleanly without creating any page.
    assert_eq!(windows.prepare_print(&win, req("NoSuch")).err(), Some(PrintRefusal::Absent));
    assert_eq!(windows.prepare_print(&win, req("Empty")).err(), Some(PrintRefusal::Empty));
    assert!(graph.snapshot().directory.page_named("NoSuch") == page::Answer::Is(None));

    // Ready page resolves picture versions and commits the PDF outside the graph.
    let prep = windows.prepare_print(&win, req("Note")).expect("Note prepares");
    let payload = windows.print_payload(prep.ticket).expect("payload exists");
    assert!(payload.html.contains("Hello"));
    assert!(payload.pictures.get("assets/pic.png").and_then(|v| v.as_ref()).is_some());

    // Destination inside the graph must fail cleanly without touching graph files.
    let inside = root.join("graph/pages/evil.pdf");
    let tmp1 = windows.set_print_destination(prep.ticket, inside.clone()).unwrap();
    fs::write(&tmp1, b"%PDF-1.4 whole").unwrap();
    windows.commit_pdf(prep.ticket);
    assert!(!tmp1.exists(), "what was in between goes");
    assert!(!inside.exists(), "PDF must never be written inside graph");

    // Destination outside the graph succeeds.
    let prep2 = windows.prepare_print(&win, req("Note")).expect("Note prepares again");
    let dest = root.join("out/note.pdf");
    let tmp2 = windows.set_print_destination(prep2.ticket, dest.clone()).unwrap();
    fs::write(&tmp2, b"%PDF-1.4 whole").unwrap();
    windows.commit_pdf(prep2.ticket);
    assert!(!tmp2.exists());
    let saved = fs::read(&dest).expect("pdf committed outside graph");
    assert_eq!(saved, b"%PDF-1.4 whole");

    // Confirm ToWindow::Printed arrived with Saved for prep2.
    let mut got_saved = false;
    while let Ok(msg) = come.recv_timeout(Duration::from_millis(200)) {
        if matches!(msg, ToWindow::Printed { ticket, outcome: PrintOutcome::Saved } if ticket == prep2.ticket) {
            got_saved = true;
            break;
        }
    }
    assert!(got_saved, "originating window should receive ToWindow::Printed Saved");

    graph.close(Duration::from_secs(5));
}

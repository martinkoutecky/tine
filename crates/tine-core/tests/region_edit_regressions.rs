use std::collections::HashMap;
use tine_config::FileNameFormat;
use tine_names::refs;
use tine_text::logbook::{self, LogbookFormat, TimestampParts};

#[test]
fn clock_out_keeps_literal_drawer() {
    let raw = "Task\n```\n:LOGBOOK:\nCLOCK: [2026-09-29 Tue 09:00]\n:END:\n```";
    let now = TimestampParts {
        year: 2026,
        month: 9,
        day: 29,
        weekday: 2,
        hour: 10,
        minute: 0,
        second: 0,
    };
    assert_eq!(
        logbook::apply_marker_transition_at(
            raw,
            LogbookFormat::Markdown,
            Some("doing"),
            Some("todo"),
            true,
            false,
            now
        ),
        raw
    );
    let raw = "Task\n```\nSCHEDULED: <2026-09-29 Tue>\n```";
    let next = logbook::apply_marker_transition_at(
        raw,
        LogbookFormat::Markdown,
        Some("todo"),
        Some("doing"),
        true,
        false,
        now,
    );
    assert!(next.contains("```\nSCHEDULED: <2026-09-29 Tue>\n```"));
}

#[test]
fn published_identity_requires_the_block_format() {
    let raw = "Target\n:PROPERTIES:\n:id: published-id\n:END:";
    assert_eq!(
        tine_text::block_regions::block_id(raw, true).as_deref(),
        Some("published-id")
    );
    // Legacy Markdown drawers also carry identity (Logseq dummy-notes-en.md).
    assert_eq!(
        tine_text::block_regions::block_id(raw, false).as_deref(),
        Some("published-id")
    );
    assert_eq!(
        tine_text::block_regions::block_id("Title\nid:: md", true),
        None
    );
    let literal = "Target\n#+BEGIN_SRC text\n:PROPERTIES:\n:id: literal\n:END:\n#+END_SRC";
    assert_eq!(tine_text::block_regions::block_id(literal, true), None);
}

#[test]
fn clock_out_splices_only_the_accepted_row_with_its_line_endings() {
    let now = TimestampParts {
        year: 2026,
        month: 9,
        day: 30,
        weekday: 3,
        hour: 9,
        minute: 5,
        second: 0,
    };
    for format in [LogbookFormat::Markdown, LogbookFormat::Org] {
        for nl in ["\n", "\r\n"] {
            let raw = format!(
                "Task{nl}:LOGBOOK:{nl}  CLOCK: [2026-09-30 Wed 09:00]  {nl}:END:{nl}tail{nl}"
            );
            let expected = raw.replace(
                "CLOCK: [2026-09-30 Wed 09:00]",
                "CLOCK: [2026-09-30 Wed 09:00]--[2026-09-30 Wed 09:05] =>  00:05",
            );
            let out = logbook::apply_marker_transition_at(
                &raw,
                format,
                Some("doing"),
                Some("todo"),
                true,
                false,
                now,
            );
            assert_eq!(out, expected);
            assert_eq!(
                logbook::clock_summary_seconds(&out, format == LogbookFormat::Org),
                300
            );
            assert!(
                tine_text::block_regions::parse(&out, format == LogbookFormat::Org)
                    .drawers
                    .iter()
                    .any(|d| d.name.eq_ignore_ascii_case("LOGBOOK"))
            );
        }
    }
}

#[test]
fn rename_keeps_org_inline_literals() {
    let raw = "~[[Old]]~ =[[Old]]= [[Old]]";
    let map = HashMap::from([("old".to_string(), "New".to_string())]);
    assert_eq!(
        refs::rename_block_raw(
            raw,
            true,
            &map,
            crate::no_query_format(FileNameFormat::TripleLowbar),
            None,
        ),
        "~[[Old]]~ =[[Old]]= [[New]]"
    );
}

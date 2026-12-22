//! [`unchanged_save`] is what the real save writes for a page loaded and saved
//! with no edit, and its work per call is counted.

use super::*;
use tine_names::PageId;
use tine_text::doc::{page_parse_calls, serialization_calls};

fn pure(rel: &str, text: &str) -> io::Result<String> {
    let path = Path::new(rel);
    let (doc, opts) = parse_page(Format::from_path(path), text, true);
    unchanged_save(path, Some(rel), text, (doc, opts.unwrap_or_default()))
}

#[test]
fn a_childless_properties_only_first_bullet_does_not_survive() {
    let text = "- tags:: [[Old]]\n";
    assert_eq!(pure("pages/R.md", text).unwrap(), "tags:: [[Old]]\n");
    // Its stable spelling, and an ordinary first bullet, come back unchanged.
    for stable in [
        "tags:: [[Old]]\n",
        "- [[Old]]\n",
        "- tags:: [[Old]]\n  - kid\n",
    ] {
        assert_eq!(pure("pages/R.md", stable).unwrap(), stable);
    }
}

#[test]
fn an_org_file_that_does_not_round_trip_is_refused() {
    let refused = pure("pages/A.org", "* a\n*** c\n").unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied);
}

/// Per call, on top of the caller's one parse of the candidate: Markdown
/// renders once and parses the render once (layout retention's own check);
/// Org serializes once (the round-trip firewall's bytes are the save's) and
/// parses once (the save's re-read of what it wrote).
#[test]
fn the_pure_function_parses_and_serializes_once() {
    for (rel, text) in [
        (
            "pages/A.md",
            "title:: A\nalias:: B\n\n- a [[x]]\n  - b\n- c\n",
        ),
        ("pages/A.md", "- a\r\n- b\r\n"),
        ("pages/A.org", "#+title: A\n* a\n** b\n* c\n"),
    ] {
        let path = Path::new(rel);
        let format = Format::from_path(path);
        let start = page_parse_calls();
        let serializations = serialization_calls();
        let work = || {
            (
                page_parse_calls() - start,
                serialization_calls() - serializations,
            )
        };
        // The one parse of the candidate, shared by the P2 reading and P3.
        let (doc, opts) = parse_page(format, text, true);
        let parsed = (doc, opts.unwrap_or_default());
        let names = tine_config::FileNameFormat::TripleLowbar;
        let queries = crate::query_rename_macros();
        let observed = tine_names::cm_check::observe_parsed(&parsed.0, format, names, queries);
        assert_eq!(work(), (1, 0), "{text:?}");
        assert_eq!(
            observed,
            tine_names::cm_check::observe(text, format, names, queries)
        );
        assert_eq!(work(), (2, 0), "{text:?}");
        assert_eq!(unchanged_save(path, Some(rel), text, parsed).unwrap(), text);
        assert_eq!(work(), (3, 1), "{text:?}");
    }
}

#[test]
fn guarded_save_is_the_single_depth_gate_for_md_and_org_dtos() {
    use crate::{PageRefusal, WholeGraph};
    let nested = |format: Format, depth: usize| -> PageDto {
        let mut cur = tine_index::model::BlockDto {
            id: format!("b{}", depth - 1),
            raw: format!("l{}", depth - 1),
            ..Default::default()
        };
        for level in (0..depth - 1).rev() {
            cur = tine_index::model::BlockDto {
                id: format!("b{level}"),
                raw: format!("l{level}"),
                children: vec![cur],
                ..Default::default()
            };
        }
        PageDto {
            name: "Deep".into(),
            kind: PageKind::Page,
            title: "Deep".into(),
            pre_block: None,
            blocks: vec![cur],
            stamp: None,
            rev: None,
            format,
            read_only: false,
            guide: false,
        }
    };
    let base_files = vec![
        ("pages/Exist.md".to_string(), b"- old\n".to_vec()),
        ("pages/Exist.org".to_string(), b"* old\n".to_vec()),
    ];
    for (rel, fmt, existed) in [
        ("pages/New.md", Format::Md, false),
        ("pages/Exist.md", Format::Md, true),
        ("pages/New.org", Format::Org, false),
        ("pages/Exist.org", Format::Org, true),
    ] {
        let (mut ok_wg, _) =
            WholeGraph::from_files(base_files.clone(), Default::default(), true).unwrap();
        assert!(ok_wg
            .submit_page(&PageId::from(rel), &nested(fmt, 128), true)
            .is_ok());

        let (mut bad_wg, _) =
            WholeGraph::from_files(base_files.clone(), Default::default(), true).unwrap();
        let err = bad_wg
            .submit_page(&PageId::from(rel), &nested(fmt, 129), true)
            .unwrap_err();
        assert_eq!(
            err,
            PageRefusal::InvalidTarget {
                message: "page content cannot be parsed safely: outline nesting exceeds 128 levels"
                    .into()
            }
        );
        if existed {
            let expected = if fmt == Format::Md {
                b"- old\n".as_slice()
            } else {
                b"* old\n".as_slice()
            };
            assert_eq!(bad_wg.file_bytes(rel, None).unwrap(), expected);
        } else {
            assert!(bad_wg.file_bytes(rel, None).is_err());
        }
    }
}

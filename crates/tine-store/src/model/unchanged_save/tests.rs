//! [`unchanged_save`] is what the real save writes for a page loaded and saved
//! with no edit, and its work per call is counted.

use super::*;
use crate::test_host_writer::HostWriter;
use crate::transaction::WriteEngine;
use crate::{EditKind, SaveBase, Store};
use tine_names::PageId;
use tine_text::doc::{page_parse_calls, serialization_calls};

/// Inputs of the existing save tests (`tests/save_layout_retention.rs`, the
/// A5, GH #163, lone-CR and Org round-trip tests in `model.rs`), plus the
/// unstable first-bullet referrer the model names.
const MARKDOWN: &[&str] = &[
    "- a\n- \n",
    "title:: Fix\ntags:: a\n\n\t- one\n\t  cont  \n\t  \n\t\t\t- deep\n\t- two\n\t\t- child\n\t- three",
    "title:: Fix\r\ntags:: a\r\n\r\n\t- one\r\n\t  cont  \r\n\t  \r\n\t\t\t- deep\r\n\t- two\r\n\t\t- child\r\n\t- three\r\n",
    "- a\n- b\n\n\n",
    "- a\n-\n\n",
    "x:: y\n\n- a\n\n\n\n",
    "- open\n  ```js\n  code\n",
    "- a\r\n  \r\n  b\r\n   \r\n  c\r\n- d\r\n",
    "- a\r- b\r",
    "title:: solo\n",
    "title:: solo",
    "- editable root\n## first section\n### second section\n- trailing root",
    "# Project\n\t- child one\n\t- child two\n- sibling",
    "-\tx\n- \n-\n-  y\n- z",
    "A:: XX\nB:: XX\nC:: XX\n",
    "- tags:: [[Old]]\n",
];

const ORG: &[&str] = &[
    "* TODO Buy milk\nSCHEDULED: <2026-06-25 Thu>\n* second block\n",
    "#+title: A\n* source\n** child\n",
    "* a\r\n* b\r\n",
    "* a\n*** c\n",
];

fn pure(rel: &str, text: &str) -> io::Result<String> {
    let path = Path::new(rel);
    let (doc, opts) = parse_page(Format::from_path(path), text, true);
    unchanged_save(path, Some(rel), text, (doc, opts.unwrap_or_default()))
}

/// What a real load and save with no edit leaves on disk, `None` if refused.
fn real(rel: &str, text: &str) -> Option<String> {
    let dir = crate::test_support::fresh_dir("tine-unchanged-save-");
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join(rel), text).unwrap();
    let store = Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
    let id = PageId::from(rel);
    // A page the store does not load is not saved either.
    let out = store.page(&id).ok().and_then(|read| {
        HostWriter::start(&store)
            .save(
                tine_store::EditKind::ReplacePage,
                &id,
                tine_store::SaveBase::Existing(read.rev),
                &read.doc,
            )
            .ok()
            .map(|_| fs::read_to_string(dir.join(rel)).unwrap())
    });
    store.close();
    let _ = fs::remove_dir_all(&dir);
    out
}

#[test]
fn the_pure_function_writes_what_the_real_save_writes() {
    let cases = MARKDOWN
        .iter()
        .map(|t| ("pages/A.md", *t))
        .chain(ORG.iter().map(|t| ("pages/A.org", *t)));
    let mut refused = Vec::new();
    for (rel, text) in cases {
        let written = real(rel, text);
        assert_eq!(pure(rel, text).ok(), written, "{text:?}");
        if written.is_none() {
            refused.push(text);
        }
    }
    // Only the Org file that does not round-trip is refused, by both.
    assert_eq!(refused, ["* a\n*** c\n"]);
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

/// How a save refuses, as the real save's `Why` and the pure function's
/// `io::Error` both say it: the family of refusal and its message.
#[derive(Debug, PartialEq)]
enum Refused {
    /// Read-only: VCS conflict markers, an Org file that does not round-trip,
    /// a parser panic.
    ReadOnly(String),
    /// The content cannot be parsed safely: size, nesting.
    Unparseable(String),
    /// The bytes are not UTF-8.
    Undecodable,
}

fn pure_refusal(rel: &str, text: &str) -> Option<Refused> {
    let error = pure(rel, text).err()?;
    let message = error.to_string();
    let not_utf8 = error.get_ref().is_some_and(|e| e.is::<NotUtf8>());
    let panicked = error.get_ref().is_some_and(|e| e.is::<ParserPanicked>());
    Some(match error.kind() {
        _ if not_utf8 => Refused::Undecodable,
        io::ErrorKind::PermissionDenied => Refused::ReadOnly(message),
        _ if panicked => Refused::ReadOnly(message),
        io::ErrorKind::InvalidData => Refused::Unparseable(message),
        kind => panic!("unexpected refusal kind {kind:?}: {message}"),
    })
}

/// What the real unchanged save says of page bytes `old` at `rel`: the
/// transaction's own serializer (`serialize_host_input`, the one place that
/// serializes page bytes for a save) over `old`, given the DTO of a loadable
/// page of the same format (every refusal below is a verdict on `old`).
fn real_refusal(rel: &str, old: &[u8]) -> Option<Refused> {
    use crate::transaction::{Refusal, Why};
    let dir = crate::test_support::fresh_dir("tine-unchanged-save-");
    fs::create_dir_all(dir.join("pages")).unwrap();
    let ext = Path::new(rel).extension().unwrap().to_str().unwrap();
    let good = format!("pages/Good.{ext}");
    let content = if ext == "org" {
        "* editable\n"
    } else {
        "- editable\n"
    };
    fs::write(dir.join(&good), content).unwrap();
    let store = Arc::new(Store::open(&dir, Default::default()).unwrap().0);
    let id = PageId::from(good.as_str());
    let doc = store.page(&id).unwrap().doc;
    let out = store
        .host_seam()
        .serialize_host_input(&id.file(), &doc, Some(old));
    store.close();
    let _ = fs::remove_dir_all(&dir);
    match out {
        Ok(_) => None,
        Err(Why::Refused(Refusal::ReadOnly(message))) => Some(Refused::ReadOnly(message)),
        Err(Why::Refused(Refusal::InvalidTarget(message))) => Some(Refused::Unparseable(
            message
                .strip_prefix("page content cannot be parsed safely: ")
                .expect("the content refusal's wording")
                .to_owned(),
        )),
        Err(Why::Refused(Refusal::Undecodable)) => Some(Refused::Undecodable),
        Err(other) => panic!("not a refusal: {other:?}"),
    }
}

/// Review round 2, finding 3: the pure function refuses what the real
/// unchanged save refuses, family by family, with the same refusal and the
/// same message (both run `guarded_save`'s firewalls and `parser_unwind`):
/// unresolved VCS conflict markers (Markdown and Org), the parse size limit,
/// an outline nested past the parse limit, an Org headline past it, a parser
/// panic, and an Org file that does not round-trip. Text that is not UTF-8
/// reaches the real save only (the pure function takes `&str`, and the check
/// refuses such bytes before it, `model_check::check`).
#[test]
fn every_refusal_family_of_the_real_save_is_the_pure_functions() {
    let deep: String = (0..130)
        .map(|d| format!("{}- d{d}\n", "  ".repeat(d)))
        .collect();
    let deep_org: String = format!("{} deep\n", "*".repeat(130));
    let huge = format!("- {}", "a".repeat(PARSE_INPUT_MAX_BYTES as usize));
    let panics = format!("- {}\n", tine_text::doc::TEST_PROJECTION_PANIC_SENTINEL);
    let cases: Vec<(&str, &str)> = vec![
        (
            "pages/R.md",
            "<<<<<<< ours\nx\n=======\ny\n>>>>>>> theirs\n- kept\n",
        ),
        (
            "pages/R.md",
            "- a\n<<<<<<< ours\n- x\n=======\n- y\n>>>>>>> theirs\n",
        ),
        (
            "pages/R.org",
            "* a\n<<<<<<< ours\n* x\n=======\n* y\n>>>>>>> theirs\n",
        ),
        ("pages/R.md", &deep),
        ("pages/R.org", &deep_org),
        ("pages/R.md", &huge),
        ("pages/R.md", &panics),
        ("pages/R.org", "* a\n*** c\n"),
    ];
    for (rel, text) in cases {
        let shown: String = text.chars().take(60).collect();
        let real = real_refusal(rel, text.as_bytes());
        assert!(real.is_some(), "the real save takes {shown:?}");
        assert_eq!(pure_refusal(rel, text), real, "{shown:?}");
    }
    // Not UTF-8: the real save's answer, which no `&str` can ask the pure one.
    assert_eq!(
        real_refusal("pages/R.md", b"- a\xff\n"),
        Some(Refused::Undecodable)
    );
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

/// Acceptance 3h (U2): dropping an existing preamble while presenting an
/// untrimmed, childless header candidate is refused (Markdown and Org) with
/// the exact message and disk bytes unchanged; a trailing newline (`title:: X\n`)
/// is not an untrimmed candidate and is written as develop writes it.
#[test]
fn preamble_drop_refusal_keeps_develop_untrimmed_any_format_set() {
    let expected_msg =
        "refusing to drop an existing page preamble while authoring page-header properties";
    let run = |rel: &str, disk: &str, first_raw: &str| -> (Result<(), String>, String) {
        let dir = crate::test_support::fresh_dir("tine-refusal-3h-");
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::write(dir.join(rel), disk).unwrap();
        let store = Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
        let id = PageId::from(rel);
        let read = store.page(&id).unwrap();
        let mut dto = read.doc.clone();
        dto.pre_block = None;
        dto.blocks = vec![
            tine_core::model::BlockDto {
                id: "b1".into(),
                raw: first_raw.into(),
                ..Default::default()
            },
            tine_core::model::BlockDto {
                id: "b2".into(),
                raw: "after".into(),
                ..Default::default()
            },
        ];
        let res = HostWriter::start(&store)
            .save(
                tine_store::EditKind::ReplacePage,
                &id,
                tine_store::SaveBase::Existing(read.rev),
                &dto,
            )
            .map(|_| ())
            .map_err(|e| format!("{e:?}"));
        let on_disk = fs::read_to_string(dir.join(rel)).unwrap();
        store.close();
        let _ = fs::remove_dir_all(&dir);
        (res, on_disk)
    };

    // Markdown `title:: X` refused, disk bytes unchanged.
    let (res, disk) = run("pages/case.md", "alias:: a\n\n- body\n", "title:: X");
    assert!(
        res.as_ref().is_err_and(|m| m.contains(expected_msg)),
        "{res:?}"
    );
    assert_eq!(disk, "alias:: a\n\n- body\n");

    // Org `* title:: X` refused, disk bytes unchanged.
    let (res, disk) = run("pages/case.org", "#+alias: a\n* body\n", "title:: X");
    assert!(
        res.as_ref().is_err_and(|m| m.contains(expected_msg)),
        "{res:?}"
    );
    assert_eq!(disk, "#+alias: a\n* body\n");

    // Org `title:: X\n` is NOT refused (untrimmed candidate is false) and writes as develop writes it.
    let (res, disk) = run("pages/case.org", "#+alias: a\n* body\n", "title:: X\n");
    assert_eq!(res, Ok(()));
    assert_eq!(disk, "* title:: X\n\n* after\n");

    // Markdown prose preamble + `title:: X\n` is NOT refused by preamble-drop and writes as develop writes it.
    let (res, disk) = run("pages/case.md", "Intro prose\n\n- body\n", "title:: X\n");
    assert_eq!(res, Ok(()));
    assert_eq!(disk, "- title:: X\n\n- after\n");
}

/// D1: a new Markdown page whose childless first root is `title:: X\n` is
/// promoted to the page preamble, matching `promotable_first_root` (trimmed).
/// Fails on develop `4330608c6`, where the untrimmed check leaves it as a bullet.
#[test]
fn new_markdown_page_promotes_trailing_newline_first_root_header() {
    let save_new = |rel: &str, blocks: Vec<tine_core::model::BlockDto>| -> String {
        let dir = crate::test_support::fresh_dir("tine-d1-promote-");
        fs::create_dir_all(dir.join("pages")).unwrap();
        let store = Arc::new(tine_store::Store::open(&dir, Default::default()).unwrap().0);
        let id = PageId::from(rel);
        let dto = tine_core::model::PageDto {
            name: "d1".into(),
            kind: tine_names::PageKind::Page,
            title: "d1".into(),
            pre_block: None,
            blocks,
            rev: None,
            format: Format::Md,
            read_only: false,
            guide: false,
        };
        HostWriter::start(&store)
            .save(
                tine_store::EditKind::ReplacePage,
                &id,
                tine_store::SaveBase::CreateNew,
                &dto,
            )
            .unwrap();
        let on_disk = fs::read_to_string(dir.join(rel)).unwrap();
        store.close();
        let _ = fs::remove_dir_all(&dir);
        on_disk
    };

    // Solo childless first root `title:: X\n` promotes into unbulleted preamble.
    let solo = save_new(
        "pages/d1-solo.md",
        vec![tine_core::model::BlockDto {
            id: "b1".into(),
            raw: "title:: X\n".into(),
            ..Default::default()
        }],
    );
    assert_eq!(solo, "title:: X\n\n");

    // Childless first root `title:: X\n` followed by another block also promotes.
    let with_tail = save_new(
        "pages/d1-tail.md",
        vec![
            tine_core::model::BlockDto {
                id: "b1".into(),
                raw: "title:: X\n".into(),
                ..Default::default()
            },
            tine_core::model::BlockDto {
                id: "b2".into(),
                raw: "tail".into(),
                ..Default::default()
            },
        ],
    );
    assert_eq!(with_tail, "title:: X\n\n\n- tail\n");

    // Control: a first root with children is never promoted.
    let with_child = save_new(
        "pages/d1-child.md",
        vec![tine_core::model::BlockDto {
            id: "b1".into(),
            raw: "title:: X\n".into(),
            children: vec![tine_core::model::BlockDto {
                id: "c1".into(),
                raw: "child".into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
    );
    assert_eq!(with_child, "- title:: X\n\n\t- child\n");
}

#[test]
fn guarded_save_is_the_single_depth_gate_for_md_and_org_dtos() {
    use crate::{PageRefusal, WholeGraph};
    let nested = |format: Format, depth: usize| -> PageDto {
        let mut cur = tine_core::model::BlockDto {
            id: format!("b{}", depth - 1),
            raw: format!("l{}", depth - 1),
            ..Default::default()
        };
        for level in (0..depth - 1).rev() {
            cur = tine_core::model::BlockDto {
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

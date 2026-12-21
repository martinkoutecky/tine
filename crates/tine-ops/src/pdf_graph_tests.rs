use super::*;
use tine_store::FaultPoint;

#[test]
fn conflict_read_refuses_malformed_sidecar_instead_of_reporting_empty_disk() {
    let root = crate::test_support::fresh_dir("tine-pdf-conflict-read-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(root.join("assets/paper.edn"), "not edn").unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    assert_eq!(
        read_highlights_checked(&store, "paper.pdf")
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidData
    );
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_sidecar_crop_can_be_rolled_back_to_recoverable_trash() {
    let root = crate::test_support::fresh_dir("tine-pdf-crop-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    let rel = write_pdf_area_image(&store, "paper.pdf", 1, "crop-id", 42, b"png").unwrap();
    let sidecar = b"{:highlights [] :extra {}}";
    std::fs::write(root.join("assets/paper.edn"), sidecar).unwrap();
    assert!(root.join("assets").join(&rel).is_file());
    assert!(rollback_pdf_area_image(&store, "paper.pdf", 1, "../crop-id", 42).is_err());
    assert!(root.join("assets").join(&rel).is_file());
    rollback_pdf_area_image(&store, "paper.pdf", 1, "crop-id", 42).unwrap();
    assert_eq!(
        std::fs::read(root.join("assets/paper.edn")).unwrap(),
        sidecar
    );
    assert!(!root.join("assets").join(&rel).exists());
    assert_eq!(
        std::fs::read_dir(root.join("logseq/.recycle"))
            .unwrap()
            .count(),
        1
    );
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn crop_rollback_refuses_a_current_sidecar_reference_or_malformed_sidecar() {
    let root = crate::test_support::fresh_dir("tine-pdf-crop-guard-");
    std::fs::create_dir_all(root.join("assets")).unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    let rel = write_pdf_area_image(&store, "paper.pdf", 1, "crop-id", 42, b"png").unwrap();
    let sidecar = root.join("assets/paper.edn");
    std::fs::write(&sidecar, r#"{:highlights [{:id "crop-id" :page 1 :position {:page 1 :bounding {:top 1 :left 1 :width 2 :height 2} :rects []} :content {:image 42} :properties {:color "yellow"}}] :extra {}}"#).unwrap();
    assert!(rollback_pdf_area_image(&store, "paper.pdf", 1, "crop-id", 42).is_err());
    assert!(root.join("assets").join(&rel).is_file());
    std::fs::write(&sidecar, "not edn").unwrap();
    assert!(rollback_pdf_area_image(&store, "paper.pdf", 1, "crop-id", 42).is_err());
    assert!(root.join("assets").join(&rel).is_file());
    std::fs::write(
        &sidecar,
        "{:highlights [{:id \"crop-id\" :content {:image 42}}]}",
    )
    .unwrap();
    assert!(rollback_pdf_area_image(&store, "paper.pdf", 1, "crop-id", 42).is_err());
    assert!(root.join("assets").join(&rel).is_file());
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn crop_rollback_keeps_crop_when_sidecar_changes_at_transaction_guard() {
    let root = crate::test_support::fresh_dir("tine-pdf-crop-race-");
    std::fs::create_dir_all(root.join("assets")).unwrap();
    let store = Store::open(&root, Default::default()).unwrap().0;
    let rel = write_pdf_area_image(&store, "paper.pdf", 1, "crop-id", 42, b"png").unwrap();
    std::fs::write(root.join("assets/paper.edn"), "{:highlights [] :extra {}}").unwrap();
    store.inject_fault(FaultPoint::Stage2Mismatch);
    assert!(rollback_pdf_area_image(&store, "paper.pdf", 1, "crop-id", 42).is_err());
    assert!(root.join("assets").join(&rel).is_file());
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn highlight_deletion_retires_its_crop_through_the_guarded_sidecar_path() {
    let root = crate::test_support::fresh_dir("tine-pdf-delete-crop-");
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    let rect = pdf::Rect {
        top: 1.0,
        left: 1.0,
        width: 2.0,
        height: 2.0,
        source_width: None,
        source_height: None,
    };
    let area = Highlight {
        id: "crop-id".into(),
        page: 1,
        position: pdf::Position {
            page: 1,
            bounding: rect.clone(),
            rects: vec![rect],
        },
        color: "yellow".into(),
        text: None,
        image: Some(42),
    };
    let rel = write_pdf_area_image(&store, "paper.pdf", 1, "crop-id", 42, b"png").unwrap();
    write_highlights(&store, &host, "paper.pdf", "Paper", &[area.clone()], &[]).unwrap();
    assert!(root.join("assets").join(&rel).is_file());
    write_highlights(&store, &host, "paper.pdf", "Paper", &[], &[area]).unwrap();
    assert!(!root.join("assets").join(&rel).exists());
    drop(host);
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn optional_page_checks_org_headline_depth_and_preserves_sidecar_reads() {
    let dir = crate::test_support::fresh_dir("tine-pdf-org-depth-");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(
        dir.join("pages/notes.org"),
        format!("{} deep\n", "*".repeat(513)),
    )
    .unwrap();
    std::fs::write(dir.join("assets/notes.edn"), "{:ok true}").unwrap();
    let store = Store::open(&dir, Default::default()).unwrap().0;
    let page = store.file_id(Area::Pages, "notes.org").unwrap();
    let sidecar = store.file_id(Area::Assets, "notes.edn").unwrap();
    assert_eq!(
        optional(&store, &page).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert_eq!(optional(&store, &sidecar).unwrap().unwrap().0, "{:ok true}");
    std::fs::remove_dir_all(dir).unwrap();
}

// ---- C3U: highlight writes never drop sidecar entries or page blocks they do
// not own (I-1/I-2; in-scope: malformed imported content, sync-service delivery).

const A: &str = "6a5604f8-a337-4336-a711-2ba6bc14fb0a";
const B: &str = "6a5604f8-a337-4336-a711-2ba6bc14fb0b";
const C: &str = "6a5604f8-a337-4336-a711-2ba6bc14fb0c";

fn c3u_graph(tag: &str) -> std::path::PathBuf {
    let root = crate::test_support::fresh_dir(&format!("tine-pdf-c3u-{tag}-"));
    std::fs::create_dir_all(root.join("pages")).unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    root
}

fn c3u_highlight(id: &str, text: &str) -> Highlight {
    let rect = pdf::Rect {
        top: 1.0,
        left: 1.0,
        width: 2.0,
        height: 2.0,
        source_width: None,
        source_height: None,
    };
    Highlight {
        id: id.into(),
        page: 1,
        position: pdf::Position {
            page: 1,
            bounding: rect.clone(),
            rects: vec![rect],
        },
        color: "yellow".into(),
        text: Some(text.into()),
        image: None,
    }
}

fn c3u_entry(id: &str, text: &str) -> String {
    format!(
        r#"{{:id #uuid "{id}" :page 1 :position {{:page 1 :bounding {{:top 1 :left 1 :width 2 :height 2}} :rects ({{:top 1 :left 1 :width 2 :height 2}})}} :content {{:text "{text}"}} :properties {{:color "yellow"}}}}"#
    )
}

fn c3u_page(ids: &[(&str, &str)]) -> String {
    let mut page =
        "file:: [Paper](../assets/paper.pdf)\nfile-path:: ../assets/paper.pdf\n\n".to_string();
    for (id, text) in ids {
        page.push_str(&format!(
            "- {text}\n  hl-page:: 1\n  hl-color:: yellow\n  ls-type:: annotation\n  id:: {id}\n\t- my note on {text}\n"
        ));
    }
    page
}

#[test]
fn a_sidecar_replaced_before_the_annotation_read_is_merged_again() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for area in ["pages", "assets", "logseq"] {
        std::fs::create_dir(root.join(area)).unwrap();
    }
    std::fs::write(
        root.join("logseq/config.edn"),
        "{:file/name-format :triple-lowbar}\n",
    )
    .unwrap();
    let loaded = vec![c3u_highlight(A, "text of a")];
    std::fs::write(
        root.join("assets/paper.edn"),
        pdf::write_highlights(&loaded, ""),
    )
    .unwrap();
    std::fs::write(
        root.join("pages/hls__paper.md"),
        c3u_page(&[(A, "text of a")]),
    )
    .unwrap();
    let store = std::sync::Arc::new(Store::open(root, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let app = tempfile::tempdir().unwrap();
    let host = PageHost::start_for_tests(&store, app.path()).unwrap();
    let (paused, at_read) = std::sync::mpsc::channel();
    let (resume, resumed) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let saver = scope.spawn(|| {
            BEFORE_ANNOTATION_READ.with(|hook| {
                *hook.borrow_mut() = Some(Box::new(move || {
                    paused.send(()).unwrap();
                    resumed
                        .recv_timeout(std::time::Duration::from_secs(20))
                        .unwrap();
                }));
            });
            write_highlights(&store, &host, "paper.pdf", "Paper", &loaded, &loaded)
        });
        at_read
            .recv_timeout(std::time::Duration::from_secs(20))
            .unwrap();
        let other = std::sync::Arc::new(Store::open(root, Default::default()).unwrap().0);
        other.whole_graph().unwrap();
        let other_host = crate::test_host(&other);
        let mut blue = loaded.clone();
        blue[0].color = "blue".into();
        write_highlights(&other, &other_host, "paper.pdf", "Paper", &blue, &loaded).unwrap();
        drop(other_host);
        other.close();
        resume.send(()).unwrap();
        assert_eq!(saver.join().unwrap().unwrap()[0].color, "blue");
    });
    assert_eq!(
        read_highlights_checked(&store, "paper.pdf").unwrap()[0].color,
        "blue"
    );
    let page = std::fs::read_to_string(root.join("pages/hls__paper.md")).unwrap();
    assert!(page.contains("hl-color:: blue"), "{page}");
    drop(host);
    store.close();
}

/// P3 review #7: when the annotation page cannot be updated after the
/// sidecar was saved, the error says the highlights were saved.
#[test]
fn a_page_failure_after_the_sidecar_save_says_the_highlights_were_saved() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for area in ["pages", "assets", "logseq"] {
        std::fs::create_dir(root.join(area)).unwrap();
    }
    std::fs::write(
        root.join("logseq/config.edn"),
        "{:file/name-format :triple-lowbar}\n",
    )
    .unwrap();
    let loaded = vec![c3u_highlight(A, "text of a")];
    std::fs::write(
        root.join("assets/paper.edn"),
        pdf::write_highlights(&loaded, ""),
    )
    .unwrap();
    std::fs::write(
        root.join("pages/hls__paper.md"),
        c3u_page(&[(A, "text of a")]),
    )
    .unwrap();
    let store = std::sync::Arc::new(Store::open(root, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let app = tempfile::tempdir().unwrap();
    let host = PageHost::start_for_tests(&store, app.path()).unwrap();
    // A twin appears after the sidecar save, before the page read.
    let twin = root.join("pages/hls__paper.org");
    BEFORE_ANNOTATION_READ.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            std::fs::write(&twin, "* twin\n").unwrap();
        }));
    });
    let mut blue = loaded.clone();
    blue[0].color = "blue".into();
    let error = write_highlights(&store, &host, "paper.pdf", "Paper", &blue, &loaded)
        .expect_err("the twin refuses the page update");
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
    assert_eq!(
        error.to_string(),
        "The highlights were saved, but page has both .md and .org files: hls__paper"
    );
    assert_eq!(
        read_highlights_checked(&store, "paper.pdf").unwrap()[0].color,
        "blue"
    );
    drop(host);
    store.close();
}

fn c3u_entries(raw: &str) -> Vec<tine_base::edn::Edn> {
    tine_base::edn::parse_strict(raw)
        .unwrap()
        .get("highlights")
        .and_then(tine_base::edn::Edn::as_vec)
        .unwrap()
        .to_vec()
}

#[test]
fn unreadable_sidecar_entries_and_their_page_blocks_survive_a_highlight_add() {
    // Each shape is one `highlight_from` rejects today.
    let bad_shapes = [
        // reversed bbox (x2 < x1)
        format!(
            r#"{{:id #uuid "{B}" :page 1 :position {{:page 1 :bounding {{:x1 10 :y1 1 :x2 5 :y2 4 :width 600 :height 800}} :rects ()}} :content {{:text "bee"}} :properties {{:color "red"}}}}"#
        ),
        // missing :position
        format!(
            r#"{{:id #uuid "{B}" :page 1 :content {{:text "bee"}} :properties {{:color "red"}}}}"#
        ),
        // non-int page
        format!(
            r#"{{:id #uuid "{B}" :page "one" :position {{:page 1 :bounding {{:top 1 :left 1 :width 2 :height 2}} :rects ()}} :content {{:text "bee"}}}}"#
        ),
        // source width 0
        format!(
            r#"{{:id #uuid "{B}" :page 1 :position {{:page 1 :bounding {{:x1 1 :y1 1 :x2 5 :y2 4 :width 0 :height 800}} :rects ()}} :content {{:text "bee"}}}}"#
        ),
    ];
    for (n, bad) in bad_shapes.iter().enumerate() {
        let root = c3u_graph(&format!("bad{n}"));
        let sidecar = format!(
            "{{:highlights [{} {bad}] :extra {{:page 3}}}}\n",
            c3u_entry(A, "aye")
        );
        std::fs::write(root.join("assets/paper.edn"), &sidecar).unwrap();
        std::fs::write(
            root.join("pages/hls__paper.md"),
            c3u_page(&[(A, "aye"), (B, "bee")]),
        )
        .unwrap();
        let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
        let host = crate::test_host(&store);
        let loaded = read_highlights_checked(&store, "paper.pdf").unwrap();
        assert_eq!(loaded.len(), 1, "shape {n}: fixture must be unreadable");
        let mut next = loaded.clone();
        next.push(c3u_highlight(C, "sea"));
        write_highlights(&store, &host, "paper.pdf", "Paper", &next, &loaded).unwrap();

        let written = std::fs::read_to_string(root.join("assets/paper.edn")).unwrap();
        let bad_value = tine_base::edn::parse_strict(bad).unwrap();
        assert!(
            c3u_entries(&written).contains(&bad_value),
            "shape {n}: unreadable entry dropped from sidecar:\n{written}"
        );
        assert_eq!(c3u_entries(&written).len(), 3, "shape {n}: {written}");
        let page = std::fs::read_to_string(root.join("pages/hls__paper.md")).unwrap();
        for needle in [
            format!("id:: {B}"),
            "my note on bee".to_string(),
            format!("id:: {A}"),
            "my note on aye".to_string(),
            format!("id:: {C}"),
        ] {
            assert!(page.contains(&needle), "shape {n}: {needle} lost:\n{page}");
        }
        drop(host);
        drop(store);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn highlight_add_before_the_sidecar_syncs_keeps_existing_annotations() {
    // Syncthing/Dropbox delivered the hls page but not (yet) its sidecar.
    let root = c3u_graph("nosidecar");
    std::fs::write(
        root.join("pages/hls__paper.md"),
        c3u_page(&[(A, "aye"), (B, "bee")]),
    )
    .unwrap();
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    let loaded = read_highlights_checked(&store, "paper.pdf").unwrap();
    assert!(loaded.is_empty());
    write_highlights(
        &store,
        &host,
        "paper.pdf",
        "Paper",
        &[c3u_highlight(C, "sea")],
        &loaded,
    )
    .unwrap();
    let page = std::fs::read_to_string(root.join("pages/hls__paper.md")).unwrap();
    for needle in [
        format!("id:: {A}"),
        "my note on aye".to_string(),
        format!("id:: {B}"),
        "my note on bee".to_string(),
        format!("id:: {C}"),
    ] {
        assert!(page.contains(&needle), "{needle} lost:\n{page}");
    }
    drop(host);
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn deleting_a_known_highlight_still_drops_its_block_and_entry() {
    let root = c3u_graph("delete");
    std::fs::write(
        root.join("assets/paper.edn"),
        format!(
            "{{:highlights [{} {}] :extra {{}}}}\n",
            c3u_entry(A, "aye"),
            c3u_entry(B, "bee")
        ),
    )
    .unwrap();
    std::fs::write(
        root.join("pages/hls__paper.md"),
        c3u_page(&[(A, "aye"), (B, "bee")]),
    )
    .unwrap();
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    let loaded = read_highlights_checked(&store, "paper.pdf").unwrap();
    assert_eq!(loaded.len(), 2);
    let keep: Vec<Highlight> = loaded.iter().filter(|h| h.id == A).cloned().collect();
    write_highlights(&store, &host, "paper.pdf", "Paper", &keep, &loaded).unwrap();
    let page = std::fs::read_to_string(root.join("pages/hls__paper.md")).unwrap();
    assert!(page.contains(&format!("id:: {A}")), "{page}");
    assert!(!page.contains(&format!("id:: {B}")), "{page}");
    let written = std::fs::read_to_string(root.join("assets/paper.edn")).unwrap();
    assert_eq!(c3u_entries(&written).len(), 1, "{written}");
    drop(host);
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn unchanged_entries_keep_fields_og_cannot_read_across_an_unrelated_edit() {
    // A readable entry carrying one rect og rejects (reversed) and a symbol value.
    let root = c3u_graph("partial");
    let partial = format!(
        r#"{{:id #uuid "{B}" :page 1 :position {{:page 1 :bounding {{:top 1 :left 1 :width 2 :height 2}} :rects ({{:top 1 :left 1 :width 2 :height 2}} {{:x1 9 :y1 1 :x2 3 :y2 4 :width 600 :height 800}})}} :content {{:text "bee"}} :properties {{:color "red"}} :plugin/kind foo.bar/baz}}"#
    );
    std::fs::write(
        root.join("assets/paper.edn"),
        format!(
            "{{:highlights [{} {partial}] :extra {{}}}}\n",
            c3u_entry(A, "aye")
        ),
    )
    .unwrap();
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    let loaded = read_highlights_checked(&store, "paper.pdf").unwrap();
    assert_eq!(loaded.len(), 2);
    // Recolour B (geometry untouched) and add C.
    let mut next = loaded.clone();
    next[1].color = "green".into();
    next.push(c3u_highlight(C, "sea"));
    write_highlights(&store, &host, "paper.pdf", "Paper", &next, &loaded).unwrap();
    let written = std::fs::read_to_string(root.join("assets/paper.edn")).unwrap();
    let entries = c3u_entries(&written);
    let b = entries
        .iter()
        .find(|e| {
            e.get("content")
                .and_then(|c| c.get("text"))
                .and_then(tine_base::edn::Edn::as_str)
                == Some("bee")
        })
        .unwrap();
    assert_eq!(
        b.get("position")
            .and_then(|p| p.get("rects"))
            .and_then(tine_base::edn::Edn::as_vec)
            .map(<[_]>::len),
        Some(2),
        "unreadable rect dropped by a recolour:\n{written}"
    );
    assert!(
        written.contains(":plugin/kind foo.bar/baz"),
        "symbol changed type:\n{written}"
    );
    assert!(written.contains(r#":color "green""#), "{written}");
    drop(host);
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn escape_before_a_multibyte_char_is_refused_without_panicking() {
    let root = c3u_graph("escape");
    std::fs::write(
        root.join("assets/paper.edn"),
        "{:highlights [{:id \"x\" :content {:text \"caf\\é\"}}] :extra {}}",
    )
    .unwrap();
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        read_highlights_checked(&store, "paper.pdf")
    }));
    assert!(
        read.is_ok(),
        "read_highlights panicked on a \\<multibyte> escape"
    );
    let open = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        open_pdf(&store, "paper.pdf", "Paper")
    }));
    assert!(open.is_ok(), "open_pdf panicked on a \\<multibyte> escape");
    let write = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        write_highlights(
            &store,
            &host,
            "paper.pdf",
            "Paper",
            &[c3u_highlight(C, "sea")],
            &[],
        )
    }));
    assert!(
        matches!(write, Ok(Err(_))),
        "write must refuse, not panic or replace"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("assets/paper.edn")).unwrap(),
        "{:highlights [{:id \"x\" :content {:text \"caf\\é\"}}] :extra {}}"
    );
    drop(host);
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_highlight_save_keeps_fenced_file_lines_in_the_page_preamble() {
    // C5 L01-S2: `file::`/`file-path::` example lines inside a code fence are
    // literal text, not the generated pointers; the save used to delete them.
    let root = c3u_graph("fenced-preamble");
    let fence =
        "```text\nfile:: keep this literal example\nfile-path:: keep this second example\n```\n";
    std::fs::write(
        root.join("pages/hls__paper.md"),
        format!(
            "file:: [Paper](../assets/paper.pdf)\nfile-path:: ../assets/paper.pdf\n\n{fence}\n- aye\n  hl-page:: 1\n  hl-color:: yellow\n  ls-type:: annotation\n  id:: {A}\n"
        ),
    )
    .unwrap();
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    write_highlights(
        &store,
        &host,
        "paper.pdf",
        "Paper",
        &[c3u_highlight(C, "sea")],
        &[],
    )
    .unwrap();
    let page = std::fs::read_to_string(root.join("pages/hls__paper.md")).unwrap();
    assert!(page.contains(fence), "fenced preamble lines lost:\n{page}");
    assert_eq!(
        page.matches("file:: [Paper]").count(),
        1,
        "exactly one generated pointer:\n{page}"
    );
    assert_eq!(
        page.matches("file-path:: ../assets/paper.pdf").count(),
        1,
        "{page}"
    );
    drop(host);
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

fn diagnostics() -> &'static std::sync::Mutex<Vec<String>> {
    static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        tine_base::diag_line::set_diagnostic_line_sink(|line| {
            SEEN.lock().unwrap().push(line.to_owned());
        });
    });
    &SEEN
}

/// A graph with highlights under the legacy key `my_paper` whose trash
/// location `unusable` (under `logseq/`) is a file, so every trash move
/// into it fails deterministically.
fn legacy_graph_with_unusable_trash(label: &str, unusable: &str) -> std::path::PathBuf {
    let root = c3u_graph(label);
    std::fs::write(
        root.join("assets/my_paper.edn"),
        format!("{{:highlights [{}] :extra {{}}}}\n", c3u_entry(A, "aye")),
    )
    .unwrap();
    std::fs::write(root.join("pages/hls__my_paper.md"), c3u_page(&[(A, "aye")])).unwrap();
    let unusable = root.join("logseq").join(unusable);
    std::fs::create_dir_all(unusable.parent().unwrap()).unwrap();
    std::fs::write(unusable, "not a directory").unwrap();
    root
}

/// C5 L03 B (I-9): the save committed, so it succeeds, but a legacy
/// sidecar that could not be retired is reported instead of vanishing.
/// Only the asset trash is unusable, so the legacy page is trashed.
#[test]
fn a_leftover_that_cannot_be_retired_after_a_save_is_reported() {
    let seen = diagnostics();
    let root = c3u_graph("cleanup-reported");
    let legacy_path = root.join("assets/my_paper.edn");
    std::fs::write(
        &legacy_path,
        format!("{{:highlights [{}] :extra {{}}}}\n", c3u_entry(A, "aye")),
    )
    .unwrap();
    std::fs::write(root.join("pages/hls__my_paper.md"), c3u_page(&[(A, "aye")])).unwrap();
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    let loaded = read_highlights_checked(&store, "My Paper.pdf").unwrap();
    let mut next = loaded.clone();
    next.push(c3u_highlight(C, "sea"));
    let bump = legacy_path.clone();
    BEFORE_ANNOTATION_READ.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            let mut body = std::fs::read(&bump).unwrap();
            body.push(b' ');
            std::fs::write(&bump, body).unwrap();
        }));
    });
    write_highlights(&store, &host, "My Paper.pdf", "Paper", &next, &loaded).unwrap();
    let lines = seen.lock().unwrap().clone();
    assert!(
        lines.iter().any(|line| line == LEGACY_SIDECAR_LEFT),
        "{LEGACY_SIDECAR_LEFT}: {lines:?}"
    );
    assert!(
        root.join("assets/my_paper.edn").is_file(),
        "the leftover stays"
    );
    assert!(!root.join("pages/hls__my_paper.md").exists());
    drop(host);
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

/// C5 L03 B (I-9), the legacy page: with the host (host-only-writer S1) its
/// deletion is part of the annotation page's host operation, not a
/// best-effort cleanup, so a legacy page that cannot be trashed fails that
/// operation and the save reports the partial outcome as its error: the
/// highlights are saved under the new key, and the legacy page and sidecar
/// stay in place, unchanged, until the operation can finish.
#[test]
fn a_legacy_page_that_cannot_be_trashed_is_reported_as_the_saves_error() {
    let seen = diagnostics();
    let before = seen.lock().unwrap().len();
    let root = legacy_graph_with_unusable_trash("legacy-page-kept", ".recycle");
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    let loaded = read_highlights_checked(&store, "My Paper.pdf").unwrap();
    let mut next = loaded.clone();
    next.push(c3u_highlight(C, "sea"));
    let legacy_page = std::fs::read(root.join("pages/hls__my_paper.md")).unwrap();
    let legacy_sidecar = std::fs::read(root.join("assets/my_paper.edn")).unwrap();
    let error =
        write_highlights(&store, &host, "My Paper.pdf", "Paper", &next, &loaded).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock, "{error}");
    assert!(
        error
            .to_string()
            .starts_with("The highlights were saved, but “pages/hls__my_paper.md”"),
        "{error}"
    );
    assert_eq!(
        read_highlights_checked(&store, "My Paper.pdf").unwrap(),
        next,
        "the highlights are saved under the new key"
    );
    let page = std::fs::read_to_string(root.join("pages/hls__My Paper.md")).unwrap();
    assert!(
        page.contains("my note on aye") && page.contains(C),
        "{page}"
    );
    assert_eq!(
        std::fs::read(root.join("pages/hls__my_paper.md")).unwrap(),
        legacy_page,
        "the legacy page stays"
    );
    assert_eq!(
        std::fs::read(root.join("assets/my_paper.edn")).unwrap(),
        legacy_sidecar,
        "the legacy sidecar stays"
    );
    assert!(seen.lock().unwrap()[before..]
        .iter()
        .any(|line| line == LEGACY_SIDECAR_LEFT));
    drop(host);
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_deleted_area_highlights_unremovable_image_is_reported_and_a_missing_one_is_not() {
    let seen = diagnostics();
    let area = |id: &str, stamp: i64| Highlight {
        image: Some(stamp),
        text: None,
        ..c3u_highlight(id, "")
    };
    // Unremovable: the trash location is a file.
    let root = c3u_graph("crop-reported");
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    let rel = write_pdf_area_image(&store, "paper.pdf", 1, A, 42, b"png").unwrap();
    write_highlights(&store, &host, "paper.pdf", "Paper", &[area(A, 42)], &[]).unwrap();
    std::fs::create_dir_all(root.join("logseq")).unwrap();
    std::fs::write(root.join("logseq/.recycle"), "not a directory").unwrap();
    write_highlights(&store, &host, "paper.pdf", "Paper", &[], &[area(A, 42)]).unwrap();
    assert!(seen
        .lock()
        .unwrap()
        .iter()
        .any(|line| line == DELETED_CROP_LEFT));
    assert!(
        root.join("assets").join(&rel).is_file(),
        "the leftover stays"
    );
    drop(host);
    drop(store);
    std::fs::remove_dir_all(&root).unwrap();
    // Missing: nothing to remove is the state we want, not a failure.
    let root = c3u_graph("crop-missing");
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    write_highlights(&store, &host, "paper.pdf", "Paper", &[area(B, 7)], &[]).unwrap();
    let reported = |seen: &std::sync::Mutex<Vec<String>>| {
        seen.lock()
            .unwrap()
            .iter()
            .filter(|line| *line == DELETED_CROP_LEFT)
            .count()
    };
    let before = reported(seen);
    write_highlights(&store, &host, "paper.pdf", "Paper", &[], &[area(B, 7)]).unwrap();
    assert_eq!(
        reported(seen),
        before,
        "a crop that is already gone is not a failure"
    );
    drop(host);
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn malformed_sidecar_refuses_immediately_without_replacing_file() {
    use tine_pagehost::host_write::ATTEMPTS;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for area in ["pages", "assets", "logseq"] {
        std::fs::create_dir(root.join(area)).unwrap();
    }
    std::fs::write(root.join("assets/paper.edn"), "{bad").unwrap();
    let store = std::sync::Arc::new(Store::open(root, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let host = crate::test_host(&store);
    let hl = vec![c3u_highlight(A, "saved")];
    ATTEMPTS.with(|n| n.set(0));
    let err = write_highlights(&store, &host, "paper.pdf", "Paper", &hl, &[]).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData, "{err}");
    // 1 initial flush + 1 outer attempt that fails immediately on malformed EDN.
    assert_eq!(ATTEMPTS.with(|n| n.get()), 2);
    assert_eq!(
        std::fs::read_to_string(root.join("assets/paper.edn")).unwrap(),
        "{bad"
    );
    drop(host);
    store.close();
}

#[test]
fn sidecar_changing_before_annotation_read_remerges_without_false_partial_error() {
    use tine_pagehost::host_write::ATTEMPTS;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for area in ["pages", "assets", "logseq"] {
        std::fs::create_dir(root.join(area)).unwrap();
    }
    let loaded = vec![c3u_highlight(A, "text of a")];
    std::fs::write(
        root.join("assets/paper.edn"),
        pdf::write_highlights(&loaded, ""),
    )
    .unwrap();
    std::fs::write(
        root.join("pages/hls__paper.md"),
        c3u_page(&[(A, "text of a")]),
    )
    .unwrap();
    let store = std::sync::Arc::new(Store::open(root, Default::default()).unwrap().0);
    store.whole_graph().unwrap();
    let host = crate::test_host(&store);

    // Replace the primary sidecar right before annotation read: attempt.check
    // must propagate Rediscover past after_partial so the outer Attempt::SIDECAR
    // remerges cleanly instead of returning a partial-save error.
    let sidecar_path = root.join("assets/paper.edn");
    let external = vec![c3u_highlight(A, "text of a"), c3u_highlight(B, "from peer")];
    BEFORE_ANNOTATION_READ.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            std::fs::write(&sidecar_path, pdf::write_highlights(&external, "")).unwrap();
        }));
    });
    let mut next = loaded.clone();
    next.push(c3u_highlight(C, "from us"));
    ATTEMPTS.with(|n| n.set(0));
    let merged = write_highlights(&store, &host, "paper.pdf", "Paper", &next, &loaded)
        .expect("changed sidecar must remerge without issuing a partial error");
    // 1 initial flush + (1 outer + 1 inner check mismatch) + (1 outer + 1 inner apply) = 5.
    assert_eq!(ATTEMPTS.with(|n| n.get()), 5);
    let ids: Vec<&str> = merged.iter().map(|h| h.id.as_str()).collect();
    assert!(
        ids.contains(&A) && ids.contains(&B) && ids.contains(&C),
        "{ids:?}"
    );
    let page = std::fs::read_to_string(root.join("pages/hls__paper.md")).unwrap();
    assert!(
        page.contains("from peer") && page.contains("from us"),
        "{page}"
    );
    drop(host);
    store.close();
}

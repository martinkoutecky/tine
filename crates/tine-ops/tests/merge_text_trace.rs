//! Complete-text merge outcomes, through the production host and disk reader.
use std::{fs, sync::Arc};
use tine_base::format::Format;
use tine_engine::WriteEngine;
use tine_names::PageKind;
use tine_ops::pages;
use tine_store::io_error::{MergeRefused, RealizationError};
use tine_store::Store;

#[path = "cm_merge_body.rs"]
mod body_redesign;

#[test]
fn round15k_first_spelling_and_native_drawer_remnants_survive_saves() {
    let _guard = crate::integration_lock();
    for (src, dst, org, names, protected) in [
        (
            "- source\n",
            "alias:: C\\#, C#\n- target\n",
            false,
            vec!["C#"],
            "C\\#",
        ),
        (
            "alias:: C#\n- source\n",
            "alias:: C\\#\n- target\n",
            false,
            vec!["C#"],
            // O6: the source's `C#` reads as the kept `C\#` and is dropped.
            "C\\#",
        ),
        (
            "- source\n",
            "alias:: a, \"literal\"\naliases:: b\n- target\n",
            false,
            vec!["a", "\"literal\"", "b"],
            "\"literal\"",
        ),
        (
            ":PROPERTIES:\n:ALIAS: a, a\n:END:\n* source\n",
            "* target\n",
            true,
            vec!["a"],
            ":ALIAS:",
        ),
        (
            "\u{c}:PROPERTIES:\n:S: value\n\u{1a}:END:\n* source\n",
            "* target\n",
            true,
            vec![],
            ":S: value",
        ),
    ] {
        valid_merge(src, dst, org, |doc, proof| {
            assert_eq!(header_aliases(doc, org), names);
            assert!(proof.text.contains(protected), "{}", proof.text);
            if !org && names == ["C#"] {
                // O6: a member that reads as a kept one is dropped; P4 lets
                // the merge drop exactly it, so no block keeps the spelling.
                assert_eq!(proof.text, "alias:: C\\#\n- target\n- source\n");
            }
        })
        .unwrap();
    }
}

#[test]
fn round15k_org_directive_remnants_keep_native_alias_owners() {
    let _guard = crate::integration_lock();
    // O6: a member that reads as a kept one (`#a` beside `a`) is dropped, and
    // the syntax of combined declarations with it: no leftover remains.
    for (source, target, expected, dropped) in [
        (
            "#+alias: #a, b\n* source\n",
            ":PROPERTIES:\n:ALIAS: a\n:K: target\n:END:\n* target\n",
            vec!["a", "b"],
            "#a",
        ),
        (
            ":PROPERTIES:\r:END:\r\n#+aliases: #[[c d]], ns/e\r\n* src body 0\r",
            "#+alias: #a, c d\r* dst body 0\r* dst body 1\r** dst deep 1\r",
            vec!["a", "c d", "ns/e"],
            "#[[c d]]",
        ),
    ] {
        valid_merge(source, target, true, |doc, proof| {
            assert_eq!(header_aliases(doc, true), expected);
            assert!(!proof.text.contains("#+BEGIN_QUOTE"), "{}", proof.text);
            assert!(!proof.text.contains(dropped), "{}", proof.text);
        })
        .unwrap();
    }
    // O6 `leftoverReference`: the clashing drawer entry `:TAGS: t` and the
    // repeated `#+type: [[k]]` are property lines with references, which the
    // quote cannot keep.
    let reason = valid_merge(
        ":PROPERTIES:\n:TYPE: [[k]]\n:TAGS: t\n:END:\n#+type: [[k]]\n\n* src body 0\n* src body 1\n",
        "#+alias:  a,#b,b, \\[x\n#+tags: t\n#+aliases: a, A,  #a\n#+title: dst\n* dst body 0\n",
        true,
        |_, _| {},
    )
    .unwrap_err();
    assert!(reason.ends_with("HiddenOccurrence"), "{reason}");
}

#[test]
fn round15k_stationary_title_conflicts_refuse_before_writing() {
    let _guard = crate::integration_lock();
    for org in [false, true] {
        for merge in [false, true] {
            for title in ["Elm/[[Old]]", "Old/[[Old]]", "Old/[[X]] [[Old]]"] {
                let reason = rename_with_titled_child("New", title, org, merge).unwrap_err();
                assert_eq!(reason, "Q-TITLE", "the retained exact trace reason");
            }
        }
    }
}

#[test]
fn round15k_stationary_title_case_only_twin_keeps_its_identity() {
    let _guard = crate::integration_lock();
    for org in [false, true] {
        let (dir, files) = rename_with_titled_child("old", "Elm/[[Old]]", org, false).unwrap();
        let (_, title) = renamed_child(dir.path(), &files, "old");
        assert_eq!(title, "Elm/[[old]]");
    }
}

#[test]
fn round15k_source_drawer_properties_keep_their_native_owner() {
    let _guard = crate::integration_lock();
    // O6: a clashing drawer entry is a leftover line inside the quote, where
    // a property line keeps none of its references (its key is one), so the
    // merge is refused (`leftoverReference`), both files unchanged.
    let reason = valid_merge(
        ":PROPERTIES:\n:K: source\n:END:\n* source\n",
        ":PROPERTIES:\n:K: target\n:END:\n* target\n",
        true,
        |_, _| {},
    )
    .unwrap_err();
    assert!(reason.ends_with("HiddenOccurrence"), "{reason}");
}

#[test]
fn round15k_selected_drawer_alias_can_be_rebuilt() {
    let _guard = crate::integration_lock();
    valid_merge(
        "* source\n",
        ":PROPERTIES:\n:ALIAS: a, a\n:END:\n* target\n",
        true,
        |doc, _| {
            assert_eq!(header_aliases(doc, true), ["a"]);
        },
    )
    .unwrap();
}

#[test]
fn round15k_empty_source_drawer_is_consumed_without_hiding_its_title() {
    let _guard = crate::integration_lock();
    valid_merge(
        ":PROPERTIES:\n:END:\n#+title: src\n* source\n",
        "#+alias: x\n* target\n",
        true,
        |doc, proof| {
            assert!(!proof.text.contains(":PROPERTIES:"));
            assert!(proof.text.contains("#+title: src"));
            assert_eq!(doc.name, "dst");
        },
    )
    .unwrap();
}

#[test]
fn round15k_rebuilt_source_field_keeps_its_selected_ending() {
    let _guard = crate::integration_lock();
    for org in [false, true] {
        let (key, bullet) = if org {
            ("#+alias: ", "*")
        } else {
            ("alias:: ", "-")
        };
        let source = format!("{key}[[a]], [[a]]\r\n{bullet} source\r\n");
        let target = format!("{bullet} target\r\n");
        valid_merge(&source, &target, org, |_, proof| {
            assert!(
                proof.text.starts_with(&format!("{key}[[a]]\r\n")),
                "{}",
                proof.text
            )
        })
        .unwrap();
    }
}

#[test]
fn round15k_alias_first_owners_cannot_cross_fixed_target_frames() {
    let _guard = crate::integration_lock();
    // O6: the declarations with members become one, written on the first;
    // its placement is the writer's. The survivor's drawer frames stay.
    valid_merge(
        "* source\n",
        ":PROPERTIES:\n:ALIAS: a\n:END:\n:PROPERTIES:\n:ALIAS: b\n:END:\n* target\n",
        true,
        |doc, proof| {
            assert_eq!(header_aliases(doc, true), ["a", "b"]);
            assert_eq!(
                proof.text,
                ":PROPERTIES:\n:ALIAS: a, b\n:END:\n:PROPERTIES:\n:END:\n* target\n* source\n"
            );
        },
    )
    .unwrap();
    // The equal-name case consumes only lawful duplicates and keeps both
    // physical frames. It is also admitted by the complete native matrix.
    valid_merge(
        "* source\n",
        ":PROPERTIES:\n:ALIAS: a\n:END:\n:PROPERTIES:\n:ALIAS: a\n:END:\n* target\n",
        true,
        |_, proof| {
            assert_eq!(proof.text.matches(":PROPERTIES:").count(), 2);
            assert_eq!(proof.text.matches(":END:").count(), 2);
        },
    )
    .unwrap();
}

#[test]
fn round15k_missing_link_name_coordinates_refuse_unchanged() {
    let _guard = crate::integration_lock();
    // A Markdown tag with an escape, `#a\_b`, declares the member `a_b`, but
    // no contiguous native run spells that name: no guessed coordinates are
    // used. Org reads the same bytes as the member `a\_b`, its own run.
    for (source, target, org) in [
        ("alias:: #a\\_b\n- source\n", "- target\n", false),
        ("- source\n", "alias:: #a\\_b\n- target\n", false),
        ("- alias:: #a\\_b\n- source\n", "- target\n", false),
        ("- source\n", "- alias:: #a\\_b\n- target\n", false),
    ] {
        let reason = valid_merge(source, target, org, |_, _| {}).unwrap_err();
        assert!(reason.ends_with("F-LINK"), "{reason}");
    }
}

#[test]
fn round15k_file_link_alias_lines_merge_as_header_text() {
    let _guard = crate::integration_lock();
    // A native file link declares no alias member (Logseq's reading), so the
    // declaration is other header text: the survivor keeps its own, and the
    // source's is a leftover line (O6). Nothing is lost or duplicated (P4).
    for (source, target, org, survivor) in [
        (
            "alias:: [**x**_y_](A.md)\n- source\n",
            "- target\n",
            false,
            "- target\n-\n  alias:: [**x**_y_](A.md)\n- source\n",
        ),
        (
            "- source\n",
            "alias:: [**x**_y_](A.md)\n- target\n",
            false,
            "alias:: [**x**_y_](A.md)\n- target\n- source\n",
        ),
        (
            "alias:: [**x**_y_](A.md)\n- source\n",
            "alias:: kept\n- target\n",
            false,
            "alias:: kept\n- target\n-\n  alias:: [**x**_y_](A.md)\n- source\n",
        ),
        (
            "#+alias: [[file:A.org][*x* /y/]]\n* source\n",
            "#+alias: kept\n* target\n",
            true,
            "#+alias: kept\n* target\n*\n#+BEGIN_QUOTE\n#+alias: [[file:A.org][*x* /y/]]\n#+END_QUOTE\n* source\n",
        ),
        // An embed reads macros skipped (Logseq's property parse), so
        // `{{embed x}}` declares no member either.
        (
            "alias:: {{embed x}}\n- source\n",
            "- target\n",
            false,
            "- target\n-\n  alias:: {{embed x}}\n- source\n",
        ),
        (
            "- source\n",
            "alias:: {{embed x}}\n- target\n",
            false,
            "alias:: {{embed x}}\n- target\n- source\n",
        ),
        (
            "#+alias: {{embed x}}\n* source\n",
            "* target\n",
            true,
            "* target\n*\n#+BEGIN_QUOTE\n#+alias: {{embed x}}\n#+END_QUOTE\n* source\n",
        ),
        (
            "* source\n",
            "#+alias: {{embed x}}\n* target\n",
            true,
            "#+alias: {{embed x}}\n* target\n* source\n",
        ),
    ] {
        valid_merge(source, target, org, |doc, proof| {
            assert_eq!(proof.text, survivor);
            let kept: &[&str] = if target.contains("kept") { &["kept"] } else { &[] };
            assert_eq!(header_aliases(doc, org), kept);
        })
        .unwrap();
    }
}

#[test]
fn a_merge_reads_a_drawer_closer_as_the_property_writer_does() {
    let _guard = crate::integration_lock();
    // The drawer ends at the token: joining entries go inside it, and text
    // after it is page text, which a merge keeps as a block like any other.
    for text in [" x", "x"] {
        valid_merge(
            ":PROPERTIES:\n:s: v\n:END:\n* source\n",
            &format!(":PROPERTIES:\n:t: v\n:END:{text}\n* target\n"),
            true,
            |_, proof| {
                assert_eq!(
                    proof.text,
                    format!(":PROPERTIES:\n:t: v\n:s: v\n:END:\n* {text}\n* target\n* source\n")
                );
            },
        )
        .unwrap();
        valid_merge(
            &format!(":PROPERTIES:\n:s: v\n:END:{text}\n* source\n"),
            ":PROPERTIES:\n:t: v\n:END:\n* target\n",
            true,
            |_, proof| {
                assert_eq!(
                    proof.text,
                    format!(":PROPERTIES:\n:t: v\n:s: v\n:END:\n* target\n* {text}\n* source\n")
                );
            },
        )
        .unwrap();
    }
    // Spacing after a closer is nothing: a frame line, as the writer treats it.
    valid_merge(
        ":PROPERTIES:\n:s: v\n:END: \n* source\n",
        "* target\n",
        true,
        |_, proof| {
            assert_eq!(
                proof.text,
                ":PROPERTIES:\n:s: v\n:END:\n* target\n* source\n"
            );
        },
    )
    .unwrap();
}

#[test]
fn round15k_native_delimiter_indentation_is_admitted() {
    let _guard = crate::integration_lock();
    for indentation in ["\u{c}", "\u{1a}"] {
        let source =
            format!("{indentation}:PROPERTIES:\n:S: value\n{indentation}:END:\n* source\n");
        valid_merge(&source, "* target\n", true, |_, proof| {
            assert!(
                proof.text.starts_with(":PROPERTIES:\n:S: value\n:END:\n"),
                "{}",
                proof.text
            );
            for marker in [":PROPERTIES:", ":END:"] {
                assert!(proof
                    .trace
                    .consumed
                    .iter()
                    .any(|id| proof.trace.original(*id) == format!("{indentation}{marker}\n")));
            }
        })
        .unwrap();
    }
}

#[test]
fn round15k_merge_measures_real_writer_bytes_on_one_and_sixty_blocks() {
    let _guard = crate::exclusive_integration_lock();
    let settle = |host: &tine_pagehost::PageHost| {
        let started = std::time::Instant::now();
        while !host.quiescent_for_tests() {
            assert!(started.elapsed().as_secs() < 30, "host did not settle");
            std::thread::yield_now();
        }
    };
    for blocks in [1, 60] {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("pages")).unwrap();
        let source = "- source\n".repeat(blocks);
        let target = format!("alias:: C\\#, C#\n{}", "- target\n".repeat(blocks));
        fs::write(dir.path().join("pages/src.md"), &source).unwrap();
        fs::write(dir.path().join("pages/dst.md"), &target).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        for file in ["pages/src.md", "pages/dst.md"] {
            fs::File::options()
                .write(true)
                .open(dir.path().join(file))
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
        let host = crate::test_host(&store);
        store.whole_graph().unwrap();
        settle(&host);
        tine_base::cost_counters::reset();
        pages::merge_pages(&store, &host, "pages/src.md", "pages/dst.md").unwrap();
        settle(&host);
        let cost = tine_base::cost_counters::snapshot();
        let output = fs::read_to_string(dir.path().join("pages/dst.md")).unwrap();
        // O6: `C#` reads as the kept `C\#` and is dropped, nowhere kept.
        assert!(output.starts_with("alias:: C\\#\n- target\n"));
        let loaded = store
            .page(&tine_names::PageId::from("pages/dst.md"))
            .unwrap();
        assert!(!loaded.doc.blocks.iter().any(|b| b.raw.contains("alias")));
        assert_eq!(output.matches("- source\n").count(), blocks);
        assert_eq!(output.matches("- target\n").count(), blocks);
        let arguments =
            serde_json::to_vec(&serde_json::json!({"src":"pages/src.md","dst":"pages/dst.md"}))
                .unwrap()
                .len();
        let reply = serde_json::to_vec(&()).unwrap().len();
        eprintln!("I-25 blocks={blocks} survivor_payload={} operation_args={arguments} operation_reply={reply} page_dto_bytes={} source_bytes={} target_bytes={} writer={cost:?}", output.len(), serde_json::to_vec(&loaded.doc).unwrap().len(), source.len(), target.len());
        assert_eq!(reply, 4, "merge_pages returns the unchanged unit reply");
        assert_eq!(cost.files_written, if cfg!(windows) { 2 } else { 3 });
        assert_eq!(cost.readdir, 0);
        assert_eq!(cost.snapshot_rebuilds, 0);
        if cfg!(target_os = "linux") {
            assert_eq!(
                cost.fsyncs, 14,
                "includes the completed host reconciliation"
            );
            assert!(cost.bytes_written <= if blocks == 1 { 304 } else { 3493 });
            assert!(output.len() <= if blocks == 1 { 47 } else { 1109 });
        }
        assert!(!dir.path().join("pages/src.md").exists());
        drop(host);
        store.close();
    }
}

// Exercise the user operation first, then inspect its provenance and ordinary
// save closure independently against the same original inputs.
fn valid_merge(
    src: &str,
    dst: &str,
    org: bool,
    check: impl Fn(&tine_index::model::PageDto, &pages::merge_payload::MergeProposal),
) -> Result<(), String> {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("pages")).unwrap();
    let ext = if org { "org" } else { "md" };
    let source = format!("pages/src.{ext}");
    let target = format!("pages/dst.{ext}");
    fs::write(dir.path().join(&source), src).unwrap();
    fs::write(dir.path().join(&target), dst).unwrap();
    let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    let src_id = tine_names::PageId::from(source.as_str());
    let dst_id = tine_names::PageId::from(target.as_str());
    let before_src = store.page(&src_id).unwrap().doc;
    let before_dst = store.page(&dst_id).unwrap().doc;
    if let Err(error) = pages::merge_pages(&store, &host, &source, &target) {
        assert_eq!(fs::read_to_string(dir.path().join(&source)).unwrap(), src);
        assert_eq!(fs::read_to_string(dir.path().join(&target)).unwrap(), dst);
        let reason = MergeRefused::of(&error)
            .map_or_else(|| error.to_string(), |refusal| refusal.reason.to_string());
        return Err(format!(
            "org={org}, source={src:?}, target={dst:?}: {reason}"
        ));
    }
    assert!(!dir.path().join(&source).exists());
    let bytes = fs::read_to_string(dir.path().join(&target)).unwrap();
    let proof = pages::merge_payload::propose(
        &before_dst,
        dst,
        &before_src,
        src,
        &Default::default(),
        org,
        [tine_names::refs::RenameFormat::new("pages/Page.md", tine_store::query_rename_macros());
            2],
    )
    .unwrap();
    assert_eq!(bytes, proof.text);
    proof
        .trace
        .check(&bytes, &proof.trace.substitution)
        .unwrap();
    for _ in 0..2 {
        let loaded = store.page(&dst_id).unwrap();
        check(&loaded.doc, &proof);
        crate::test_host_writer::save_on(
            &host,
            &store,
            tine_store::EditKind::SaveBlock,
            &dst_id,
            tine_store::SaveBase::Existing(loaded.rev),
            &loaded.doc,
        )
        .unwrap();
        assert_eq!(fs::read_to_string(dir.path().join(&target)).unwrap(), bytes);
    }
    if let Ok(output) = std::env::var("CM_MERGE_ORACLE") {
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        (src, dst, org).hash(&mut hash);
        let doc = store.page(&dst_id).unwrap().doc;
        fs::write(std::path::Path::new(&output).join(format!("valid-{}.json", hash.finish())),
            serde_json::to_vec(&serde_json::json!({"source":src,"target":dst,"text":bytes,"org":org,"document":doc})).unwrap()).unwrap();
    }
    drop(host);
    drop(store);
    let reopened = Store::open(dir.path(), Default::default()).unwrap().0;
    check(&reopened.page(&dst_id).unwrap().doc, &proof);
    Ok(())
}

#[test]
fn valid_merge_deduplicates_retained_alias_members() {
    let _guard = crate::integration_lock();
    let mut failures = Vec::new();
    for org in [false, true] {
        let (key, bullet) = if org {
            ("#+alias: ", "*")
        } else {
            ("alias:: ", "-")
        };
        for (members, expected) in [
            ("a, a", vec!["a"]),
            ("a,  a", vec!["a"]),
            ("[[a]], [[a]]", vec!["a"]),
            ("#a, #a", vec!["a"]),
            ("#[[a]], #[[a]]", vec!["a"]),
            ("[[a]], a, #a, [[b]], [[a]]", vec!["a", "b"]),
            // O6: members compare as the reader identifies the page.
            ("[[a]], [[A]], [[a]]", vec!["a"]),
        ] {
            for retained_target in [false, true] {
                for ending in ["\n", "\r\n"] {
                    let alias = format!("{key}{members}\n");
                    let src = format!(
                        "{}{bullet} source\n",
                        if retained_target { "" } else { &alias }
                    )
                    .replace('\n', ending);
                    let dst = format!(
                        "{}{bullet} target\n",
                        if retained_target { &alias } else { "" }
                    )
                    .replace('\n', ending);
                    if let Err(error) = valid_merge(&src, &dst, org, |doc, _| {
                        let header = tine_text::page_header::page_header_text(
                            doc.pre_block.as_deref(),
                            doc.blocks.first().map(|b| b.raw.as_str()),
                        )
                        .unwrap();
                        let names: Vec<_> =
                            tine_text::page_header::page_property_lines(header, org)
                                .into_iter()
                                .filter(|(k, _)| {
                                    tine_text::property_keys::is_page_alias_property_key(k)
                                })
                                .flat_map(|(_, value)| {
                                    tine_text::property_refs::linkable_names(&value, org)
                                })
                                .collect();
                        assert_eq!(names, expected);
                    }) {
                        failures.push(error);
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} valid merges refused:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn valid_merge_keeps_source_header_children_under_leftover() {
    let _guard = crate::integration_lock();
    let mut failures = Vec::new();
    for org in [false, true] {
        for nested in [false, true] {
            for ending in ["\n", "\r\n"] {
                let (src, dst, children) = if org {
                    // Org page properties live in the preamble; their first
                    // heading and its children are ordinary source body.
                    (
                        format!(
                            "#+alias: Former\n* child\n{}* sibling\n* source\n",
                            if nested { "** deep\n" } else { "" }
                        ),
                        "#+alias: Kept\n* target\n",
                        "",
                    )
                } else {
                    // O6: the children hang under the leftover block, so the
                    // header needs a leftover line (`title::`); without one
                    // the merge is refused (`headerChildren`).
                    let without = "- alias:: Former\n  - child\n- source\n".replace('\n', ending);
                    let reason = valid_merge(&without, "alias:: Kept\n- target\n", org, |_, _| {})
                        .unwrap_err();
                    assert!(reason.ends_with("HeaderChildren"), "{reason}");
                    (
                        format!(
                            "- alias:: Former\n  title:: src\n  - child\n{}  - sibling\n- source\n",
                            if nested { "    - deep\n" } else { "" }
                        ),
                        "alias:: Kept\n- target\n",
                        "  - child\n",
                    )
                };
                let src = src.replace('\n', ending);
                let dst = dst.replace('\n', ending);
                if let Err(error) = valid_merge(&src, &dst, org, |doc, proof| {
                    use pages::merge_payload::Origin;
                    let trim = |s: &str| s.trim_end_matches('\r').to_owned();
                    assert_eq!(trim(&doc.blocks[0].raw), "target");
                    let at = if org { 1 } else { 2 };
                    let rows = if org {
                        &doc.blocks[at..at + 2]
                    } else {
                        &doc.blocks[1].children[..]
                    };
                    assert_eq!(rows.len(), 2);
                    assert_eq!(trim(&rows[0].raw), "child");
                    assert_eq!(trim(&rows[1].raw), "sibling");
                    assert_eq!(rows[0].children.len(), usize::from(nested));
                    if nested {
                        assert_eq!(trim(&rows[0].children[0].raw), "deep");
                    }
                    assert_eq!(trim(&doc.blocks.last().unwrap().raw), "source");
                    if !org {
                        assert!(proof.text.contains(&children.replace('\n', ending)));
                        let first = proof
                            .origins
                            .iter()
                            .position(|o| o.contains(&Origin::Leftover))
                            .unwrap();
                        for j in 0..2 + usize::from(nested) {
                            assert_eq!(proof.origins[first + 1 + j], vec![Origin::Source(1 + j)]);
                        }
                        assert_eq!(
                            proof.origins.last().unwrap(),
                            &vec![Origin::Source(3 + usize::from(nested))]
                        );
                    }
                }) {
                    failures.push(error);
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} valid merges refused:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn header_aliases(doc: &tine_index::model::PageDto, org: bool) -> Vec<String> {
    tine_text::page_header::page_header_text(
        doc.pre_block.as_deref(),
        doc.blocks.first().map(|b| b.raw.as_str()),
    )
    .into_iter()
    .flat_map(|header| tine_text::page_header::page_property_lines(header, org))
    .filter(|(k, _)| tine_text::property_keys::is_page_alias_property_key(k))
    .flat_map(|(_, value)| tine_text::property_refs::linkable_names(&value, org))
    .collect()
}

/// The terminator of every output line: original lines keep their own, a
/// rebuilt alias field takes the model's field ending, and a line the merge
/// inserts takes the survivor's Markdown convention. Org inserts LF: its model keeps a CRLF's `\r` in the
/// line text, and the guarded saves below prove the survivor stays writable.
#[test]
fn valid_merge_keeps_every_line_ending() {
    let _guard = crate::integration_lock();
    let mut failures = Vec::new();
    for org in [false, true] {
        let (key, bullet, title) = if org {
            ("#+alias: ", "*", "#+title: src")
        } else {
            ("alias:: ", "-", "title:: src")
        };
        let field = format!("{key}[[a]], [[a]]\n");
        let cases = [
            (
                format!("{bullet} source\n"),
                format!("{field}{bullet} target\n"),
            ),
            (
                format!("{field}{bullet} source\n"),
                format!("{bullet} target\n"),
            ),
            (
                format!("{title}\n{bullet} source\n"),
                format!("{bullet} target\n"),
            ),
            (
                format!("{bullet} source\n"),
                format!("{bullet} target\n{bullet} last"),
            ),
        ];
        for (src, dst) in cases {
            for (src_end, dst_end) in [
                ("\n", "\n"),
                ("\r\n", "\r\n"),
                ("\r\n", "\n"),
                ("\n", "\r\n"),
            ] {
                let src = src.replace('\n', src_end);
                let dst = dst.replace('\n', dst_end);
                // The selected declaration keeps its own physical ending.
                let alias_end = if dst.starts_with(key) {
                    Some(dst_end)
                } else {
                    src.starts_with(key).then_some(src_end)
                };
                // Collect every witness rather than stopping at the first.
                let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    valid_merge(&src, &dst, org, |doc, proof| {
                        let text = &proof.text;
                        if alias_end.is_some() {
                            assert_eq!(header_aliases(doc, org), ["a"]);
                        }
                        for line in src.split_inclusive('\n').chain(dst.split_inclusive('\n')) {
                            if line.ends_with('\n') && !line.starts_with(key) {
                                assert!(text.contains(line), "lost {line:?}: {text:?}");
                            }
                        }
                        if src_end == dst_end && !org {
                            // A uniform Markdown pair stays uniform outside the
                            // alias field: no LF-only line in a CRLF page.
                            let body: String = text
                                .split_inclusive('\n')
                                .filter(|l| !l.starts_with(key))
                                .collect();
                            let lone_lf = body.replace("\r\n", "").contains('\n');
                            let crlf = body.contains("\r\n");
                            assert!(
                                if dst_end == "\r\n" { !lone_lf } else { !crlf },
                                "mixed terminators: {text:?}"
                            );
                        }
                        if let Some(ending) = alias_end {
                            let line = text
                                .split_inclusive('\n')
                                .find(|l| l.starts_with(key))
                                .unwrap();
                            assert!(
                                line.ends_with(ending)
                                    && (ending == "\r\n" || !line.ends_with("\r\n")),
                                "alias line {line:?} lost its {ending:?}: {text:?}"
                            );
                        }
                    })
                }));
                match run {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => failures.push(error),
                    Err(panic) => failures.push(format!(
                        "org={org}, source={src:?}, target={dst:?}: {}",
                        panic
                            .downcast_ref::<String>()
                            .map_or("panic", String::as_str)
                    )),
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} valid merges failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Physical lines with their terminators: CRLF, LF or a lone CR ends a line,
/// as mldoc's `eol_chars` and Tine's reader read it. The oracle's own split,
/// independent of the writer's.
fn physical_lines(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.find(['\r', '\n']).map_or(rest.len(), |at| {
            at + if rest[at..].starts_with("\r\n") { 2 } else { 1 }
        });
        out.push(&rest[..end]);
        rest = &rest[end..];
    }
    out
}

/// Lone-CR files are valid pages (REG-CM-MERGE-LONE-CR): they merge in both
/// formats, with headers on either side and endings mixed within one file.
/// Every original line keeps its exact terminator (a lone CR is never fused
/// into a CRLF), and in an all-CR pair every inserted line takes CR too.
#[test]
fn valid_merge_keeps_lone_cr_line_endings() {
    let _guard = crate::integration_lock();
    let mut failures = Vec::new();
    for org in [false, true] {
        let (key, b, title) = if org {
            ("#+alias: ", "*", "#+title: src")
        } else {
            ("alias:: ", "-", "title:: src")
        };
        // (source, target, aliases, exact survivor bytes when pinned)
        let cases: Vec<(String, String, Vec<&str>, Option<String>)> = vec![
            // The review's witness: a lone-CR source into an LF target.
            (
                format!("{b} source\r{b} second\r"),
                format!("{b} target\n"),
                vec![],
                Some(format!("{b} target\n{b} source\r{b} second\r")),
            ),
            (
                format!("{b} source\r"),
                format!("{b} target\r"),
                vec![],
                Some(format!("{b} target\r{b} source\r")),
            ),
            // An unterminated survivor gets the file's own CR.
            (
                format!("{b} source\r"),
                format!("{b} first\r{b} target"),
                vec![],
                Some(format!("{b} first\r{b} target\r{b} source\r")),
            ),
            // A source alias header becomes the survivor's field verbatim.
            (
                format!("{key}a\r{b} source\r"),
                format!("{b} target\r"),
                vec!["a"],
                Some(format!("{key}a\r{b} target\r{b} source\r")),
            ),
            // A target field rebuilt from duplicates, plus a source member.
            (
                format!("{key}b\r{b} source\r"),
                format!("{key}[[a]], [[a]]\r{b} target\r"),
                vec!["a", "b"],
                None,
            ),
            // A source title becomes leftover text.
            (
                format!("{title}\r{b} source\r"),
                format!("{b} target\r"),
                vec![],
                None,
            ),
            // Fields on both sides, the target's retained.
            (
                format!("{key}a, b\r{title}\r{b} source\r"),
                format!("{key}c\r{b} target\r"),
                vec!["c", "a", "b"],
                None,
            ),
            // Mixed endings within each file.
            (
                format!("{key}a\r\n{b} one\r{b} two\n{b} three\r\n"),
                format!("{key}b\n{b} target\r"),
                vec!["b", "a"],
                None,
            ),
            (
                format!("{title}\n{key}a\r{b} one\r\n"),
                format!("{key}[[b]], [[b]]\r\n{b} target\r{b} last"),
                vec!["b", "a"],
                None,
            ),
            // A survivor ending in a lone CR before a source that opens
            // with a blank LF line: the two must not fuse into one CRLF.
            (
                format!("\n{b} source\n"),
                format!("{b} target\r"),
                vec![],
                None,
            ),
            (
                format!("{title}\r\n{b} source\n"),
                format!("{key}a\r\n\r{b} target\r"),
                vec!["a"],
                None,
            ),
        ];
        for (src, dst, aliases, exact) in cases {
            let all_cr = !format!("{src}{dst}").contains('\n');
            let no_crlf = !format!("{src}{dst}").contains("\r\n");
            // The source's blank LF header line is no leftover line (O6), so
            // no quote frame stands between the survivor's CR and it, and
            // the merge no longer refuses as FusedLineEnding (it did while a
            // blank header made a leftover: RECEIPT-cm-b4-fix3 Q4).
            let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                valid_merge(&src, &dst, org, |doc, proof| {
                    let text = &proof.text;
                    assert_eq!(header_aliases(doc, org), aliases, "{text:?}");
                    if let Some(exact) = &exact {
                        assert_eq!(text, exact);
                    }
                    let out = physical_lines(text);
                    for line in physical_lines(&src).into_iter().chain(physical_lines(&dst)) {
                        let terminated = line.ends_with(['\r', '\n']);
                        if terminated && !line.starts_with(key) {
                            assert!(
                                out.iter().any(|l| l.ends_with(line)),
                                "lost {line:?} with its own terminator: {text:?}"
                            );
                        }
                    }
                    if all_cr {
                        assert!(!text.contains('\n'), "an LF in an all-CR pair: {text:?}");
                    }
                    if no_crlf {
                        assert!(!text.contains("\r\n"), "a CR fused with an LF: {text:?}");
                    }
                })
            }));
            match run {
                Ok(Ok(())) => {}
                Ok(Err(error)) => failures.push(error),
                Err(panic) => failures.push(format!(
                    "org={org}, source={src:?}, target={dst:?}: {}",
                    panic
                        .downcast_ref::<String>()
                        .map_or("panic", String::as_str)
                )),
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} lone-CR merges failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// A declaration whose value has no members for a reason the reader allows
/// (wholly quoted, empty) is never the active field; its text stays protected.
#[test]
fn valid_merge_keeps_memberless_alias_declarations_as_text() {
    let _guard = crate::integration_lock();
    let mut failures = Vec::new();
    for org in [false, true] {
        let (key, bullet) = if org {
            ("#+alias: ", "*")
        } else {
            ("alias:: ", "-")
        };
        for empty in ["\"literal\"", ""] {
            let none = if empty.is_empty() {
                format!("{}\n", key.trim_end())
            } else {
                format!("{key}{empty}\n")
            };
            let some = format!("{key}a\n");
            for (src, dst) in [
                (
                    format!("{some}{bullet} source\n"),
                    format!("{none}{bullet} target\n"),
                ),
                (
                    format!("{none}{bullet} source\n"),
                    format!("{some}{bullet} target\n"),
                ),
                (
                    format!("{bullet} source\n"),
                    format!("{none}{some}{bullet} target\n"),
                ),
                (
                    format!("{none}{some}{bullet} source\n"),
                    format!("{bullet} target\n"),
                ),
            ] {
                for ending in ["\n", "\r\n"] {
                    let src = src.replace('\n', ending);
                    let dst = dst.replace('\n', ending);
                    if let Err(error) = valid_merge(&src, &dst, org, |doc, proof| {
                        assert_eq!(header_aliases(doc, org), ["a"], "{:?}", proof.text);
                        assert!(proof.text.contains(empty), "{:?}", proof.text);
                    }) {
                        failures.push(error);
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} valid merges refused:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn preamble_prose_keeps_its_body_row_through_merge_and_saves() {
    let _guard = crate::integration_lock();
    for (org, ending) in [(false, "\n"), (false, "\r\n"), (true, "\n"), (true, "\r\n")] {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("pages")).unwrap();
        let ext = if org { "org" } else { "md" };
        let source = format!("pages/src.{ext}");
        let target = format!("pages/dst.{ext}");
        let (source_text, target_text) = if org {
            (
                "#+title: src\n{{query [[A]]}}\n* source\n",
                "#+alias: Kept\ntarget prose\n* target\n",
            )
        } else {
            (
                "title:: src\n{{query [[A]]}}\n- source\n",
                "alias:: Kept\ntarget prose\n- target\n",
            )
        };
        fs::write(dir.path().join(&source), source_text.replace('\n', ending)).unwrap();
        fs::write(dir.path().join(&target), target_text.replace('\n', ending)).unwrap();
        let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
        let host = crate::test_host(&store);
        pages::merge_pages(&store, &host, &source, &target).unwrap();
        let id = tine_names::PageId::from(target.as_str());
        let bytes = fs::read_to_string(dir.path().join(&target)).unwrap();
        // Both models are LF-canonical (REG-ORG-CRLF-EMPTY-HEADLINE); the
        // file keeps its own endings.
        let raw = |s: &str| s.to_owned();
        assert!(
            bytes.contains(&format!("target prose{ending}")),
            "{bytes:?}"
        );
        assert!(
            bytes.contains(&format!("{{{{query [[A]]}}}}{ending}")),
            "{bytes:?}"
        );
        for _ in 0..2 {
            let loaded = store.page(&id).unwrap();
            assert_eq!(loaded.doc.blocks[0].raw, raw("target prose"));
            assert_eq!(loaded.doc.blocks[1].raw, raw("target"));
            assert_eq!(loaded.doc.blocks[3].raw, raw("{{query [[A]]}}"));
            assert_eq!(loaded.doc.blocks[4].raw, raw("source"));
            assert_eq!(loaded.doc.blocks.len(), 5);
            crate::test_host_writer::save_on(
                &host,
                &store,
                tine_store::EditKind::SaveBlock,
                &id,
                tine_store::SaveBase::Existing(loaded.rev),
                &loaded.doc,
            )
            .unwrap();
            assert_eq!(fs::read_to_string(dir.path().join(&target)).unwrap(), bytes);
        }
        drop(host);
        drop(store);
        let reopened = Store::open(dir.path(), Default::default()).unwrap().0;
        assert_eq!(
            reopened.page(&id).unwrap().doc.blocks[3].raw,
            raw("{{query [[A]]}}")
        );
    }
}

#[test]
fn inert_leftover_survives_two_guarded_saves_and_reopen() {
    let _guard = crate::integration_lock();
    for (org, ending) in [(false, "\n"), (false, "\r\n"), (true, "\n"), (true, "\r\n")] {
        for headerless in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            fs::create_dir(dir.path().join("pages")).unwrap();
            let ext = if org { "org" } else { "md" };
            let source = format!("pages/src.{ext}");
            let target = format!("pages/dst.{ext}");
            fs::write(
                dir.path().join(&source),
                (if org {
                    "#+title: src\n"
                } else {
                    "title:: src\n"
                })
                .replace('\n', ending),
            )
            .unwrap();
            fs::write(
                dir.path().join(&target),
                (if headerless {
                    if org {
                        "* kept\n"
                    } else {
                        "- kept\n"
                    }
                } else {
                    ""
                })
                .replace('\n', ending),
            )
            .unwrap();
            let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
            let host = crate::test_host(&store);
            pages::merge_pages(&store, &host, &source, &target).unwrap();
            let id = store
                .as_page(
                    &store
                        .file_id(tine_store::Area::Pages, &format!("dst.{ext}"))
                        .unwrap(),
                )
                .unwrap();
            if headerless {
                let mut loaded = store.page(&id).unwrap();
                loaded.doc.blocks.remove(0);
                crate::test_host_writer::save_on(
                    &host,
                    &store,
                    tine_store::EditKind::DeleteBlocks,
                    &id,
                    tine_store::SaveBase::Existing(loaded.rev),
                    &loaded.doc,
                )
                .unwrap();
            }
            let bytes = fs::read_to_string(dir.path().join(&target)).unwrap();
            for _ in 0..2 {
                let loaded = store.page(&id).unwrap();
                crate::test_host_writer::save_on(
                    &host,
                    &store,
                    tine_store::EditKind::SaveBlock,
                    &id,
                    tine_store::SaveBase::Existing(loaded.rev),
                    &loaded.doc,
                )
                .unwrap();
                assert_eq!(fs::read_to_string(dir.path().join(&target)).unwrap(), bytes);
                assert_eq!(store.page(&id).unwrap().doc.name, "dst");
            }
            drop(host);
            drop(store);
            let reopened = Store::open(dir.path(), Default::default()).unwrap().0;
            assert_eq!(reopened.page(&id).unwrap().doc.name, "dst");
        }
    }
}

#[test]
fn tag_alias_name_cuts_keep_hash_and_existing_wrappers() {
    let _guard = crate::integration_lock();
    for org in [false, true] {
        for token in ["#src", "#[[src]]"] {
            for destination in ["dst", "two words"] {
                for target_alias in [false, true] {
                    let (key, bullet) = if org {
                        ("#+alias: ", "*")
                    } else {
                        ("alias:: ", "-")
                    };
                    let alias = format!("{key}{token}\n");
                    let source = format!(
                        "{}{bullet} source\n",
                        if target_alias { "" } else { &alias }
                    );
                    let target = format!(
                        "{}{bullet} target\n",
                        if target_alias { &alias } else { "" }
                    );
                    let dir = tempfile::tempdir().unwrap();
                    fs::create_dir(dir.path().join("pages")).unwrap();
                    let ext = if org { "org" } else { "md" };
                    let source_path = format!("pages/src.{ext}");
                    let target_path = format!("pages/{destination}.{ext}");
                    fs::write(dir.path().join(&source_path), &source).unwrap();
                    fs::write(dir.path().join(&target_path), &target).unwrap();
                    let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
                    let source_id = tine_names::PageId::from(source_path.as_str());
                    let target_id = tine_names::PageId::from(target_path.as_str());
                    let map = tine_names::rename::RenameMap::new([("src", destination)], None);
                    let proof = pages::merge_payload::propose(
                        &store.page(&target_id).unwrap().doc,
                        &target,
                        &store.page(&source_id).unwrap().doc,
                        &source,
                        &map,
                        org,
                        [tine_names::refs::RenameFormat::new(
                            "pages/Page.md",
                            tine_store::query_rename_macros(),
                        ); 2],
                    )
                    .unwrap();
                    let expected = if token.contains("[[") || destination.contains(' ') {
                        format!("#[[{destination}]]")
                    } else {
                        format!("#{destination}")
                    };
                    assert!(proof.text.contains(&expected), "{}", proof.text);
                    assert!(proof
                        .trace
                        .pieces
                        .iter()
                        .enumerate()
                        .any(|(id, p)| !p.editable && proof.trace.original(id).contains('#')));
                    proof
                        .trace
                        .check(&proof.text, &proof.trace.substitution)
                        .unwrap();
                    let host = crate::test_host(&store);
                    pages::rename_page_as(
                        &store,
                        &host,
                        "src",
                        destination,
                        None,
                        pages::RenameChoice::MergeInto(&target_path),
                        &[],
                        &[],
                    )
                    .unwrap();
                    assert_eq!(
                        fs::read_to_string(dir.path().join(&target_path)).unwrap(),
                        proof.text
                    );
                    assert!(!dir.path().join(&source_path).exists());
                    if let Ok(output) = std::env::var("CM_MERGE_ORACLE") {
                        let label = format!(
                            "tag-{org}-{target_alias}-{}-{}.json",
                            token.contains("[["),
                            destination.contains(' ')
                        );
                        fs::write(std::path::Path::new(&output).join(label), serde_json::to_vec(&serde_json::json!({"source":source,"target":target,"text": proof.text, "org": org,"renames":{"src":destination},"document":store.page(&target_id).unwrap().doc})).unwrap()).unwrap();
                    }
                }
            }
        }
    }
}

#[test]
fn survivor_first_root_headers_keep_native_save_closure() {
    let _guard = crate::integration_lock();
    // O6: a childless first-root `title::` already names the page on cold open
    // (matching save promotion), so promoting it into the preamble keeps the
    // survivor's name and stays stable under unchanged saves and reopen.
    for (target, expected_name) in [
        ("- title:: other\n", "other"),
        ("- alias:: Kept\n", "dst"),
        ("- alias:: Kept\n  - child\n", "dst"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("pages")).unwrap();
        fs::write(dir.path().join("pages/src.md"), "- source\n").unwrap();
        fs::write(dir.path().join("pages/dst.md"), target).unwrap();
        let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
        let host = crate::test_host(&store);
        pages::merge_pages(&store, &host, "pages/src.md", "pages/dst.md").unwrap();
        let id = tine_names::PageId::from("pages/dst.md");
        let bytes = fs::read_to_string(dir.path().join("pages/dst.md")).unwrap();
        for _ in 0..2 {
            let loaded = store.page(&id).unwrap();
            crate::test_host_writer::save_on(
                &host,
                &store,
                tine_store::EditKind::SaveBlock,
                &id,
                tine_store::SaveBase::Existing(loaded.rev),
                &loaded.doc,
            )
            .unwrap();
            assert_eq!(
                fs::read_to_string(dir.path().join("pages/dst.md")).unwrap(),
                bytes
            );
            assert_eq!(store.page(&id).unwrap().doc.name, expected_name);
        }
        drop(host);
        drop(store);
        assert_eq!(
            Store::open(dir.path(), Default::default())
                .unwrap()
                .0
                .page(&id)
                .unwrap()
                .doc
                .name,
            expected_name
        );
    }
}

fn merge(
    src: &str,
    dst: &str,
    org: bool,
    check: impl FnOnce(&str, &Store, &pages::merge_payload::MergeProposal),
) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("pages")).unwrap();
    let ext = if org { "org" } else { "md" };
    let source = format!("pages/src.{ext}");
    let target = format!("pages/dst.{ext}");
    fs::write(dir.path().join(&source), src).unwrap();
    fs::write(dir.path().join(&target), dst).unwrap();
    let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    let src_id = store
        .as_page(
            &store
                .file_id(tine_store::Area::Pages, &format!("src.{ext}"))
                .unwrap(),
        )
        .unwrap();
    let dst_id = store
        .as_page(
            &store
                .file_id(tine_store::Area::Pages, &format!("dst.{ext}"))
                .unwrap(),
        )
        .unwrap();
    let proposal = pages::merge_payload::propose(
        &store.page(&dst_id).unwrap().doc,
        dst,
        &store.page(&src_id).unwrap().doc,
        src,
        &Default::default(),
        org,
        [tine_names::refs::RenameFormat::new("pages/Page.md", tine_store::query_rename_macros());
            2],
    )
    .unwrap();
    proposal
        .trace
        .check(&proposal.text, &proposal.trace.substitution)
        .unwrap();
    pages::merge_pages(&store, &host, &source, &target).unwrap();
    assert!(!dir.path().join(source).exists());
    let text = fs::read_to_string(dir.path().join(target)).unwrap();
    assert_eq!(
        text, proposal.text,
        "the host writes the certified proposal"
    );
    if let Ok(output) = std::env::var("CM_MERGE_ORACLE") {
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        (src, dst, org).hash(&mut hash);
        let next_save = if !org && dst.is_empty() && src.starts_with("title::") {
            let loaded = store.page(&dst_id).unwrap();
            let mut tx = store.page_plan(Some(tine_store::EditKind::SaveBlock));
            tx.save_page(
                &[tine_store::EditKind::SaveBlock],
                &dst_id,
                tine_store::SaveBase::Existing(loaded.rev),
                &loaded.doc,
            );
            let operation = tx.plan().unwrap();
            operation
                .pages
                .iter()
                .find_map(|(id, effect, _)| match effect {
                    tine_engine::HostEffect::Write(bytes) if *id == dst_id => {
                        Some(String::from_utf8(bytes.to_vec()).unwrap())
                    }
                    _ => None,
                })
        } else {
            None
        };
        fs::write(
            std::path::Path::new(&output).join(format!("merge-{}.json", hash.finish())),
            serde_json::to_vec(
                &serde_json::json!({"source":src,"target":dst,"text":text,"org":org,"nextSave":next_save,"document":store.page(&dst_id).unwrap().doc}),
            )
            .unwrap(),
        )
        .unwrap();
    }
    check(&text, &store, &proposal);
}

#[test]
fn merge_preserves_equal_differing_title_unknown_and_blank_header_lines() {
    let _guard = crate::integration_lock();
    for (src, dst, protected) in [
        (
            "same:: equal\n- source\n",
            "same:: equal\n- target\n",
            "same:: equal",
        ),
        (
            "same:: two\n- source\n",
            "same:: one\n- target\n",
            "same:: two",
        ),
        (
            "title:: src\n- source\n",
            "title:: dst\n- target\n",
            "title:: src",
        ),
        (
            "unknown prose\nmalformed:::\n\n- source\n",
            "- target\n",
            "unknown prose",
        ),
    ] {
        merge(src, dst, false, |text, _, _| {
            assert!(text.starts_with(dst), "survivor bytes: {text:?}");
            let after = &text[dst.len()..];
            assert!(after.contains(protected), "lost {protected:?}: {text:?}");
            assert!(after.ends_with("- source\n"));
        });
    }
    // O6: "A blank line and a bare bullet are not leftover lines", so blank
    // header lines alone make no leftover block (P4: blank lines are free).
    merge("\n\n- source\n", "- target\n", false, |text, _, _| {
        assert_eq!(text, "- target\n- source\n");
    });
}

#[test]
fn merge_keeps_bodies_and_mixed_line_endings_verbatim() {
    let _guard = crate::integration_lock();
    for org in [false, true] {
        for (a, b) in [("\r\n", "\n"), ("\n", "\r\n")] {
            let (src, dst) = if org {
                (
                    format!("#+fresh: yes{a}* source{a}** child{a}"),
                    format!("#+title: dst{b}* target{b}** kept{b}"),
                )
            } else {
                (
                    format!("fresh:: yes{a}- source{a}\t- child{a}"),
                    format!("title:: dst{b}- target{b}    - kept{b}"),
                )
            };
            merge(&src, &dst, org, |text, store, _| {
                for bytes in [&src, &dst] {
                    for line in bytes.split_inclusive('\n') {
                        assert!(text.contains(line), "lost {line:?}: {text:?}");
                    }
                }
                let graph = store.whole_graph().unwrap();
                let id = graph
                    .resolve(&tine_names::persisted("dst", PageKind::Page))
                    .claimant()
                    .expect("missing survivor")
                    .clone();
                let page = store.page(&id).unwrap();
                assert_eq!(page.doc.blocks.len(), 2);
                assert_eq!(page.doc.blocks[0].children.len(), 1);
                assert_eq!(page.doc.blocks[1].children.len(), 1);
            });
        }
    }
}

#[test]
fn merge_empty_survivor_keeps_its_name_and_org_directives_are_nested() {
    let _guard = crate::integration_lock();
    for (src, dst, org) in [
        ("title:: src\n", "", false),
        (
            "#+TITLE: src\n#+CATEGORY: source\n* body\n",
            "#+TITLE: dst\n* kept\n",
            true,
        ),
    ] {
        merge(src, dst, org, |text, store, _| {
            assert_eq!(
                tine_names::page_title::page_title_from_preamble(
                    text,
                    if org { Format::Org } else { Format::Md }
                )
                .as_deref()
                .unwrap_or("dst"),
                "dst"
            );
            let graph = store.whole_graph().unwrap();
            assert!((graph.resolve(&tine_names::persisted("dst", PageKind::Page))).is_existing());
            if org {
                assert!(
                    text.contains("#+BEGIN_QUOTE\n#+TITLE: src\n#+END_QUOTE"),
                    "{text:?}"
                );
                assert!(text.contains("#+CATEGORY: source\n"));
            }
        });
    }
}

#[test]
fn indented_source_blocks_merge_at_their_original_outline_depths() {
    let _guard = crate::integration_lock();
    for eol in ["\n", "\r\n"] {
        for source in [
            "  - indented source\n",
            "  - source\n    continuation\n    - child\n  - sibling\n",
            "  - title:: src\n    - child\n  - source\n",
            "    - source\n      - child\n    - sibling\n",
            "\t- source\n\t  - child\n\t- sibling\n",
            "  - first\n- second\n    code\n",
            "  - first\n- second\n  ```\n    code\n  ```\n",
        ] {
            valid_merge(
                &source.replace('\n', eol),
                &format!("- target{eol}"),
                false,
                |_, _| {},
            )
            .unwrap();
        }
    }
}

#[test]
fn escaping_org_directives_refuse_without_partial_writes() {
    let _guard = crate::integration_lock();
    for (src, dst, org, reason) in [(
        "#+END_QUOTE: s\n#+title: src\n* source\n",
        "#+END_QUOTE: t\n#+title: dst\n* target\n",
        true,
        RealizationError::DirectiveEscape,
    )] {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("pages")).unwrap();
        let ext = if org { "org" } else { "md" };
        let a = format!("pages/src.{ext}");
        let b = format!("pages/dst.{ext}");
        fs::write(dir.path().join(&a), src).unwrap();
        fs::write(dir.path().join(&b), dst).unwrap();
        let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
        let host = crate::test_host(&store);
        let error = pages::merge_pages(&store, &host, &a, &b).unwrap_err();
        assert_eq!(
            error
                .get_ref()
                .unwrap()
                .downcast_ref::<MergeRefused>()
                .map(|refusal| &refusal.reason),
            Some(&reason)
        );
        let refusal = MergeRefused::of(&error).unwrap();
        assert_eq!(refusal.file, a);
        assert!(refusal.check_refused().is_none(), "{error}");
        assert!(error.to_string().contains("nothing was merged"), "{error}");
        assert!(!error.to_string().contains("bug in Tine"), "{error}");
        assert_eq!(fs::read_to_string(dir.path().join(a)).unwrap(), src);
        assert_eq!(fs::read_to_string(dir.path().join(b)).unwrap(), dst);
    }
}

#[test]
fn alias_union_uses_exact_spelling_and_protects_non_native_remainders() {
    let _guard = crate::integration_lock();
    for org in [false, true] {
        let (key, bullet) = if org {
            ("#+alias: ", "*")
        } else {
            ("alias:: ", "-")
        };
        // O6: no combined declaration leaves a leftover (the old ` a` row
        // kept its extra space there).
        for (source, target, active) in [
            ("b, c", "a, b", "a, b, c"),
            // O6: `x` reads as the kept `X` and is dropped.
            ("x", "X", "X"),
            ("b, b, c", "a, a, b", "a, b, c"),
            ("[[a, b]]", "kept", "kept, [[a, b]]"),
            ("[[a]]", "kept", "kept, [[a]]"),
            // O6/P4: the spacing of a combined declaration is its syntax.
            (" a", "kept", "kept, a"),
        ] {
            let src = format!("{key}{source}\n{bullet} source\n");
            let dst = format!("{key}{target}\n{bullet} target\n");
            merge(&src, &dst, org, |text, store, proof| {
                if source == "b, c" && target == "a, b" {
                    let consumed: Vec<_> = proof
                        .trace
                        .consumed
                        .iter()
                        .map(|id| proof.trace.original(*id))
                        .collect();
                    assert_eq!(
                        consumed,
                        vec![key, "b", ", ", "\n"],
                        "only the approved source syntax and duplicate member are consumed"
                    );
                }
                assert_eq!(
                    text,
                    format!("{key}{active}\n{bullet} target\n{bullet} source\n")
                );
                assert!(
                    proof.trace.output.iter().all(|p| match p {
                        tine_text::text_trace::Placement::Original(_) => true,
                        tine_text::text_trace::Placement::Insert(s) => s
                            .replace("#+BEGIN_QUOTE", "")
                            .replace("#+END_QUOTE", "")
                            .chars()
                            .all(|c| !c.is_alphanumeric()),
                    }),
                    "member names must be moved originals"
                );
                let graph = store.whole_graph().unwrap();
                let id = graph
                    .resolve(&tine_names::persisted("dst", PageKind::Page))
                    .claimant()
                    .unwrap()
                    .clone();
                let doc = store.page(&id).unwrap().doc;
                assert_eq!(doc.blocks.len(), 2);
                let names = tine_text::page_header::page_alias_spellings(
                    doc.pre_block.as_deref(),
                    doc.blocks.first().map(|b| b.raw.as_str()),
                    org,
                );
                for name in tine_text::property_refs::linkable_names(source, org) {
                    assert!(
                        names.iter().any(|n| tine_names::refs::same_page(n, &name)),
                        "{name}: {names:?}"
                    );
                }
            });
        }
    }
}

#[test]
fn org_quote_preserves_clashing_property_reference_occurrences() {
    let _guard = crate::integration_lock();
    // O6 `leftoverReference`, observed by Tine's reader: the clashing
    // directives keep their references (the link and each key) inside the
    // quote, so the merge is done and the leftover block still reads them.
    merge(
        "#+tags: [[x]]\n#+CATEGORY: source\n* source\n",
        "#+tags: [[y]]\n#+CATEGORY: target\n* target\n",
        true,
        |text, store, _| {
            assert!(text.contains("#+BEGIN_QUOTE\n#+tags: [[x]]\n#+CATEGORY: source\n#+END_QUOTE"));
            let graph = store.whole_graph().unwrap();
            let id = graph
                .resolve(&tine_names::persisted("dst", PageKind::Page))
                .claimant()
                .unwrap()
                .clone();
            let doc = store.page(&id).unwrap().doc;
            let block = tine_text::page_properties::property_projection(&doc.blocks[1].raw, true);
            for name in ["x", "category"] {
                assert!(
                    block
                        .projection()
                        .reference_source()
                        .explicit
                        .iter()
                        .any(|r| r.name == name),
                    "{name} stays a covered site"
                );
            }
        },
    );
}

#[test]
fn invalid_merge_certificate_refuses_before_the_survivor_or_source_changes() {
    let _guard = crate::integration_lock();
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("pages")).unwrap();
    let source = "- source\n";
    let target = "- target\n";
    fs::write(dir.path().join("pages/src.md"), source).unwrap();
    fs::write(dir.path().join("pages/dst.md"), target).unwrap();
    let store = Store::open(dir.path(), Default::default()).unwrap().0;
    let src = store
        .as_page(&store.file_id(tine_store::Area::Pages, "src.md").unwrap())
        .unwrap();
    let dst = store
        .as_page(&store.file_id(tine_store::Area::Pages, "dst.md").unwrap())
        .unwrap();
    let (_, src_rev) = store.read(&src.file(), None).unwrap();
    let (_, dst_rev) = store.read(&dst.file(), None).unwrap();
    let proof = pages::merge_payload::propose(
        &store.page(&dst).unwrap().doc,
        target,
        &store.page(&src).unwrap().doc,
        source,
        &Default::default(),
        false,
        [tine_names::refs::RenameFormat::new("pages/Page.md", tine_store::query_rename_macros());
            2],
    )
    .unwrap();
    for wrong_old in [false, true] {
        let mut trace = proof.trace.clone();
        if !wrong_old {
            trace.consumed.push(0);
        }
        let mut tx = store.page_plan(Some(tine_store::EditKind::InsertBlocks));
        tx.rewrite_refs_prepared(
            &[
                tine_store::EditKind::InsertBlocks,
                tine_store::EditKind::DeletePage,
            ],
            &dst,
            dst_rev.clone(),
            (
                if wrong_old {
                    "different".into()
                } else {
                    target.into()
                },
                proof.text.clone(),
            ),
            None,
            trace,
        );
        tx.trash(&src.file(), src_rev.clone(), tine_engine::TrashIf::Any);
        assert!(matches!(
            tx.plan(),
            Err(tine_store::Why::Refused(
                tine_store::Refusal::FileTextRealization { ref file, .. }
            )) if file.as_str() == dst.as_str()
        ));
        assert_eq!(
            fs::read_to_string(dir.path().join("pages/src.md")).unwrap(),
            source
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("pages/dst.md")).unwrap(),
            target
        );
    }
}

#[test]
fn first_root_headers_and_source_heading_style_are_realized_from_original_bytes() {
    let _guard = crate::integration_lock();
    for (source, target) in [
        ("- alias:: Former\n- source\n", "- alias:: Kept\n- target\n"),
        ("alias:: Former\n- source\n", "- alias:: Kept\n- target\n"),
        (
            "alias:: Former\n- source\n",
            "- alias:: Kept\n  - child\n- target\n",
        ),
        ("- alias:: Former\n- source\n", "- target\n"),
    ] {
        merge(source, target, false, |text, store, proof| {
            assert!(text.contains("- source\n"));
            if target.starts_with("- alias") {
                let expected = if target.contains("child") {
                    "- alias:: Kept, Former\n"
                } else {
                    "alias:: Kept, Former\n"
                };
                assert!(text.starts_with(expected), "{text:?}");
            }
            let graph = store.whole_graph().unwrap();
            for alias in ["Former", "Kept"]
                .into_iter()
                .filter(|a| *a != "Kept" || target.contains("Kept"))
            {
                assert!((graph.resolve(&tine_names::persisted(alias, PageKind::Page))).is_alias());
            }
            assert!(proof.origins.iter().all(|o| !o.is_empty()));
        });
    }
    merge("# source\n", "- target\n", false, |text, _, _| {
        assert_eq!(text, "- target\n# source\n")
    });
}

#[test]
fn alias_looking_examples_are_protected_in_both_formats() {
    let _guard = crate::integration_lock();
    for (source, target, org) in [
        (
            "```\nalias:: example\n```\n- source\n",
            "alias:: kept\n- target\n",
            false,
        ),
        (
            "#+BEGIN_EXAMPLE\n#+alias: example\n#+END_EXAMPLE\n* source\n",
            "#+alias: kept\n* target\n",
            true,
        ),
    ] {
        for ending in ["\n", "\r\n"] {
            let source = source.replace('\n', ending);
            let target = target.replace('\n', ending);
            merge(&source, &target, org, |text, _, proof| {
                assert!(text.contains("example"));
                assert!(proof.trace.consumed.is_empty());
                assert!(text.starts_with(target.split_inclusive('\n').next().unwrap()));
            });
        }
    }
}

#[test]
fn org_title_after_a_clashing_directive_stays_inside_the_leftover_quote() {
    let _guard = crate::integration_lock();
    // A title carries no reference, so it stays inside the quote; prose
    // before it is the source's opening text, its own block after the quote
    // (REG-CM-ORG-TEXT-BETWEEN-DIRECTIVES).
    merge(
        "free text\n#+TITLE: src\n* source\n",
        "#+TITLE: dst\n#+CATEGORY: target\n* target\n",
        true,
        |text, _, _| {
            assert_eq!(text,"#+TITLE: dst\n#+CATEGORY: target\n* target\n*\n#+BEGIN_QUOTE\n#+TITLE: src\n#+END_QUOTE\n* free text\n* source\n");
        },
    );
    // A clashing directive before the title: both stay in the quote, in order.
    merge(
        "#+CATEGORY: source\n#+TITLE: src\n* source\n",
        "#+TITLE: dst\n#+CATEGORY: target\n* target\n",
        true,
        |text, _, _| {
            assert_eq!(text,"#+TITLE: dst\n#+CATEGORY: target\n* target\n*\n#+BEGIN_QUOTE\n#+CATEGORY: source\n#+TITLE: src\n#+END_QUOTE\n* source\n");
        },
    );
}

/// Org pages whose page properties sit in a head `:PROPERTIES:` drawer
/// (REG-CM-MERGE-ORG-DRAWER), for each line ending: (source, target, header
/// aliases, header property keys, exact survivor bytes when pinned). Shared
/// with the Native15c admission test.
pub(crate) fn org_drawer_cases(
    e: &str,
) -> Vec<(
    String,
    String,
    Vec<&'static str>,
    Vec<&'static str>,
    Option<String>,
)> {
    let drawer = |entries: &[&str]| {
        let mut text = format!(":PROPERTIES:{e}");
        for entry in entries {
            text.push_str(&format!("{entry}{e}"));
        }
        text + &format!(":END:{e}")
    };
    let src = format!("* source{e}");
    let dst = format!("* target{e}");
    vec![
        // The review's F1 witness: a target drawer alias, a headerless source.
        (
            src.clone(),
            drawer(&[":ALIAS: b"]) + &dst,
            vec!["b"],
            vec!["alias"],
            Some(drawer(&[":ALIAS: b"]) + &dst + &src),
        ),
        // A target drawer alias takes a source directive's member.
        (
            format!("#+alias: a{e}{src}"),
            drawer(&[":ALIAS: b"]) + &dst,
            vec!["b", "a"],
            vec!["alias"],
            None,
        ),
        // The review's F2 witnesses: a source drawer joins the target header
        // with a fresh container; with no leftover lines there is no
        // leftover block (O6; the empty quote of the old rule is gone).
        (
            drawer(&[":TYPE: x"]) + &src,
            dst.clone(),
            vec![],
            vec!["type"],
            Some(drawer(&[":TYPE: x"]) + &dst + &src),
        ),
        (
            drawer(&[":ALIAS: a"]) + &src,
            dst.clone(),
            vec!["a"],
            vec!["alias"],
            Some(drawer(&[":ALIAS: a"]) + &dst + &src),
        ),
        // Both drawers, nonclashing: the source container follows the target's.
        (
            drawer(&[":TYPE: x", ":ALIAS: a"]) + &src,
            drawer(&[":ALIAS: b"]) + &dst,
            vec!["b", "a"],
            vec!["alias", "type"],
            None,
        ),
        // Both drawers, the source title clashing with nothing it may replace:
        // it is leftover text; its other entry joins.
        (
            drawer(&[":TITLE: src", ":TAGS: t"]) + &src,
            drawer(&[":TYPE: y"]) + &dst,
            vec![],
            vec!["type", "tags"],
            None,
        ),
        // A source drawer before target directives keeps every property
        // readable by Logseq too (the drawer comes first).
        (
            drawer(&[":TYPE: x"]) + &format!("#+alias: a{e}{src}"),
            format!("#+tags: t{e}{dst}"),
            vec!["a"],
            vec!["type", "tags", "alias"],
            None,
        ),
        // A target drawer and directive take a source directive.
        (
            format!("#+type: x{e}{src}"),
            drawer(&[":ALIAS: b"]) + &format!("#+tags: t{e}{dst}"),
            vec!["b"],
            vec!["alias", "tags", "type"],
            None,
        ),
        // Two source drawers, one empty.
        (
            drawer(&[":TYPE: x"]) + &drawer(&[]) + &src,
            dst.clone(),
            vec![],
            vec!["type"],
            None,
        ),
        // An empty drawer on either side.
        (src.clone(), drawer(&[]) + &dst, vec![], vec![], None),
        (drawer(&[]) + &src, dst.clone(), vec![], vec![], None),
    ]
}

fn header_keys(doc: &tine_index::model::PageDto) -> Vec<String> {
    let mut keys: Vec<_> = tine_text::page_header::page_header_text(
        doc.pre_block.as_deref(),
        doc.blocks.first().map(|b| b.raw.as_str()),
    )
    .into_iter()
    .flat_map(|header| tine_text::page_header::page_property_lines(header, true))
    .map(|(k, _)| k)
    .collect();
    keys.sort();
    keys
}

/// A valid Org page with a head drawer merges (REG-CM-MERGE-ORG-DRAWER): the
/// merger reads, places and checks page properties through the parser's one
/// view, so drawer entries count as page properties on both sides.
#[test]
fn valid_merge_reads_org_head_drawers_as_page_properties() {
    let _guard = crate::integration_lock();
    let mut failures = Vec::new();
    for e in ["\n", "\r\n", "\r"] {
        for (src, dst, aliases, keys, exact) in org_drawer_cases(e) {
            let mut keys: Vec<String> = keys.into_iter().map(String::from).collect();
            keys.sort();
            let result = valid_merge(&src, &dst, true, |doc, proof| {
                assert_eq!(header_aliases(doc, true), aliases, "{src:?} into {dst:?}");
                assert_eq!(header_keys(doc), keys, "{src:?} into {dst:?}");
                if let Some(exact) = &exact {
                    assert_eq!(&proof.text, exact);
                }
            });
            if let Err(error) = result {
                failures.push(error);
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// O6: a clashing drawer entry is a leftover line, its own line inside the
/// quote, where a property line keeps none of its references (its key is
/// one): refused (`leftoverReference`). Drawer aliases unite, and a drawer
/// whose entries all join or unite leaves no frame behind.
#[test]
fn round15k_org_drawer_remnants_and_selected_prefixes_are_admitted() {
    let _guard = crate::integration_lock();
    let drawer = |entry: &str| format!(":PROPERTIES:\n{entry}\n:END:\n");
    for (src, dst) in [
        (
            drawer(":TYPE: x") + "* source\n",
            drawer(":TYPE: y") + "* target\n",
        ),
        (
            drawer(":TYPE: y") + "* source\n",
            drawer(":TYPE: y") + "* target\n",
        ),
        (
            drawer(":TYPE: x") + "* source\n",
            "#+type: y\n* target\n".to_string(),
        ),
    ] {
        let reason = valid_merge(&src, &dst, true, |_, _| {}).unwrap_err();
        assert!(reason.ends_with("HiddenOccurrence"), "{reason}");
    }
    for (src, dst) in [
        (
            drawer(":ALIAS: #[[a]], b") + "* source\n",
            "#+alias: a\n* target\n".to_string(),
        ),
        (
            "* source\n".to_string(),
            drawer(":ALIAS: a, a") + "* target\n",
        ),
        // The following title retains its directive interpretation.
        (
            drawer(":ALIAS: c d") + "#+title: src\n* source\n",
            drawer(":TAGS: t") + "* target\n",
        ),
        (
            ":PROPERTIES:\n:END:\n#+title: src\n* source\n".to_string(),
            "#+alias: x\n* target\n".to_string(),
        ),
    ] {
        valid_merge(&src, &dst, true, |_, _| {}).unwrap();
    }
}

/// Graph with `files` in `pages/`, a host, and a snapshot check that every
/// file is byte-for-byte unchanged and still opens.
fn unchanged_after(
    files: &[(&str, String)],
    operation: impl FnOnce(&Arc<Store>, &tine_pagehost::PageHost) -> std::io::Result<()>,
) -> std::io::Error {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("pages")).unwrap();
    for (name, text) in files {
        fs::write(dir.path().join("pages").join(name), text).unwrap();
    }
    let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    let ids: Vec<_> = files
        .iter()
        .map(|(name, _)| tine_names::PageId::from(format!("pages/{name}").as_str()))
        .collect();
    for id in &ids {
        store.page(id).expect("every input page opens");
    }
    let error = operation(&store, &host).expect_err("an output the store cannot open is refused");
    // A host operation that could not confirm in time keeps running: wait
    // for it to publish or give up, then restart and look.
    let changed = || {
        files.iter().any(|(name, text)| {
            fs::read(dir.path().join("pages").join(name))
                .ok()
                .as_deref()
                != Some(text.as_bytes())
        })
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(600);
    while error.kind() == std::io::ErrorKind::TimedOut
        && !changed()
        && std::time::Instant::now() < deadline
    {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    drop(host);
    drop(store);
    let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    for ((name, text), id) in files.iter().zip(&ids) {
        let now = fs::read(dir.path().join("pages").join(name)).unwrap_or_default();
        assert!(
            now == text.as_bytes(),
            "{name} changed ({} bytes): {error}",
            now.len()
        );
        store.page(id).expect("every page still opens");
    }
    let mut paths: Vec<_> = fs::read_dir(dir.path().join("pages"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    let mut expected_paths: Vec<_> = files.iter().map(|(name, _)| name.to_string()).collect();
    paths.sort();
    expected_paths.sort();
    assert_eq!(paths, expected_paths, "a refusal creates no new page file");
    drop(host);
    error
}

#[test]
fn a_merge_never_publishes_a_survivor_the_store_cannot_open() {
    let _guard = crate::integration_lock();
    // Each page opens; together they exceed the page size limit.
    let half = tine_store::PARSE_INPUT_MAX_BYTES as usize / 2 + 1024;
    let page = |name: &str| format!("- {name} {}\n", "x".repeat(half));
    let files = [("src.md", page("source")), ("dst.md", page("target"))];
    let error = unchanged_after(&files, |store, host| {
        pages::merge_pages(store, host, "pages/src.md", "pages/dst.md")
    });
    assert!(error.to_string().contains("64 MiB limit"), "{error}");
    let error = unchanged_after(&files, |store, host| {
        pages::rename_page_as(
            store,
            host,
            "src",
            "dst",
            None,
            pages::RenameChoice::MergeInto("pages/dst.md"),
            &[],
            &[],
        )
        .map(drop)
    });
    assert!(error.to_string().contains("64 MiB limit"), "{error}");
}

#[test]
fn a_rename_never_publishes_a_page_the_store_cannot_open() {
    let _guard = crate::integration_lock();
    // A rename's growth carries a page across the size limit: a referrer
    // (rewritten in place) and the renamed page itself (moved and rewritten).
    let long = "n".repeat(200);
    let refs = "[[a]] ".repeat(64);
    let filler = |used: usize| "x".repeat(tine_store::PARSE_INPUT_MAX_BYTES as usize - used - 16);
    let body = format!("- {refs}\n- ");
    let referrer = format!("{body}{}\n", filler(body.len()));
    for files in [
        vec![("a.md", "- a\n".to_string()), ("r.md", referrer.clone())],
        vec![("a.md", referrer)],
    ] {
        let error = unchanged_after(&files, |store, host| {
            pages::rename_page_expected(store, host, "a", &long, None)
        });
        assert!(error.to_string().contains("64 MiB limit"), "{error}");
    }
}

/// Markdown decodes a backslash before ASCII punctuation in a plain alias
/// member (`C\#` is the alias `C#`); Org keeps the backslash. A member moves
/// with its own bytes, escapes included. Equal decoded names use the first
/// spelling; physically different later spellings retain native block owners.
#[test]
fn escaped_alias_members_move_with_their_bytes() {
    let _guard = crate::integration_lock();
    let punctuation: String = (b'!'..=b'~')
        .filter(u8::is_ascii_punctuation)
        .map(char::from)
        .collect();
    let mut cases: Vec<(String, String, String, Vec<String>)> = vec![
        (
            "C\\#".into(),
            "kept".into(),
            "kept, C\\#".into(),
            vec!["kept".into(), "C#".into()],
        ),
        (
            "foo\\*bar".into(),
            "kept".into(),
            "kept, foo\\*bar".into(),
            vec!["kept".into(), "foo*bar".into()],
        ),
        (
            "\\#x, a\\[b".into(),
            "C\\#".into(),
            "C\\#, \\#x, a\\[b".into(),
            vec!["C#".into(), "#x".into(), "a[b".into()],
        ),
        (
            "C\\#, b".into(),
            "C\\#".into(),
            "C\\#, b".into(),
            vec!["C#".into(), "b".into()],
        ),
        (
            "b".into(),
            "x\\\\, C\\#, C\\#".into(),
            "x\\\\, C\\#, b".into(),
            vec!["x\\".into(), "C#".into(), "b".into()],
        ),
        // Equal decoded names retain only the first active spelling.
        ("C\\#".into(), "C#".into(), "C#".into(), vec!["C#".into()]),
    ];
    let mut other = Vec::new();
    for c in punctuation.chars() {
        // Only where the parser reads one decoded plain member.
        let member = format!("p\\{c}q");
        if tine_text::property_refs::linkable_names(&member, false) != [format!("p{c}q")] {
            other.push(member);
            continue;
        }
        cases.push((
            format!("p\\{c}q"),
            "kept".into(),
            format!("kept, p\\{c}q"),
            vec!["kept".into(), format!("p{c}q")],
        ));
    }
    let mut failures = Vec::new();
    for (source, target, field, aliases) in &cases {
        let src = format!("alias:: {source}\n- source\n");
        let dst = format!("alias:: {target}\n- target\n");
        let result = valid_merge(&src, &dst, false, |doc, proof| {
            assert!(
                proof.text.starts_with(&format!("alias:: {field}\n")),
                "{source:?} into {target:?}: {:?}",
                proof.text
            );
            assert_eq!(
                &header_aliases(doc, false),
                aliases,
                "{source:?} into {target:?}"
            );
        });
        if let Err(error) = result {
            failures.push(error);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    // A decoded separator splits the member (OG splits the decoded text).
    assert_eq!(
        other,
        ["p\\,q"],
        "escapes the parser does not read as one member"
    );
    // Org keeps the backslash: the same bytes are the name.
    valid_merge(
        "#+alias: C\\#\n* source\n",
        "#+alias: kept\n* target\n",
        true,
        |doc, proof| {
            assert!(
                proof.text.starts_with("#+alias: kept, C\\#\n"),
                "{:?}",
                proof.text
            );
            assert_eq!(header_aliases(doc, true), ["kept", "C\\#"]);
        },
    )
    .unwrap();
}

/// Review r6 F1: a case-only namespace rename (`Old` to `old`) reaches a child
/// whose title holds a reference already spelled the new way. The rename
/// succeeds and rewrites the child's title prefix, in Markdown and Org.
#[test]
fn a_case_only_namespace_rename_keeps_a_self_spelled_reference_in_a_child_title() {
    let _guard = crate::integration_lock();
    for (child, text, want) in [
        (
            "Old___c.md",
            "title:: Old/[[old]]\n- body\n",
            "title:: old/[[old]]\n",
        ),
        (
            "Old___c.org",
            "#+TITLE: Old/[[old]]\n* body\n",
            "#+TITLE: old/[[old]]\n",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let pages_dir = dir.path().join("pages");
        fs::create_dir(&pages_dir).unwrap();
        fs::write(pages_dir.join("Old.md"), "- a\n").unwrap();
        fs::write(pages_dir.join(child), text).unwrap();
        let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
        let host = crate::test_host(&store);
        pages::rename_page_expected(&store, &host, "Old", "old", None)
            .unwrap_or_else(|e| panic!("{child}: {e}"));
        let written: Vec<String> = fs::read_dir(&pages_dir)
            .unwrap()
            .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
            .collect();
        assert!(
            written.iter().any(|t| t.starts_with(want)),
            "{child}: {written:?}"
        );
    }
}

/// Rename (or merge) `Old` with a namespace child `Old___c` whose title is
/// `title`, through the real host path. Returns the files on disk afterwards,
/// or the refusal (and then asserts nothing was written).
fn rename_with_titled_child(
    new: &str,
    title: &str,
    org: bool,
    merge: bool,
) -> Result<(tempfile::TempDir, Vec<(String, String)>), String> {
    let (ext, key, bullet) = if org {
        ("org", "#+TITLE: ", "*")
    } else {
        ("md", "title:: ", "-")
    };
    let dir = tempfile::tempdir().unwrap();
    let pages_dir = dir.path().join("pages");
    fs::create_dir(&pages_dir).unwrap();
    fs::write(
        pages_dir.join(format!("Old.{ext}")),
        format!("{bullet} a\n"),
    )
    .unwrap();
    if merge {
        fs::write(
            pages_dir.join(format!("{new}.{ext}")),
            format!("{bullet} n\n"),
        )
        .unwrap();
    }
    let child = format!("{key}{title}\n{bullet} body\n");
    fs::write(pages_dir.join(format!("Old___c.{ext}")), &child).unwrap();
    let files = |dir: &std::path::Path| {
        let mut files: Vec<_> = fs::read_dir(dir.join("pages"))
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                let name = e.file_name().to_string_lossy().into_owned();
                (name, fs::read_to_string(e.path()).unwrap())
            })
            .collect();
        files.sort();
        files
    };
    let before = files(dir.path());
    let store = Arc::new(Store::open(dir.path(), Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    let into = format!("pages/{new}.{ext}");
    let result = pages::rename_or_merge_page(
        &store,
        &host,
        "Old",
        new,
        None,
        merge.then_some(into.as_str()),
        &[],
        None,
    );
    if let Err(error) = result {
        assert_eq!(files(dir.path()), before, "a refused rename writes nothing");
        let reason = MergeRefused::of(&error).map_or_else(
            || error.to_string(),
            |refusal| match &refusal.reason {
                RealizationError::Trace(reason) => reason.to_string(),
                reason => reason.to_string(),
            },
        );
        return Err(reason);
    }
    let after = files(dir.path());
    Ok((dir, after))
}

/// The child's file after the rename: its bytes and effective title, after
/// a guarded save and again after reopening the graph.
fn renamed_child(
    dir: &std::path::Path,
    files: &[(String, String)],
    root: &str,
) -> (String, String) {
    let (name, bytes) = files
        .iter()
        .find(|(name, _)| !name.starts_with(&format!("{root}.")))
        .unwrap()
        .clone();
    let id = tine_names::PageId::from(format!("pages/{name}").as_str());
    let store = Arc::new(Store::open(dir, Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    let loaded = store.page(&id).unwrap();
    let title = loaded.doc.title.clone();
    crate::test_host_writer::save_on(
        &host,
        &store,
        tine_store::EditKind::SaveBlock,
        &id,
        tine_store::SaveBase::Existing(loaded.rev),
        &loaded.doc,
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("pages").join(&name)).unwrap(),
        bytes
    );
    drop(host);
    drop(store);
    let reopened = Store::open(dir, Default::default()).unwrap().0;
    assert_eq!(reopened.page(&id).unwrap().doc.title, title);
    (bytes, title)
}

/// Review r6 F1 and r7 F1 (one family): a rename rewrites a namespace
/// child's title, whose bytes also hold references to the renamed page. The
/// title is one edit (the new identity with its references rebound), so a
/// valid case-only rename is never refused for overlapping title edits, in
/// Markdown and Org, whatever spelling the inner references have.
#[test]
fn a_case_only_rename_rebinds_references_inside_a_child_title() {
    let _guard = crate::integration_lock();
    for org in [false, true] {
        for (title, want) in [
            ("Old/[[old]]", "old/[[old]]"),
            ("Old/[[Old]]", "old/[[old]]"),
            ("Old/[[Old]] [[OLD]]", "old/[[old]] [[old]]"),
            ("Old/[[Old]] and [[Other]]", "old/[[old]] and [[Other]]"),
        ] {
            let (dir, files) = rename_with_titled_child("old", title, org, false)
                .unwrap_or_else(|e| panic!("org={org} {title}: {e}"));
            let (bytes, effective) = renamed_child(dir.path(), &files, "old");
            let key = if org { "#+TITLE: " } else { "title:: " };
            let bullet = if org { "*" } else { "-" };
            assert_eq!(
                bytes,
                format!("{key}{want}\n{bullet} body\n"),
                "org={org} {title}"
            );
            assert_eq!(effective, want, "org={org} {title}");
        }
    }
}

/// The same family where the rename is not case-only: references inside the
/// child's title that do not name the renamed page are kept, and the title's
/// namespace prefix follows, through rename and merge (Markdown and Org).
#[test]
fn a_rename_or_merge_keeps_other_references_inside_a_child_title() {
    let _guard = crate::integration_lock();
    for org in [false, true] {
        for merge in [false, true] {
            let (dir, files) = rename_with_titled_child("New", "Old/[[New]] [[X]]", org, merge)
                .unwrap_or_else(|e| panic!("org={org} merge={merge}: {e}"));
            let (_, effective) = renamed_child(dir.path(), &files, "New");
            assert_eq!(effective, "New/[[New]] [[X]]", "org={org} merge={merge}");
        }
    }
}

/// Pending model question (receipt cm-b4-fix6, Q-TITLE): renaming `Old` to
/// `New` with a child titled `Old/[[Old]]` has no image meeting both the
/// identity law (`New/[[Old]]`) and the reference law (`[[New]]`). Until the
/// model rules, rename and merge refuse before any write (asserted inside
/// the helper), in Markdown and Org.
#[test]
fn a_rename_whose_child_title_cannot_hold_both_laws_refuses_before_writing() {
    let _guard = crate::integration_lock();
    for org in [false, true] {
        for merge in [false, true] {
            for title in ["Old/[[Old]]", "Old/[[X]] [[Old]]"] {
                let refused = rename_with_titled_child("New", title, org, merge);
                assert!(refused.is_err(), "org={org} merge={merge} {title}");
            }
        }
    }
}

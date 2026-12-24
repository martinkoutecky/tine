use super::*;

/// GH #908: all CLI read verbs share the app's graph-text scope, including
/// the indexes and memoized answers restored from a headless checkpoint.
#[test]
fn cli_reads_ignore_logseq_backups_cold_and_from_checkpoint() {
    use tine_store::{CheckpointWrite, OpenOptions, WatchMode};

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("graph");
    let app_data = dir.path().join("app");
    let checkpoint = app_data.join("launch.bin");
    std::fs::create_dir_all(&app_data).unwrap();
    let old = std::time::SystemTime::now() - Duration::from_secs(3600);
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(old)
            .unwrap();
    };
    write("logseq/config.edn", "{:file/name-format :triple-lowbar}\n");
    write("pages/anchor.md", &format!("- anchor\n  id:: {UUID}\n"));
    let body = format!("- #travel foo [[anchor]] (({UUID}))\n");
    write("journals/2026_01_15.md", &body);
    let excluded = [
        "logseq/bak/journals/2024_07_07/2026-11-07T18_06_21.481Z.android.md",
        "logseq/version-files/journals/versioned.md",
        "logseq/.recycle/recycled.md",
        "logseq/.tine-trash/pages/trashed.md",
        ".recycle/recycled-at-root.md",
        "pages/.tine-trash/nested-trash.md",
    ];
    let mut backup_ids = Vec::new();
    for (index, path) in excluded.iter().enumerate() {
        let id = format!("aaaaaaaa-0000-4000-8000-{index:012}");
        write(
            path,
            &format!("title:: backup-only/{index}\n\n{body}  id:: {id}\n"),
        );
        backup_ids.push(id);
    }

    for warm in [false, true] {
        let store = Arc::new(
            Store::open(
                &root,
                OpenOptions {
                    watch: WatchMode::Poll,
                    launch_checkpoint: Some(checkpoint.clone()),
                    ..Default::default()
                },
            )
            .unwrap()
            .0,
        );
        store.view(tine_store::Purpose::Lookup).unwrap();
        if warm {
            assert_eq!(
                store.diagnostics()["checkpoint"]["load"]["outcome"],
                "loaded",
                "the second pass must actually restore the checkpoint"
            );
        }
        let slot = GraphSlot::new(store.clone(), root.canonicalize().unwrap());
        *slot.host.write().unwrap() =
            PageHostSlot::Running(PageHost::start_for_tests(&store, &app_data).unwrap());
        let journal = verb(&slot, "journal", json!({"date":"2026-01-15"})).unwrap();
        assert_eq!(journal["id"], "journals/2026_01_15.md");
        let journal_name = journal["page"]["name"].as_str().unwrap();
        let live = verb(&slot, "page.show", json!({"name":journal_name})).unwrap();
        assert_eq!(live["id"], journal["id"]);
        assert!(verb(&slot, "block.show", json!({"uuid":UUID})).is_ok());
        for (index, id) in backup_ids.iter().enumerate() {
            assert_eq!(
                error_code(verb(&slot, "block.show", json!({"uuid":id}))).0,
                "not-found"
            );
            assert_eq!(
                error_code(verb(
                    &slot,
                    "page.show",
                    json!({"name":format!("backup-only/{index}")})
                ))
                .0,
                "not-found"
            );
        }
        let pages = verb(&slot, "pages", Value::Null).unwrap();
        assert_eq!(pages["pages"].as_array().unwrap().len(), 2, "{pages}");
        let namespace = verb(&slot, "pages", json!({"namespace":"backup-only"})).unwrap();
        assert!(namespace["pages"].as_array().unwrap().is_empty());
        for (name, args) in [
            ("query", json!({"text":"[[travel]]"})),
            ("refs", json!({"target":"anchor"})),
            ("refs", json!({"target":UUID,"block":true})),
        ] {
            let answer = verb(&slot, name, args).unwrap();
            let groups = answer["groups"].as_array().unwrap();
            assert_eq!(groups.len(), 1, "{name}: {answer}");
            assert_eq!(groups[0]["page"], journal_name);
            let mut text = String::new();
            tine_owner::terminal::render(&answer, &mut text, super::super::english_shell_text);
            assert!(text.contains("#travel foo"), "{name}: {text}");
            assert!(!text.contains("backup-only"), "{name}: {text}");
        }
        let search = verb(&slot, "search", json!({"text":"foo"})).unwrap();
        assert_eq!(search["hits"].as_array().unwrap().len(), 1, "{search}");
        let absent = verb(&slot, "search", json!({"text":"backup-only"})).unwrap();
        assert!(absent["hits"].as_array().unwrap().is_empty(), "{absent}");
        assert!(matches!(
            store.write_checkpoint_now(),
            Some(CheckpointWrite::Written { .. })
        ));
        drop(slot);
        store.close();
    }
}

#[test]
fn journal_command_requires_four_digits_for_the_default_year_field() {
    let graph = Graph::seeded(
        Default::default(),
        &[("journals/0026_11_02.md", "- year 26\n")],
    );
    let slot = graph.slot();
    let journal = |date| verb(&slot, "journal", json!({ "date": date }));
    assert_eq!(
        journal("0026-11-02").unwrap()["id"],
        "journals/0026_11_02.md"
    );
    for date in ["26-11-02", "26_11_02", "Nov 2nd, 26"] {
        assert_eq!(error_code(journal(date)).0, "bad-args", "{date}");
    }
}

#[test]
fn journal_reads_the_active_cross_kind_opening_file() {
    let graph = Graph::new();
    graph.store.stop_watcher_for_tests();
    std::fs::create_dir_all(graph.root.join("journals")).unwrap();
    let ordinary = "title:: Nov 6th, 2026\n- ordinary opening file\n";
    let journal = "- HIDDEN_JOURNAL_SENTINEL\n";
    seed(
        &graph,
        &[
            ("pages/A.md", ordinary),
            ("journals/2026_11_06.md", journal),
        ],
    );
    let slot = graph.slot();
    // CM-ORDER (D-20261110-CM): the journals-directory file wins the day over
    // a pages file whose title is that date, whatever the title does.
    // (Superseded: before CM step 2 the ordinary file opened first.)
    for (text, expected) in [
        (ordinary, journal),
        ("title:: Elsewhere\n- ordinary opening file\n", journal),
        (ordinary, journal),
    ] {
        std::fs::write(graph.root.join("pages/A.md"), text).unwrap();
        graph.store.refresh(tine_store::Depth::Bytes).unwrap();
        let read = verb(&slot, "journal", json!({"date":"2026-11-06"})).unwrap();
        assert_eq!(read["text"], expected);
    }
    assert_eq!(
        std::fs::read_to_string(graph.root.join("journals/2026_11_06.md")).unwrap(),
        journal
    );
    // Without the journals file the titled pages file is the day (CM-DAYFILE).
    std::fs::remove_file(graph.root.join("journals/2026_11_06.md")).unwrap();
    graph.store.refresh(tine_store::Depth::Bytes).unwrap();
    let read = verb(&slot, "journal", json!({"date":"2026-11-06"})).unwrap();
    assert_eq!(read["text"], ordinary);
}

#[test]
fn page_show_uses_the_indexed_name_during_a_title_change() {
    for org in [false, true] {
        let graph = Graph::new();
        graph.store.stop_watcher_for_tests();
        let file = if org {
            "pages/source.org"
        } else {
            "pages/source.md"
        };
        let source = if org {
            "#+TITLE: Indexed\n#+ALIAS: Shortcut\n* same\n"
        } else {
            "title:: Indexed\nalias:: Shortcut\n\n- same\n"
        };
        seed(&graph, &[(file, source), ("pages/Other.md", "- same\n")]);
        let slot = graph.slot();
        let changed = source.replace("Indexed", "Other");
        std::fs::write(graph.root.join(file), &changed).unwrap();
        // No refresh: the title in the current bytes names a different file.
        for name in ["Indexed", "Shortcut", "indexed"] {
            let read = verb(&slot, "page.show", json!({"name":name})).unwrap();
            assert_eq!(read["text"], changed);
            assert_eq!(read["page"]["name"], "Indexed");
        }
        let read = verb(&slot, "page.show", json!({"name":"Indexed"})).unwrap();
        let handle = format!(
            "{}/{}",
            read["page"]["name"].as_str().unwrap(),
            block_handle(&read, 0)
        );
        verb(
            &slot,
            "block.edit",
            json!({"handle":handle,"text":"changed through the read handle"}),
        )
        .unwrap();
        assert!(std::fs::read_to_string(graph.root.join(file))
            .unwrap()
            .contains("changed through the read handle"));
        assert_eq!(
            std::fs::read_to_string(graph.root.join("pages/Other.md")).unwrap(),
            "- same\n"
        );
    }
}

#[test]
fn page_create_rename_delete_and_lazy_reference_helpers() {
    let graph = Graph::new();
    let slot = graph.slot();
    let created = verb(&slot, "page.create", json!({"name":"New/Page"})).unwrap();
    assert_eq!(created["name"], "New/Page");
    assert!(graph.root.join(created["page"].as_str().unwrap()).exists());
    assert_eq!(
        error_code(verb(&slot, "page.create", json!({"name":"New/Page"}))).0,
        "refused"
    );
    let page = verb(&slot, "page.show", json!({"name":"a"})).unwrap();
    let handle = format!(
        "a/{}",
        page["page"]["blocks"][1]["handle"].as_str().unwrap()
    );
    let reference = verb(&slot, "ref", json!({"handle":handle})).unwrap();
    let uuid = reference["uuid"].as_str().unwrap();
    assert_eq!(reference["text"], format!("(({uuid}))"));
    assert!(std::fs::read_to_string(graph.root.join("pages/a.md"))
        .unwrap()
        .contains(uuid));
    let embed = verb(&slot, "embed", json!({"handle":uuid})).unwrap();
    assert_eq!(embed["text"], format!("{{{{embed (({uuid}))}}}}"));
    assert!(!std::fs::read_to_string(graph.root.join("pages/a.md"))
        .unwrap()
        .contains("tine.author::"));
    let renamed = verb(&slot, "page.rename", json!({"old":"a", "new":"A"})).unwrap();
    assert_eq!(renamed["report"]["outcome"], "renamed");
    assert!(graph.root.join("pages/A.md").exists());
    assert!(std::fs::read_to_string(graph.root.join("pages/b.md"))
        .unwrap()
        .contains("[[A]]"));
    assert_eq!(
        error_code(verb(&slot, "page.delete", json!({"name":"A"}))).0,
        "refused"
    );
    let deleted = verb(&slot, "page.delete", json!({"name":"A", "yes":true})).unwrap();
    assert_eq!(deleted["broken_refs"], 2);
    assert!(!graph.root.join("pages/A.md").exists());
}

#[test]
fn rename_refuses_existing_destination_and_preserves_both_pages() {
    let graph = Graph::new();
    let slot = graph.slot();
    let before = std::fs::read(graph.root.join("pages/a.md")).unwrap();
    assert_eq!(
        error_code(verb(&slot, "page.rename", json!({"old":"a", "new":"b"}))).0,
        "refused"
    );
    assert_eq!(
        std::fs::read(graph.root.join("pages/a.md")).unwrap(),
        before
    );
}

fn rename_then_delete(old: &str, new: &str, namespace: bool) {
    let graph = Graph::new();
    if namespace {
        seed(&graph, &[("pages/ns.md", "- [[ns/child]]\n")]);
    }
    let slot = graph.slot();
    verb(&slot, "page.show", json!({"name":old})).unwrap();
    let renamed = verb(&slot, "page.rename", json!({"old":old,"new":new})).unwrap();
    assert_eq!(renamed["report"]["outcome"], "renamed");
    let mut names = vec![new.to_owned()];
    if namespace {
        names.push(format!("{new}/child"));
    }
    for name in names {
        assert!(
            graph
                .store
                .whole_graph()
                .unwrap()
                .resolve(&tine_names::persisted(&name, tine_names::PageKind::Page))
                .is_existing(),
            "completed rename lost {name}"
        );
        let deleted = verb(&slot, "page.delete", json!({"name":name,"yes":true})).unwrap();
        assert_eq!(deleted["name"], name);
    }
}

#[test]
fn non_case_rename_then_delete() {
    rename_then_delete("a", "Renamed", false);
}

#[test]
fn namespace_rename_then_delete() {
    rename_then_delete("ns", "Moved", true);
}

#[test]
fn case_namespace_rename_then_delete() {
    rename_then_delete("ns", "NS", true);
}

fn seed(graph: &Graph, files: &[(&str, &str)]) {
    for (file, text) in files {
        std::fs::write(graph.root.join(file), text).unwrap();
    }
    graph.store.refresh(tine_store::Depth::Stamps).unwrap();
}

#[test]
#[cfg(unix)]
fn rename_home_config_failure_discloses_published_pages() {
    use std::os::unix::fs::PermissionsExt;
    let graph = Graph::new();
    seed(
        &graph,
        &[(
            "logseq/config.edn",
            "{:file/name-format :triple-lowbar :default-home {:page \"a\"}}\n",
        )],
    );
    // The host can publish pages and trash the source, but the subsequent
    // config transaction cannot create its temporary file in logseq/.
    std::fs::create_dir_all(graph.root.join("logseq/.recycle")).unwrap();
    let slot = graph.slot();
    let dir = graph.root.join("logseq");
    let permissions = std::fs::metadata(&dir).unwrap().permissions();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    let result = verb(&slot, "page.rename", json!({"old":"a","new":"New"}));
    std::fs::set_permissions(&dir, permissions).unwrap();
    assert!(graph.root.join("pages/New.md").exists());
    assert!(!graph.root.join("pages/a.md").exists());
    assert!(std::fs::read_to_string(graph.root.join("pages/b.md"))
        .unwrap()
        .contains("[[New]]"));
    assert!(
        std::fs::read_to_string(graph.root.join("logseq/config.edn"))
            .unwrap()
            .contains("\"a\"")
    );
    let error = result.unwrap_err();
    assert_eq!(error.code, "uncertain");
    let detail = error.detail.unwrap();
    assert_eq!(detail["admitted"], true);
    assert_eq!(detail["report"]["outcome"], "renamed");
    assert!(detail["report"]["touched"]
        .as_array()
        .unwrap()
        .iter()
        .any(|page| page["path"] == "pages/b.md"));
}

#[test]
fn rename_fileless_sources_rewrites_references_and_moves_namespace_children() {
    for child in [false, true] {
        let graph = Graph::new();
        seed(
            &graph,
            &[("pages/Links.md", "- [[Ghost]] and [[Ghost/child]]\n")],
        );
        if child {
            seed(&graph, &[("pages/Ghost___child.md", "- child\n")]);
        }
        let slot = graph.slot();
        let result = verb(
            &slot,
            "page.rename",
            json!({"old":"Ghost","new":"NewGhost"}),
        )
        .unwrap();
        assert_eq!(result["report"]["outcome"], "renamed");
        let links = std::fs::read_to_string(graph.root.join("pages/Links.md")).unwrap();
        assert!(links.contains("[[NewGhost]]"));
        if child {
            assert!(links.contains("[[NewGhost/child]]"));
            assert_eq!(
                std::fs::read_to_string(graph.root.join("pages/NewGhost___child.md")).unwrap(),
                "- child\n"
            );
            assert!(!graph.root.join("pages/Ghost___child.md").exists());
        }
        assert!(!graph.root.join("pages/Ghost.md").exists());
        assert!(!graph.root.join("pages/NewGhost.md").exists());
    }
}

/// The title identity and namespace descendants. (Before model r6 the source
/// was typed as the alias `Shortcut` and renamed its owner; an alias is now
/// renamed itself, `cm_rename_cli_tests`.)
#[test]
fn rename_uses_title_identity_and_namespace_descendants_in_both_formats() {
    for (ext, header, block) in [
        ("md", "title:: Project\nalias:: Shortcut\n\n", "- "),
        ("org", "#+TITLE: Project\n#+ALIAS: Shortcut\n", "* "),
    ] {
        let graph = Graph::new();
        seed(
            &graph,
            &[
                (
                    &format!("pages/different.{ext}"),
                    &format!("{header}{block}self [[Project]]\n"),
                ),
                ("pages/Project___child.md", "- child\n"),
                ("pages/Links.md", "- [[Project]] and [[Project/child]]\n"),
            ],
        );
        let slot = graph.slot();
        let unchanged = verb(
            &slot,
            "page.rename",
            json!({"old":"project","new":"Project"}),
        )
        .unwrap();
        assert_eq!(unchanged["old"], "Project");
        assert_eq!(unchanged["report"]["outcome"], "unchanged");
        assert!(unchanged["report"]["renamed"]
            .as_array()
            .unwrap()
            .is_empty());
        let result = verb(
            &slot,
            "page.rename",
            json!({"old":"project","new":"New/Project"}),
        )
        .unwrap();
        assert_eq!(result["old"], "Project");
        let page = verb(&slot, "page.show", json!({"name":"New/Project"})).unwrap();
        assert!(page["text"].as_str().unwrap().contains("[[New/Project]]"));
        assert!(verb(&slot, "page.show", json!({"name":"New/Project/child"})).is_ok());
        assert_eq!(
            std::fs::read_to_string(graph.root.join("pages/Links.md")).unwrap(),
            "- [[New/Project]] and [[New/Project/child]]\n"
        );
    }
}

#[test]
fn org_helpers_stamp_a_drawer_once_and_preserve_existing_authorship() {
    let graph = Graph::new();
    seed(
        &graph,
        &[(
            "pages/Org.org",
            "* target\n:PROPERTIES:\n:tine.author: Martin\n:END:\nbody\n",
        )],
    );
    let slot = graph.slot();
    let read = verb(&slot, "page.show", json!({"name":"Org"})).unwrap();
    let handle = format!("Org/{}", block_handle(&read, 0));
    let first = verb(&slot, "embed", json!({"handle":handle})).unwrap();
    let second = verb(&slot, "ref", json!({"handle":first["uuid"]})).unwrap();
    assert_eq!(first["uuid"], second["uuid"]);
    let text = std::fs::read_to_string(graph.root.join("pages/Org.org")).unwrap();
    assert!(text.contains(":tine.author: Martin"));
    assert_eq!(text.to_lowercase().matches(":id:").count(), 1);
    assert!(!text.contains("id::"));
}

#[test]
fn page_delete_stale_guard_and_duplicate_identity_refuse_without_changes() {
    let graph = Graph::new();
    let slot = graph.slot();
    assert_eq!(
        error_code(verb(
            &slot,
            "page.delete",
            json!({"name":"a","yes":true,"rev":"old"})
        ))
        .0,
        "stale"
    );
    assert!(graph.root.join("pages/a.md").exists());
    seed(&graph, &[("pages/twin.md", "title:: a\n\n- twin\n")]);
    for (name, args) in [
        ("page.rename", json!({"old":"a","new":"renamed"})),
        ("page.delete", json!({"name":"a","yes":true})),
    ] {
        assert_eq!(error_code(verb(&slot, name, args)).0, "ambiguous");
    }
    assert!(graph.root.join("pages/a.md").exists());
    assert!(graph.root.join("pages/twin.md").exists());
}

/// `page delete` asks the app's delete (`pages::delete_target`) which file: a
/// name only an alias declares names no file, and twins refuse with the app's
/// message, files in path order. Before, the CLI deleted the alias's owner and
/// named the twins in its own words.
#[test]
fn page_delete_takes_the_file_the_apps_delete_takes() {
    let graph = Graph::new();
    seed(
        &graph,
        &[
            ("pages/owner.md", "alias:: Foo\n\n- owner\n"),
            ("pages/zz.md", "title:: Twin\n\n- z\n"),
            ("pages/twin.md", "- t\n"),
        ],
    );
    let slot = graph.slot();
    let alias = verb(&slot, "page.delete", json!({"name":"Foo","yes":true}));
    assert_eq!(error_code(alias).0, "not-found");
    assert!(graph.root.join("pages/owner.md").exists());
    let twins = verb(&slot, "page.delete", json!({"name":"Twin","yes":true})).expect_err("twins");
    assert_eq!(twins.code, "ambiguous");
    assert!(
        twins.message.starts_with("these files claim the same page"),
        "{}",
        twins.message
    );
    assert_eq!(
        twins.detail.unwrap()["candidates"],
        json!(["pages/twin.md", "pages/zz.md"])
    );
    assert!(graph.root.join("pages/twin.md").exists() && graph.root.join("pages/zz.md").exists());
}

/// A same-name twin on disk that the watcher has not published (a sync
/// client delivered it a moment ago; here the watcher is stopped) makes the
/// delete ambiguous: both files stay. Before, it deleted one of them.
#[test]
fn page_delete_sees_a_twin_the_watcher_has_not_published() {
    let graph = Graph::lagging();
    std::fs::write(graph.root.join("pages/twin.md"), "title:: a\n\n- twin\n").unwrap();
    let slot = graph.slot();
    let refused = verb(&slot, "page.delete", json!({"name":"a","yes":true}));
    assert_eq!(error_code(refused).0, "ambiguous");
    assert!(graph.root.join("pages/a.md").exists());
    assert!(graph.root.join("pages/twin.md").exists());
}

#[test]
fn rename_options_and_destination_alias_refuse_before_writing() {
    let graph = Graph::new();
    seed(
        &graph,
        &[("pages/owner.md", "alias:: Destination\n\n- owner\n")],
    );
    let slot = graph.slot();
    for args in [
        json!({"old":"a","new":"other","rev":"read-rev"}),
        json!({"old":"a","new":"other","run":"run-id"}),
        json!({"old":"a","new":"Destination"}),
    ] {
        assert_eq!(error_code(verb(&slot, "page.rename", args)).0, "refused");
    }
    assert!(graph.root.join("pages/a.md").exists());
}

/// CLI-DUPNAME (D-20261103-CMA): a write to a page name that two files claim
/// (a sync conflict, a case twin, a `title::` collision) refuses `ambiguous`,
/// naming both files, and writes neither. Before, it went silently to the
/// file that owns the name: an agent edited one twin and never learned the
/// other existed. Reads keep answering the owning file.
#[test]
fn a_cli_write_to_a_name_two_files_claim_refuses_naming_both() {
    let graph = Graph::new();
    seed(&graph, &[("pages/twin.md", "title:: a\n\n- twin\n")]);
    let slot = graph.slot();
    let read = verb(&slot, "page.show", json!({"name":"a"})).expect("a read still answers");
    assert_eq!(read["id"], "pages/a.md");
    let one = format!("a/{}", block_handle(&read, 0));
    let two = format!("a/{}", block_handle(&read, 1));
    let files = |graph: &Graph, names: &[&str]| -> Vec<String> {
        names
            .iter()
            .map(|n| std::fs::read_to_string(graph.root.join(n)).unwrap())
            .collect()
    };
    let before = files(&graph, &["pages/a.md", "pages/twin.md"]);
    let assert_refused = |what: &str, result: Result<Value, ErrorBody>, both: [&str; 2]| {
        let body = result.expect_err(what);
        assert_eq!(body.code, "ambiguous", "{what}: {}", body.message);
        for file in both {
            assert!(body.message.contains(file), "{what}: {}", body.message);
        }
        let detail = body.detail.expect("detail");
        assert_eq!(detail["admitted"], false, "{what}");
        let candidates: Vec<&str> = detail["candidates"]
            .as_array()
            .expect("candidates")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(candidates, both, "{what}");
    };
    let both = ["pages/a.md", "pages/twin.md"];
    for (name, args) in [
        ("block.add", json!({"page":"a","content":"- new"})),
        ("block.add", json!({"page":"A","content":"- new"})),
        ("block.add", json!({"under":one,"content":"- new"})),
        ("block.add", json!({"after":one,"content":"- new"})),
        ("block.edit", json!({"handle":one,"text":"changed"})),
        ("block.edit", json!({"handle":UUID,"text":"changed"})),
        (
            "block.prop",
            json!({"handle":one,"key":"status","value":"x"}),
        ),
        ("block.move", json!({"handle":two,"to":one,"at":"under"})),
        ("block.delete", json!({"handle":two})),
        ("ref", json!({"handle":two})),
        ("embed", json!({"handle":two})),
        ("page.delete", json!({"name":"a","yes":true})),
        ("page.rename", json!({"old":"a","new":"renamed"})),
    ] {
        assert_refused(&format!("{name} {args}"), verb(&slot, name, args), both);
    }
    assert_eq!(files(&graph, &["pages/a.md", "pages/twin.md"]), before);

    // A journal day two files claim (Markdown and Org).
    std::fs::create_dir_all(graph.root.join("journals")).unwrap();
    seed(
        &graph,
        &[
            ("journals/2026_01_05.md", "- md day\n"),
            ("journals/2026_01_05.org", "* org day\n"),
        ],
    );
    let days = ["journals/2026_01_05.md", "journals/2026_01_05.org"];
    let before = files(&graph, &days);
    assert_refused(
        "block.add --journal",
        verb(
            &slot,
            "block.add",
            json!({"journal":"2026-01-05","content":"- new"}),
        ),
        days,
    );
    assert_eq!(files(&graph, &days), before);

    // A case twin, where the file system keeps both spellings.
    seed(
        &graph,
        &[("pages/Foo.md", "- upper\n"), ("pages/foo.md", "- lower\n")],
    );
    let listed = std::fs::read_dir(graph.root.join("pages"))
        .unwrap()
        .filter(|e| {
            let name = e.as_ref().unwrap().file_name();
            name == "Foo.md" || name == "foo.md"
        })
        .count();
    if listed == 2 {
        let twins = ["pages/Foo.md", "pages/foo.md"];
        let before = files(&graph, &twins);
        assert_refused(
            "block.add --page Foo",
            verb(&slot, "block.add", json!({"page":"foo","content":"- new"})),
            twins,
        );
        assert_eq!(files(&graph, &twins), before);
    }
}

/// GH #908: run from the folder above a graph (`~` with the graph at
/// `~/logseq`), discovery must not take that folder for the graph: its
/// `logseq/` child is the graph itself, not graph metadata.
#[test]
fn cli_graph_discovery_needs_logseq_config_not_a_bare_logseq_folder() {
    use tine_owner::terminal::graph_around;
    let home = tempfile::tempdir().unwrap();
    let graph = home.path().join("logseq");
    std::fs::create_dir_all(graph.join("logseq/bak/journals/2024_07_07")).unwrap();
    std::fs::create_dir_all(graph.join("journals")).unwrap();
    std::fs::create_dir_all(graph.join("pages/deep")).unwrap();
    std::fs::write(graph.join("logseq/config.edn"), "{}\n").unwrap();
    assert_eq!(
        graph_around(home.path()),
        None,
        "the folder above the graph is not a graph"
    );
    assert_eq!(graph_around(&graph).as_deref(), Some(graph.as_path()));
    assert_eq!(
        graph_around(&graph.join("pages/deep")).as_deref(),
        Some(graph.as_path())
    );
    assert_eq!(
        graph_around(&graph.join("logseq/bak")).as_deref(),
        Some(graph.as_path())
    );
}

/// A deletion the host found stale (the page changed after the command read
/// it) answers the command's `stale`, as its own revision check does; any
/// other host refusal stays `refused` with reason `host`.
#[test]
fn a_stale_host_deletion_answers_stale_and_a_refusal_stays_host() {
    use tine_owner::pages::host_deleted;
    use tine_pagehost::PageOperation;
    let page = PageId::from("pages/a.md".to_owned());
    let stale = host_deleted(PageOperation::Stale, &page).unwrap_err();
    assert_eq!(stale.code, "stale");
    assert_eq!(stale.message, "the page changed; read it again");
    assert_eq!(
        stale.detail,
        Some(json!({"admitted": false, "page": "pages/a.md"}))
    );
    let refused = host_deleted(PageOperation::Refused, &page).unwrap_err();
    assert_eq!(refused.code, "refused");
    assert_eq!(refused.detail.unwrap()["reason"], "host");
    assert!(host_deleted(PageOperation::Applied, &page).is_ok());
}

/// A warm launch held before Ready, with a page host that started while the
/// store was Loading (as `tine serve` and the app start theirs) and the launch
/// checkpoint served: `files` were saved in the checkpoint, `change` ran while
/// Tine was closed. Removing `hold` lets the launch diff run to Ready.
struct HeldLaunch {
    _dir: tempfile::TempDir,
    root: PathBuf,
    store: Arc<Store>,
    slot: GraphSlot,
    hold: PathBuf,
}

fn held_launch(
    files: &[(&str, &str)],
    change: impl FnOnce(&Path),
    served: impl FnOnce(&tine_store::WholeGraph),
) -> HeldLaunch {
    use tine_store::{CheckpointWrite, OpenOptions, WatchMode};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("graph");
    let app_data = dir.path().join("app");
    std::fs::create_dir_all(&app_data).unwrap();
    let options = || OpenOptions {
        watch: WatchMode::Poll,
        launch_checkpoint: Some(app_data.join("launch.bin")),
        ..Default::default()
    };
    let config = [("logseq/config.edn", "{:file/name-format :triple-lowbar}\n")];
    for (relative, text) in config.iter().chain(files) {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let store = Store::open(&root, options()).unwrap().0;
    store.view(tine_store::Purpose::Lookup).unwrap();
    assert!(matches!(
        store.write_checkpoint_now(),
        Some(CheckpointWrite::Written { .. })
    ));
    store.close();
    drop(store);
    change(&root);
    let load = root.join(".tine-test-pause-load");
    let hold = root.join(".tine-test-pause-launch-diff");
    std::fs::write(&load, "").unwrap();
    std::fs::write(&hold, "").unwrap();
    let store = Arc::new(Store::open(&root, options()).unwrap().0);
    let host = PageHost::start_for_tests(&store, &app_data).unwrap();
    assert!(matches!(store.is_graph_ready(), Ok(false)), "host first");
    std::fs::remove_file(&load).unwrap();
    let view = store.whole_graph().unwrap();
    assert!(matches!(store.is_graph_ready(), Ok(false)), "served");
    served(&view);
    let mut slot = GraphSlot::new(store.clone(), Store::canonical_root(&root).unwrap());
    *slot.host.get_mut().unwrap() = PageHostSlot::Running(host);
    HeldLaunch {
        _dir: dir,
        root,
        store,
        slot,
        hold,
    }
}

impl HeldLaunch {
    /// The verb, asked while the checkpoint is served; the launch diff is
    /// released about 300 ms later.
    fn verb(&self, name: &str, args: Value) -> Result<Value, ErrorBody> {
        let hold = self.hold.clone();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            std::fs::remove_file(hold).unwrap();
        });
        let answer = verb(&self.slot, name, args);
        release.join().unwrap();
        answer
    }
}

/// A CLI write to an alias added while Tine was closed, asked right after a
/// warm launch, lands in the alias's page, as it does once the graph is ready,
/// instead of creating a file named for the alias.
#[test]
fn a_cli_add_to_an_alias_added_while_closed_lands_in_its_page_right_after_launch() {
    let launch = held_launch(
        &[("pages/zqx-alias-owner.md", "- alias owner\n")],
        |root| {
            std::fs::write(
                root.join("pages/zqx-alias-owner.md"),
                "alias:: Zqx Alias\n\n- alias owner\n",
            )
            .unwrap()
        },
        |view| {
            assert_eq!(
                view.resolve(&tine_names::persisted(
                    "Zqx Alias",
                    tine_names::PageKind::Page
                ))
                .file(),
                None
            )
        },
    );
    launch
        .verb(
            "block.add",
            json!({"page": "Zqx Alias", "content": "- zqx added"}),
        )
        .expect("added");
    let owner = std::fs::read_to_string(launch.root.join("pages/zqx-alias-owner.md")).unwrap();
    assert!(owner.contains("zqx added"), "{owner}");
    let pages: Vec<String> = std::fs::read_dir(launch.root.join("pages"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(pages, ["zqx-alias-owner.md"]);
    launch.store.close();
}

/// A CLI delete of a block id that a copy made while Tine was closed put on a
/// second page, asked right after a warm launch, is refused as ambiguous, as
/// it is once the graph is ready, and deletes nothing.
#[test]
fn a_cli_delete_of_an_id_duplicated_while_closed_is_refused_right_after_launch() {
    const ID: &str = "7c1e0f52-3b9a-4d61-9e2f-5a8b6c4d3e21";
    let page_a = format!("- keep\n- doomed\n  id:: {ID}\n");
    let launch = held_launch(
        &[("pages/a.md", page_a.as_str())],
        |root| std::fs::write(root.join("pages/c.md"), format!("- copy\n  id:: {ID}\n")).unwrap(),
        |view| {
            assert_eq!(
                view.authored_id_pages(&tine_text::authored::IdOperand::handle(ID))
                    .len(),
                1
            )
        },
    );
    let refused = launch
        .verb("block.delete", json!({"handle": ID}))
        .expect_err("refused");
    assert_eq!(refused.code, "ambiguous", "{}", refused.message);
    assert_eq!(
        std::fs::read_to_string(launch.root.join("pages/a.md")).unwrap(),
        page_a
    );
    launch.store.close();
}

#[test]
fn delete_refusal_protection_covers_all_desktop_and_cli_doors() {
    use tine_names::PageKind;
    use tine_pagehost::{DraftOwnership, PageOperation};
    use tine_store::FileRev;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("graph");
    for d in ["pages", "journals", "logseq"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
    let ro_org = b"* a\n*** skipped-level\n";
    let bad_utf8_md = b"- \xff\xfe\n";
    let bad_utf8_org = b"* \xff\xfe\n";
    let copy_bytes = b"title:: tine-guide/Tine Guide\n- my guide copy\n";
    let n1_bytes = b"- user notes\n";
    std::fs::write(root.join("pages/ro.org"), ro_org).unwrap();
    std::fs::write(root.join("pages/bad_md.md"), bad_utf8_md).unwrap();
    std::fs::write(root.join("pages/bad_org.org"), bad_utf8_org).unwrap();
    std::fs::write(root.join("pages/tine-guide%2FTine Guide.md"), copy_bytes).unwrap();
    std::fs::write(root.join("pages/Tine-Guide%2Fnotes.md"), n1_bytes).unwrap();
    std::fs::write(root.join("pages/plain.md"), b"- plain\n").unwrap();
    std::fs::write(root.join("pages/ed.org"), b"#+TITLE: Ed\n* ok\n").unwrap();
    std::fs::write(root.join("pages/race.org"), b"#+TITLE: Race\n* ok\n").unwrap();

    let (store, _, _) = Store::open(&root, Default::default()).unwrap();
    store.stop_watcher_for_tests();
    let store = Arc::new(store);
    let make_slot =
        |store: &Arc<Store>, app: &Path, ownership: DraftOwnership| -> (GraphSlot, u64) {
            let mut slot = GraphSlot::new(Arc::clone(store), root.clone());
            let host = PageHost::start(store, app, "delete-refusal", ownership, |_, _| {}, |_| {})
                .unwrap();
            let session = serde_json::to_value(host.window_reloaded()).unwrap()["session"]
                .as_u64()
                .unwrap();
            *slot.host.get_mut().unwrap() = PageHostSlot::Running(host);
            (slot, session)
        };
    let with_host = |slot: &GraphSlot, f: &dyn Fn(&PageHost) -> PageOperation| -> PageOperation {
        match &*slot.host.read().unwrap() {
            PageHostSlot::Running(h) => f(h),
            _ => panic!("no running host"),
        }
    };
    let (slot, sess) = make_slot(&store, &dir.path().join("app"), DraftOwnership::Owned);

    // 1. Read-only Org refused across all desktop doors + CLI; bytes kept.
    let ro_id = PageId::from("pages/ro.org");
    let ro_rev: String = FileRev::from_bytes(ro_org).into();
    assert_eq!(
        with_host(&slot, &|h| h.delete(sess, &ro_id, Some(ro_org))),
        PageOperation::ReadOnly
    );
    assert_eq!(
        with_host(&slot, &|h| tine_ops::pages::delete_page_expected(
            &store,
            h,
            sess,
            "ro",
            PageKind::Page,
            Some("pages/ro.org")
        )
        .unwrap()),
        PageOperation::ReadOnly
    );
    assert_eq!(
        with_host(&slot, &|h| tine_ops::pages::delete_page_file(
            &store,
            h,
            sess,
            "pages/ro.org",
            &ro_rev
        )
        .unwrap()),
        PageOperation::ReadOnly
    );
    let cli_ro = verb(&slot, "page.delete", json!({"name":"ro","yes":true})).unwrap_err();
    assert_eq!(cli_ro.code, "refused");
    assert_eq!(cli_ro.detail.unwrap()["reason"], "read-only");
    // D5 (inherent): CLI stale --rev runs before PageHost::delete read-only check.
    let cli_stale = verb(
        &slot,
        "page.delete",
        json!({"name":"ro","yes":true,"rev":"wrong"}),
    )
    .unwrap_err();
    assert_eq!(cli_stale.code, "stale");
    assert_eq!(std::fs::read(root.join("pages/ro.org")).unwrap(), ro_org);

    // 2. External Org edit race: file edited outside to read-only Org before delete.
    std::fs::write(
        root.join("pages/race.org"),
        b"#+TITLE: Race\n* a\n*** skipped\n",
    )
    .unwrap();
    assert_eq!(
        with_host(&slot, &|h| tine_ops::pages::delete_page_expected(
            &store,
            h,
            sess,
            "Race",
            PageKind::Page,
            Some("pages/race.org")
        )
        .unwrap()),
        PageOperation::ReadOnly
    );
    assert!(root.join("pages/race.org").exists());

    // 3. Non-UTF-8 .md and .org both refuse ReadOnly via shared predicate (H2).
    for (rel, bytes) in [
        ("pages/bad_md.md", &bad_utf8_md[..]),
        ("pages/bad_org.org", &bad_utf8_org[..]),
    ] {
        let id = PageId::from(rel);
        let rev: String = FileRev::from_bytes(bytes).into();
        assert_eq!(
            with_host(&slot, &|h| h.delete(sess, &id, Some(bytes))),
            PageOperation::ReadOnly,
            "{rel}"
        );
        assert_eq!(
            with_host(&slot, &|h| tine_ops::pages::delete_page_file(
                &store, h, sess, rel, &rev
            )
            .unwrap()),
            PageOperation::ReadOnly,
            "{rel}"
        );
        assert_eq!(std::fs::read(root.join(rel)).unwrap(), bytes);
    }

    // 4. Bundled Guide spellings (exact and case-folded H4.3) refuse across all by-name doors and keep copy.
    for guide in [
        "Tine-guide/Tine Guide",
        "TINE-GUIDE/Tine Guide",
        "Tine-Guide/Tine Guide",
    ] {
        for exp in [None, Some("pages/tine-guide%2FTine Guide.md")] {
            assert_eq!(
                with_host(&slot, &|h| tine_ops::pages::delete_page_expected(
                    &store,
                    h,
                    sess,
                    guide,
                    PageKind::Page,
                    exp
                )
                .unwrap()),
                PageOperation::ReadOnly,
                "{guide} exp={exp:?}"
            );
        }
        let err = verb(&slot, "page.delete", json!({"name":guide,"yes":true})).unwrap_err();
        assert_eq!(err.code, "refused", "{guide}");
        assert_eq!(err.detail.unwrap()["reason"], "read-only", "{guide}");
        assert_eq!(
            std::fs::read(root.join("pages/tine-guide%2FTine Guide.md")).unwrap(),
            copy_bytes
        );
    }

    // 4b. A6d (N1): user's own `Tine-Guide/notes` refuses by name, stays deletable by exact file.
    assert_eq!(
        with_host(&slot, &|h| tine_ops::pages::delete_page_expected(
            &store,
            h,
            sess,
            "Tine-Guide/notes",
            PageKind::Page,
            Some("pages/Tine-Guide%2Fnotes.md")
        )
        .unwrap()),
        PageOperation::ReadOnly
    );
    let cli_n1 = verb(
        &slot,
        "page.delete",
        json!({"name":"Tine-Guide/notes","yes":true}),
    )
    .unwrap_err();
    assert_eq!(cli_n1.code, "refused");
    assert_eq!(cli_n1.detail.unwrap()["reason"], "read-only");
    let n1_rev: String = FileRev::from_bytes(n1_bytes).into();
    assert_eq!(
        with_host(&slot, &|h| tine_ops::pages::delete_page_file(
            &store,
            h,
            sess,
            "pages/Tine-Guide%2Fnotes.md",
            &n1_rev
        )
        .unwrap()),
        PageOperation::Applied
    );
    assert!(!root.join("pages/Tine-Guide%2Fnotes.md").exists());

    // 5. User's own copy deletes cleanly as `tine-guide/Tine Guide`; ordinary .md and .org delete cleanly.
    verb(
        &slot,
        "page.delete",
        json!({"name":"tine-guide/Tine Guide","yes":true}),
    )
    .unwrap();
    assert!(!root.join("pages/tine-guide%2FTine Guide.md").exists());
    assert_eq!(
        with_host(&slot, &|h| tine_ops::pages::delete_page_expected(
            &store,
            h,
            sess,
            "plain",
            PageKind::Page,
            Some("pages/plain.md")
        )
        .unwrap()),
        PageOperation::Applied
    );
    assert!(!root.join("pages/plain.md").exists());
    assert_eq!(
        with_host(&slot, &|h| tine_ops::pages::delete_page_expected(
            &store,
            h,
            sess,
            "Ed",
            PageKind::Page,
            Some("pages/ed.org")
        )
        .unwrap()),
        PageOperation::Applied
    );
    assert!(!root.join("pages/ed.org").exists());

    // 6. Unreadable config.edn refuses ReadOnly on an ordinary .md page across all doors.
    std::fs::write(root.join("pages/keep.md"), b"- keep\n").unwrap();
    std::fs::write(root.join("logseq/config.edn"), b"\xff\xfe").unwrap();
    let (bad_store, _, _) = Store::open(&root, Default::default()).unwrap();
    bad_store.stop_watcher_for_tests();
    let bad_store = Arc::new(bad_store);
    let (bad_slot, bad_sess) = make_slot(
        &bad_store,
        &dir.path().join("app-bad"),
        DraftOwnership::Owned,
    );
    let keep_id = PageId::from("pages/keep.md");
    let keep_rev: String = FileRev::from_bytes(b"- keep\n").into();
    assert_eq!(
        with_host(&bad_slot, &|h| h.delete(
            bad_sess,
            &keep_id,
            Some(b"- keep\n")
        )),
        PageOperation::ReadOnly
    );
    assert_eq!(
        with_host(&bad_slot, &|h| tine_ops::pages::delete_page_expected(
            &bad_store,
            h,
            bad_sess,
            "keep",
            PageKind::Page,
            Some("pages/keep.md")
        )
        .unwrap()),
        PageOperation::ReadOnly
    );
    assert_eq!(
        with_host(&bad_slot, &|h| tine_ops::pages::delete_page_file(
            &bad_store,
            h,
            bad_sess,
            "pages/keep.md",
            &keep_rev
        )
        .unwrap()),
        PageOperation::ReadOnly
    );
    let cli_bad = verb(&bad_slot, "page.delete", json!({"name":"keep","yes":true})).unwrap_err();
    assert_eq!(cli_bad.code, "refused");
    assert_eq!(cli_bad.detail.unwrap()["reason"], "read-only");
    assert_eq!(
        std::fs::read(root.join("pages/keep.md")).unwrap(),
        b"- keep\n"
    );
    bad_store.close();

    // 7. Unowned host (FINDINGS 12/17) refuses NoOwnerLock / refused:owner-lock without staging trash.
    std::fs::write(root.join("logseq/config.edn"), "{}\n").unwrap();
    let (unowned_store, _, _) = Store::open(&root, Default::default()).unwrap();
    unowned_store.stop_watcher_for_tests();
    let unowned_store = Arc::new(unowned_store);
    let (unowned_slot, unowned_sess) = make_slot(
        &unowned_store,
        &dir.path().join("app-unowned"),
        DraftOwnership::Unowned,
    );
    assert_eq!(
        with_host(&unowned_slot, &|h| h.delete(
            unowned_sess,
            &keep_id,
            Some(b"- keep\n")
        )),
        PageOperation::NoOwnerLock
    );
    assert_eq!(
        with_host(&unowned_slot, &|h| tine_ops::pages::delete_page_expected(
            &unowned_store,
            h,
            unowned_sess,
            "keep",
            PageKind::Page,
            Some("pages/keep.md")
        )
        .unwrap()),
        PageOperation::NoOwnerLock
    );
    let cli_unowned = verb(
        &unowned_slot,
        "page.delete",
        json!({"name":"keep","yes":true}),
    )
    .unwrap_err();
    assert_eq!(cli_unowned.code, "refused");
    assert_eq!(cli_unowned.detail.unwrap()["reason"], "owner-lock");
    assert_eq!(
        std::fs::read(root.join("pages/keep.md")).unwrap(),
        b"- keep\n"
    );
    unowned_store.close();
    store.close();
}

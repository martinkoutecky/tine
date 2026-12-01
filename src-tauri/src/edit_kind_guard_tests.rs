//! Rule 8 census of Tauri page-content writers and their kind-taking store path.

fn body<'a>(source: &'a str, name: &str) -> &'a str {
    let signature = format!("fn {name}");
    let start = source
        .match_indices(&signature)
        .find(|(start, _)| source[*start + signature.len()..].starts_with(['(', '<']))
        .map(|(start, _)| start)
        .unwrap_or_else(|| panic!("missing writer {name}"));
    let open = source[start..].find('{').unwrap() + start;
    let mut depth = 0;
    for (offset, byte) in source.as_bytes()[open..].iter().enumerate() {
        if *byte == b'{' {
            depth += 1;
        }
        if *byte == b'}' {
            depth -= 1;
            if depth == 0 {
                return &source[open..open + offset + 1];
            }
        }
    }
    panic!("unclosed writer {name}")
}

/// Whitespace-insensitive containment, so `cargo fmt` line wrapping cannot
/// break a census that is about calls, not layout.
fn calls(body: &str, marker: &str) -> bool {
    let squash = |text: &str| text.split_whitespace().collect::<String>();
    squash(body).contains(&squash(marker))
}

/// Production part of a source file: everything before its `mod tests`.
fn production(source: &str) -> &str {
    source
        .split("#[cfg(test)]\nmod tests")
        .next()
        .unwrap_or(source)
}

/// Every graph-writing Store entry in `source` names its edit kind:
/// `transaction(None)` or a kind-less `restore` would write pages outside
/// the Rule 8 census.
fn store_entries_take_a_kind(source: &str) -> Result<(), String> {
    let squash = |text: &str| text.split_whitespace().collect::<String>();
    let source = squash(production(source));
    for (entry, kind_taking) in [
        (".transaction(", ".transaction(Some(tine_store::EditKind::"),
        (".restore(", ".restore(tine_store::EditKind::"),
    ] {
        let (calls, kinded) = (
            source.matches(entry).count(),
            source.matches(kind_taking).count(),
        );
        if calls != kinded {
            return Err(format!(
                "{entry} called {calls}x, {kinded}x with an edit kind"
            ));
        }
    }
    Ok(())
}

#[test]
fn pdf_open_reads_state_without_a_graph_write() {
    let source = include_str!("../../crates/tine-ops/src/pdf_graph.rs");
    let open = body(source, "open_pdf");
    assert!(calls(open, "sidecar(store, pdf_name, true)"));
    assert!(
        !calls(open, "transaction("),
        "I-2: PDF open is read-only; exemplar pdf::open_pdf"
    );
    assert!(
        !calls(open, "page_id("),
        "I-12: annotation creation belongs to write_highlights"
    );
}

#[test]
fn every_tauri_page_writer_reaches_a_kind_taking_store_entry() {
    const COMMANDS: &str = concat!(
        include_str!("commands.rs"),
        include_str!("commands/file_merge.rs")
    );
    const CONCORD: &str = include_str!("commands/concord.rs");
    const RENAME: &str = include_str!("commands/rename.rs");
    // The backup module is two files since the og-B seam split; scan both so
    // the split never shrinks this census.
    const BACKUP: &str = include_str!("backup/restore.rs");
    const BACKUP_SNAPSHOT: &str = include_str!("backup.rs");
    const PAGES: &str = include_str!("../../crates/tine-graph-features/src/pages.rs");
    const PAGE_RECOVERY: &str =
        include_str!("../../crates/tine-graph-features/src/pages_refusal.rs");
    const RENAME_ANSWER: &str =
        include_str!("../../crates/tine-graph-features/src/pages_rename_offer.rs");
    const CONFLICTS: &str = include_str!("../../crates/tine-graph-features/src/conflicts.rs");
    const PDF: &str = include_str!("../../crates/tine-ops/src/pdf_graph.rs");
    const GUIDE: &str = include_str!("../../crates/tine-graph-features/src/guide.rs");
    const JOURNALS: &str = include_str!("../../crates/tine-graph-features/src/journals.rs");
    // The rename commands live in their own module (CM step 2 batch 12).
    let rename_routes = [("rename_page", "tine_graph_features::pages::rename_page_as")];
    let routes = [
        (
            "copy_guide_into_graph",
            "tine_graph_features::guide::copy_guide_into_graph",
        ),
        (
            "set_journal_title_format",
            "tine_graph_features::config::store_journal_page_title_format",
        ),
        (
            "trash_journal_file",
            "tine_graph_features::journals::trash_journal_file",
        ),
        ("merge_pages", "tine_graph_features::pages::merge_pages"),
        (
            "merge_duplicate_journal_day",
            "tine_graph_features::conflicts::merge_duplicate_journal_day",
        ),
        (
            "rename_file_to_page",
            "tine_graph_features::pages::rename_file_to_page",
        ),
        ("write_highlights", "tine_ops::pdf_graph::write_highlights"),
    ];
    // Concord's writers live in their own command module (og family 8).
    let concord_routes = [
        (
            "resolve_sync_conflict",
            "tine_graph_features::conflicts::resolve_sync_conflict",
        ),
        (
            "trash_sync_conflict",
            "tine_graph_features::conflicts::trash_sync_conflict",
        ),
        (
            "resolve_vcs_marker_conflict",
            "tine_graph_features::conflicts::resolve_vcs_marker_conflict",
        ),
        (
            "resolve_duplicate_journal_day",
            "tine_graph_features::conflicts::resolve_duplicate_journal_day",
        ),
    ];
    assert_eq!(
        routes.len() + concord_routes.len() + rename_routes.len(),
        12,
        "OG-RULES Rule 8: update the page-writer census; exemplar src-tauri/src/commands.rs"
    );
    for (name, route) in routes {
        assert!(calls(body(COMMANDS, name), route), "OG-RULES Rule 8: {name} changed its page-write route; exemplar src-tauri/src/commands.rs");
    }
    for (name, route) in rename_routes {
        assert!(calls(body(RENAME, name), route), "OG-RULES Rule 8: {name} changed its page-write route; exemplar src-tauri/src/commands/rename.rs");
    }
    for (name, route) in concord_routes {
        assert!(calls(body(CONCORD, name), route), "OG-RULES Rule 8: {name} changed its page-write route; exemplar src-tauri/src/commands/concord.rs");
    }
    let destinations = [
        (PAGE_RECOVERY, "save_page_unchanged", "page_plan(Some(tine_store::EditKind::SaveBlock))"),
        // Every rename plans rename_transaction as one HostOp through
        // multi_rename; folded entry moves run on the host driver.
        (RENAME_ANSWER, "rename_page_as", "rename_page_after_inventory("),
        (PAGES, "rename_page_after_inventory", "multi_rename("),
        (PAGES, "multi_rename", "rename_transaction("),
        (
            PAGES,
            "rename_transaction",
            "page_plan(Some(tine_store::EditKind::RenamePage))",
        ),
        (
            PAGES,
            "rename_file_to_page",
            "page_plan(Some(tine_store::EditKind::RenamePage))",
        ),
        // The file merge, with or without a pairing check in its plan, is one body.
        (PAGES, "merge_pages", "merge_pages_checked("),
        (
            PAGES,
            "merge_pages_checked",
            "page_plan(Some(tine_store::EditKind::InsertBlocks))",
        ),
        (
            GUIDE,
            "create_if_absent",
            "page_plan(Some(tine_store::EditKind::ReplacePage))",
        ),
        // The migration's transaction is `migrate_one`, one per eligible
        // proposal (a non-page transaction: it refuses when either file is a page).
        (JOURNALS, "migrate_journal_filenames", "migrate_one("),
        (
            JOURNALS,
            "migrate_one",
            "tx.move_file(",
        ),
        (
            JOURNALS,
            "migrate_hosted",
            "page_plan(Some(tine_store::EditKind::RenamePage))",
        ),
        (
            JOURNALS,
            "trash_journal_file",
            "page_plan(Some(tine_store::EditKind::DeletePage))",
        ),
        // Both two-file folds (a sync copy, a duplicate journal day) write
        // through the one shared `fold_pair`.
        (CONFLICTS, "resolve_sync_conflict", "fold_pair("),
        (CONFLICTS, "resolve_duplicate_journal_day", "fold_pair("),
        // The Settings Merge of a duplicate day writes through the file merge.
        (
            CONFLICTS,
            "merge_duplicate_journal_day",
            "crate::pages::merge_pages_checked(",
        ),
        (
            CONFLICTS,
            "fold_pair",
            "tx.save_page(&[tine_store::EditKind::ReplacePage",
        ),
        (
            CONFLICTS,
            "resolve_vcs_marker_conflict",
            "tx.save_page(&[tine_store::EditKind::ReplacePage], &page, SaveBase::ResolvingMarkers(rev)",
        ),
        (
            PDF,
            "write_highlights",
            "annotation_steps(",
        ),
        (PDF, "annotation_steps", "let mut kinds = vec![tine_store::EditKind::ReplacePage];"),
        (PDF, "annotation_steps", "kinds.push(tine_store::EditKind::DeletePage)"),
        (PDF, "annotation_steps", "tx.save_page(&kinds,"),
    ];
    for (source, name, marker) in destinations {
        assert!(calls(body(source, name), marker), "OG-RULES Rule 8: {name} must reach a kind-taking store entry; exemplar crates/tine-graph-features/src/pages.rs");
    }
    // The hosted branch consumes that same builder through read-only plan,
    // whose declared kinds reach PageHost::apply (the store census checks took).
    for (source, name, marker) in [
        (GUIDE, "create_if_absent", "transaction().plan()"),
        (JOURNALS, "migrate_hosted", ".plan()"),
        (
            JOURNALS,
            "trash_journal_file",
            "tine_store::host_write::plan(",
        ),
        (
            PAGES,
            "rename_file_to_page",
            "tine_store::host_write::plan(",
        ),
        (
            PAGES,
            "merge_pages_checked",
            "tine_store::host_write::plan(",
        ),
        (PAGES, "multi_rename", "tine_store::host_write::plan("),
        (CONFLICTS, "fold_pair", "tine_store::host_write::plan("),
        (
            CONFLICTS,
            "resolve_vcs_marker_conflict",
            "tine_store::host_write::plan(",
        ),
        (PDF, "write_highlights", "tine_store::host_write::plan("),
    ] {
        assert!(
            calls(body(source, name), marker),
            "OG-RULES Rule 8: {name}'s hosted branch must plan its kind-taking transaction"
        );
    }
    assert!(calls(
        body(BACKUP, "restore_backup"),
        "restore_from_backup_source"
    ));
    assert!(calls(
        body(BACKUP, "restore_from_backup_source"),
        ".restore(tine_store::EditKind::ReplacePage"
    ));
    for (file, source) in [
        ("src-tauri/src/backup.rs", BACKUP_SNAPSHOT),
        ("src-tauri/src/backup/restore.rs", BACKUP),
    ] {
        if let Err(why) = store_entries_take_a_kind(source) {
            panic!("OG-RULES Rule 8: {file}: {why}; exemplar src-tauri/src/backup/restore.rs");
        }
    }
}

#[test]
fn writer_guard_rejects_a_missing_kind_path() {
    let altered = "fn trash_journal_file() { store.page_plan(None); }";
    assert!(!calls(
        body(altered, "trash_journal_file"),
        "page_plan(Some(tine_store::EditKind::DeletePage))"
    ));
    let kinded =
        "fn trash_journal_file() { store.page_plan(Some(tine_store::EditKind::DeletePage)); }";
    assert!(calls(
        body(kinded, "trash_journal_file"),
        "page_plan(Some(tine_store::EditKind::DeletePage))"
    ));
}

#[test]
fn backup_census_rejects_a_writer_without_a_kind() {
    let kindless =
        "fn snapshot_repair() { store.transaction(None).unwrap(); }\n#[cfg(test)]\nmod tests {}";
    assert!(store_entries_take_a_kind(kindless).is_err());
    let restore = "fn r() { store.restore(files, None) }";
    assert!(store_entries_take_a_kind(restore).is_err());
    let kinded = "fn r() { store.transaction(Some(tine_store::EditKind::ReplacePage)) }";
    assert!(store_entries_take_a_kind(kinded).is_ok());
    let test_only = "fn r() {}\n#[cfg(test)]\nmod tests { fn t() { store.transaction(None); } }";
    assert!(store_entries_take_a_kind(test_only).is_ok());
}

use super::*;
use tine_text::doc;

#[test]
fn review_json_omits_two_way_fields_and_serializes_three_way_suggestions() {
    let base = parse("- first shared line here\n- second shared line here\n");
    let mine = parse("- first shared line herz\n- second shared line here\n");
    let theirs = parse("- first shared line here\n- second shared line herz\n");
    let two_way = serde_json::to_value(diff_docs(&mine, &theirs)).unwrap();
    assert!(two_way.get("three_way").is_none());
    assert!(two_way["rows"][0].get("suggestion").is_none());
    let three_way = serde_json::to_value(diff3_docs(&base, &mine, &theirs)).unwrap();
    assert_eq!(three_way["three_way"], true);
    assert_eq!(three_way["rows"][0]["suggestion"], "mine");
    assert_eq!(three_way["rows"][1]["suggestion"], "theirs");
}

fn diff3_docs(base: &Document, mine: &Document, theirs: &Document) -> SyncConflictDiff {
    super::diff3_docs(base, mine, theirs, None)
}

fn diff3_docs_with_artifact(
    base: &Document,
    mine: &Document,
    theirs: &Document,
    artifact: Option<&Document>,
) -> SyncConflictDiff {
    super::diff3_docs(base, mine, theirs, artifact)
}

fn parse(s: &str) -> doc::Document {
    doc::parse(s)
}

fn kinds(rows: &[DiffRow]) -> Vec<(String, RowKind)> {
    let mut out = Vec::new();
    fn rec(rows: &[DiffRow], out: &mut Vec<(String, RowKind)>) {
        for r in rows {
            out.push((r.id.clone(), r.kind));
            rec(&r.children, out);
        }
    }
    rec(rows, &mut out);
    out
}

#[test]
fn identical_docs_are_all_unchanged() {
    let a = parse("- one\n- two\n\t- child\n");
    let d = diff_docs(&a, &a);
    assert!(d.blocks_identical);
    assert!(d.rows.iter().all(|r| r.kind == RowKind::Unchanged));
    assert!(!d.pre_differs);
}

#[test]
fn lcs_budget_stays_at_the_measured_ceiling() {
    // Audit 2026-08-24: at a 1e6 budget the exact branch spent ~0.95 s on
    // an all-conflicted 1000×1000 sibling pair while the patience fallback
    // handled 1001×1001 in 14 ms. Raising the budget re-opens that cliff.
    assert!(MAX_LCS_COMPARISONS <= 250_000);
}

#[test]
fn alignment_agrees_on_both_sides_of_the_lcs_budget() {
    // 500×500 = 250_000 runs the exact branch, 501×501 the patience
    // fallback; on a pair whose shared anchors are unique both must find
    // the same alignment (shared rows unchanged, the rest added/removed).
    for n in [500usize, 501] {
        let mine: String = (0..n)
            .map(|i| {
                if i % 2 == 0 {
                    format!("- shared anchor {i}\n")
                } else {
                    format!("- winner only {i}\n")
                }
            })
            .collect();
        let theirs: String = (0..n)
            .map(|i| {
                if i % 2 == 0 {
                    format!("- shared anchor {i}\n")
                } else {
                    format!("- conflict only {i}\n")
                }
            })
            .collect();
        let d = diff_docs(&parse(&mine), &parse(&theirs));
        let k = kinds(&d.rows);
        let count = |kind: RowKind| k.iter().filter(|(_, x)| *x == kind).count();
        let shared = n.div_ceil(2);
        assert_eq!(count(RowKind::Unchanged), shared, "n = {n}");
        assert_eq!(count(RowKind::Added), n - shared, "n = {n}");
        assert_eq!(count(RowKind::Removed), n - shared, "n = {n}");
    }
}

#[test]
fn similarity_pairing_is_bounded_on_giant_single_line_blocks() {
    // A single-line block's "first line" is its whole body. Before the
    // similarity key cap this pair cost ~92 s (audit 2026-08-24, 256 KB);
    // with the cap the equal capped prefixes still pair the rows.
    let filler = "x".repeat(256 * 1024);
    let mine = format!("- {filler} left\n");
    let theirs = format!("- {filler} right\n");
    let start = std::time::Instant::now();
    let d = diff_docs(&parse(&mine), &parse(&theirs));
    assert!(
        d.rows.iter().any(|r| r.kind == RowKind::Modified),
        "capped keys share a 512-char prefix and must still pair"
    );
    assert!(
        start.elapsed() < std::time::Duration::from_secs(5),
        "similarity must not be quadratic in first-line length"
    );
}

#[test]
fn added_and_removed_without_ids() {
    // winner has A, B; conflict has A, C.  B is added (winner-only), C removed.
    let mine = parse("- alpha\n- beta\n");
    let theirs = parse("- alpha\n- gamma\n");
    let d = diff_docs(&mine, &theirs);
    let k = kinds(&d.rows);
    // alpha unchanged; beta vs gamma are dissimilar → Added + Removed
    assert_eq!(k[0].1, RowKind::Unchanged);
    let has_added = k.iter().any(|(_, kind)| *kind == RowKind::Added);
    let has_removed = k.iter().any(|(_, kind)| *kind == RowKind::Removed);
    assert!(has_added && has_removed, "kinds: {k:?}");
    assert!(!d.blocks_identical);
}

#[test]
fn large_unrelated_flat_conflict_uses_bounded_fallback_without_data_loss() {
    let mine: Vec<DocBlock> = (0..1100)
        .map(|i| DocBlock::new(format!("mine unique block {i}")))
        .collect();
    let theirs: Vec<DocBlock> = (0..1100)
        .map(|i| DocBlock::new(format!("theirs unrelated block {i}")))
        .collect();
    let rows = diff_blocks(&mine, &theirs);
    assert_eq!(rows.len(), 2200);
    assert_eq!(
        rows.iter().filter(|row| row.kind == RowKind::Added).count(),
        1100
    );
    assert_eq!(
        rows.iter()
            .filter(|row| row.kind == RowKind::Removed)
            .count(),
        1100
    );
    assert_eq!(
        merge_blocks(&mine, &theirs, &std::collections::HashMap::new()).unwrap(),
        [mine, theirs].concat()
    );
}

#[test]
fn modified_by_similar_first_line() {
    let mine = parse("- the quick brown fox jumps\n");
    let theirs = parse("- the quick brown fox leaps\n");
    let d = diff_docs(&mine, &theirs);
    assert_eq!(d.rows.len(), 1);
    assert_eq!(d.rows[0].kind, RowKind::Modified);
}

#[test]
fn modified_matched_by_id_even_when_text_differs() {
    // Same id::, very different text → matched as Modified (id anchor), not
    // Added+Removed.
    let mine = parse("- hello world\n  id:: aaaaaaaa-0000-0000-0000-0000000000ab\n");
    let theirs = parse("- totally rewritten line\n  id:: aaaaaaaa-0000-0000-0000-0000000000ab\n");
    let d = diff_docs(&mine, &theirs);
    assert_eq!(d.rows.len(), 1);
    assert_eq!(d.rows[0].kind, RowKind::Modified);
}

#[test]
fn child_change_recurses() {
    // A small edit in one child (one typo) → the child pairs as Modified via
    // similarity, and its parent is Modified because its subtree changed.
    let mine = parse("- parent\n\t- the first child\n\t- the second child line\n");
    let theirs = parse("- parent\n\t- the first child\n\t- the second child lyne\n");
    let d = diff_docs(&mine, &theirs);
    assert_eq!(d.rows.len(), 1);
    assert_eq!(d.rows[0].kind, RowKind::Modified);
    let ck = kinds(&d.rows[0].children);
    assert!(ck.iter().any(|(_, k)| *k == RowKind::Unchanged), "{ck:?}");
    assert!(ck.iter().any(|(_, k)| *k == RowKind::Modified), "{ck:?}");
}

#[test]
fn large_child_edit_shows_add_remove_not_wrong_pairing() {
    // A change too big to be confidently the "same" block → add+remove, never a
    // misleading Modified pairing (the plan's data-safety default).
    let mine = parse("- parent\n\t- kid two\n");
    let theirs = parse("- parent\n\t- kid TWO totally rewritten and much longer now\n");
    let d = diff_docs(&mine, &theirs);
    let ck = kinds(&d.rows[0].children);
    assert!(ck.iter().any(|(_, k)| *k == RowKind::Added), "{ck:?}");
    assert!(ck.iter().any(|(_, k)| *k == RowKind::Removed), "{ck:?}");
    assert!(!ck.iter().any(|(_, k)| *k == RowKind::Modified), "{ck:?}");
}

#[test]
fn reordered_blocks_keep_one_anchor() {
    // winner: A B C ; conflict: A C B  → LCS keeps A and one of B/C as anchors,
    // the other becomes an Added/Removed pair. No crash, order preserved.
    let mine = parse("- aaa\n- bbb\n- ccc\n");
    let theirs = parse("- aaa\n- ccc\n- bbb\n");
    let d = diff_docs(&mine, &theirs);
    assert_eq!(
        d.rows
            .iter()
            .filter(|r| r.kind == RowKind::Unchanged)
            .count()
            >= 2,
        true
    );
    assert!(!d.blocks_identical);
}

// --- merge -------------------------------------------------------------

use std::collections::HashMap;

fn raws(blocks: &[DocBlock]) -> Vec<String> {
    blocks
        .iter()
        .map(|b| b.raw().lines().next().unwrap_or("").to_string())
        .collect()
}

#[test]
fn merge_default_keeps_both_sides() {
    // L9-03: omitted choices never silently discard an external edit.
    let mine = parse("- alpha\n- the quick brown fox jumps\n- winner only\n");
    let theirs = parse("- alpha\n- the quick brown fox leaps\n- conflict only\n");
    let merged = merge_blocks(&mine.roots, &theirs.roots, &HashMap::new()).unwrap();
    assert_eq!(
        raws(&merged),
        vec![
            "alpha",
            "the quick brown fox jumps",
            "the quick brown fox leaps",
            "winner only",
            "conflict only"
        ]
    );
}

#[test]
fn merge_keep_theirs_on_modified() {
    let mine = parse("- the quick brown fox jumps\n");
    let theirs = parse("- the quick brown fox leaps\n");
    // The single modified root has id "0".
    let dec = HashMap::from([("0".to_string(), "theirs".to_string())]);
    let merged = merge_blocks(&mine.roots, &theirs.roots, &dec).unwrap();
    assert_eq!(raws(&merged), vec!["the quick brown fox leaps"]);
}

#[test]
fn merge_pull_in_removed_block() {
    // Removed (conflict-only) block pulled in with keep-theirs.
    let mine = parse("- alpha\n");
    let theirs = parse("- alpha\n- conflict only line\n");
    let d = diff_docs(&mine, &theirs);
    // Find the Removed row's id.
    let removed_id = d
        .rows
        .iter()
        .find(|r| r.kind == RowKind::Removed)
        .map(|r| r.id.clone())
        .expect("a removed row");
    let dec = HashMap::from([(removed_id, "theirs".to_string())]);
    let merged = merge_blocks(&mine.roots, &theirs.roots, &dec).unwrap();
    assert_eq!(raws(&merged), vec!["alpha", "conflict only line"]);
}

#[test]
fn merge_keep_both_strips_duplicate_id() {
    // Same id::, both kept → the conflict copy loses the id:: so it doesn't
    // duplicate the winner's on disk.
    let mine = parse("- winner text\n  id:: aaaaaaaa-0000-0000-0000-0000000000cd\n");
    let theirs = parse("- their text\n  id:: aaaaaaaa-0000-0000-0000-0000000000cd\n");
    let dec = HashMap::from([("0".to_string(), "both".to_string())]);
    let merged = merge_blocks(&mine.roots, &theirs.roots, &dec).unwrap();
    assert_eq!(merged.len(), 2);
    // Winner keeps its id::; the pulled-in copy does not.
    assert!(merged[0]
        .raw()
        .contains("id:: aaaaaaaa-0000-0000-0000-0000000000cd"));
    assert!(
        !merged[1].raw().contains("id::"),
        "dup id leaked: {:?}",
        merged[1].raw()
    );
    assert!(merged[1].raw().contains("their text"));
}

#[test]
fn merge_keep_both_preserves_custom_id_distinct_ids_and_nonprimary_drawers() {
    let u = "6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f";
    let v = "750e8400-e29b-41d4-a716-446655440000";
    let dec = HashMap::from([("0".to_string(), "both".to_string())]);
    for (org, mine_raw, theirs_raw, want_theirs) in [
        // Markdown drawer: readable legacy drawer gives sync no authority to delete visible text.
        (
            false,
            format!("mine\nid:: {u}"),
            format!("theirs\n:PROPERTIES:\n:id: {u}\n:custom_id: keep\n:END:"),
            format!("theirs\n:PROPERTIES:\n:id: {u}\n:custom_id: keep\n:END:"),
        ),
        // Ordinary primary id alongside custom_id or later distinct id: strip only the held id row.
        (
            false,
            format!("mine\nid:: {u}"),
            format!("theirs\nid:: {u}\ncustom_id:: keep"),
            "theirs\ncustom_id:: keep".to_string(),
        ),
        (
            false,
            format!("mine\nid:: {u}"),
            format!("theirs\nid:: {u}\nid:: {v}"),
            format!("theirs\nid:: {v}"),
        ),
        // Blank-led id with custom_id or distinct id: preserve blank, custom_id, and V.
        (
            false,
            format!("mine\nid:: {u}"),
            format!("theirs\nid:: \nid:: {u}\ncustom_id:: keep"),
            "theirs\nid:: \ncustom_id:: keep".to_string(),
        ),
        (
            false,
            format!("mine\nid:: {u}"),
            format!("theirs\nid:: \nid:: {u}\nid:: {v}"),
            format!("theirs\nid:: \nid:: {v}"),
        ),
        // Duplicate of the same held id: remove both copies.
        (
            false,
            format!("mine\nid:: {u}"),
            format!("theirs\nid:: {u}\nid:: {u}"),
            "theirs".to_string(),
        ),
        // Org head drawer with custom_id or distinct id: keep non-held rows.
        (
            true,
            format!("mine\n:PROPERTIES:\n:id: {u}\n:END:"),
            format!("theirs\n:PROPERTIES:\n:id: {u}\n:custom_id: keep\n:END:"),
            "theirs\n:PROPERTIES:\n:custom_id: keep\n:END:".to_string(),
        ),
        (
            true,
            format!("mine\n:PROPERTIES:\n:id: {u}\n:END:"),
            format!("theirs\n:PROPERTIES:\n:id: {u}\n:id: {v}\n:END:"),
            format!("theirs\n:PROPERTIES:\n:id: {v}\n:END:"),
        ),
        // Org head drawer with only held id: drawer is emptied and removed.
        (
            true,
            format!("mine\n:PROPERTIES:\n:id: {u}\n:END:"),
            format!("theirs\n:PROPERTIES:\n:id: {u}\n:END:"),
            "theirs".to_string(),
        ),
        // Org post-LOGBOOK drawer: non-primary, left untouched like develop.
        (
            true,
            format!("mine\n:PROPERTIES:\n:id: {u}\n:END:"),
            format!("theirs\n:LOGBOOK:\n:END:\n:PROPERTIES:\n:id: {u}\n:custom_id: keep\n:END:"),
            format!("theirs\n:LOGBOOK:\n:END:\n:PROPERTIES:\n:id: {u}\n:custom_id: keep\n:END:"),
        ),
    ] {
        let mut mine = DocBlock::new(mine_raw.clone());
        let mut theirs = DocBlock::new(theirs_raw.clone());
        mine.set_org(org);
        theirs.set_org(org);
        let result = merge_blocks(
            std::slice::from_ref(&mine),
            std::slice::from_ref(&theirs),
            &dec,
        );
        if want_theirs == theirs_raw {
            assert_eq!(result.unwrap_err().row, "0");
            let unheld = merge_blocks(&[], &[theirs], &dec).unwrap();
            assert_eq!(unheld[0].raw(), want_theirs);
            continue;
        }
        let merged = result.unwrap();
        assert_eq!(merged.len(), 2, "org={org} theirs={theirs_raw:?}");
        assert_eq!(merged[0].raw(), mine_raw, "org={org}");
        assert_eq!(
            merged[1].raw(),
            want_theirs,
            "org={org} theirs={theirs_raw:?}"
        );
    }
    // Incoming-only descendant holding an already-owned id follows the same rule.
    let mut parent = DocBlock::new("parent");
    let mut child = DocBlock::new(format!(
        "child\n:PROPERTIES:\n:id: {u}\n:custom_id: keep\n:END:"
    ));
    child.set_org(false);
    parent.children.push(child);
    let mine = vec![DocBlock::new(format!("mine\nid:: {u}"))];
    assert!(merge_blocks(&mine, std::slice::from_ref(&parent), &HashMap::new()).is_err());
    let merged = merge_blocks(&[DocBlock::new("zzz")], &[parent], &HashMap::new()).unwrap();
    assert_eq!(
        merged[1].children[0].raw(),
        format!("child\n:PROPERTIES:\n:id: {u}\n:custom_id: keep\n:END:")
    );
}

#[test]
fn merge_keep_both_preserves_later_distinct_id_even_when_held_elsewhere() {
    let u = "6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f";
    let v = "750e8400-e29b-41d4-a716-446655440000";
    let make = |raw: String, org: bool| {
        let mut b = DocBlock::new(raw);
        b.set_org(org);
        b
    };

    // Mine holds both U and V on two retained root blocks (so page-wide `owned` = {U, V}).
    // Keep Both on block 0 must drop only block 0's own winning id (U), never a later distinct V.
    let dec = HashMap::from([("0".to_string(), "both".to_string())]);
    for (org, mine_u, mine_v, theirs_u, want_copy) in [
        // Blank-led Markdown with later distinct V held elsewhere.
        (
            false,
            format!("mine-u\nid:: {u}"),
            format!("mine-v\nid:: {v}"),
            format!("theirs-u\nid:: \nid:: {u}\nid:: {v}"),
            format!("theirs-u\nid:: \nid:: {v}"),
        ),
        // Blank-led Markdown with repeated later distinct V rows.
        (
            false,
            format!("mine-u\nid:: {u}"),
            format!("mine-v\nid:: {v}"),
            format!("theirs-u\nid:: \nid:: {u}\nid:: {v}\nid:: {v}"),
            format!("theirs-u\nid:: \nid:: {v}\nid:: {v}"),
        ),
        // Non-blank-led Markdown with later distinct V held elsewhere.
        (
            false,
            format!("mine-u\nid:: {u}"),
            format!("mine-v\nid:: {v}"),
            format!("theirs-u\nid:: {u}\nid:: {v}"),
            format!("theirs-u\nid:: {v}"),
        ),
        // Blank-led Org head drawer with later distinct V held elsewhere.
        (
            true,
            format!("mine-u\n:PROPERTIES:\n:id: {u}\n:END:"),
            format!("mine-v\n:PROPERTIES:\n:id: {v}\n:END:"),
            format!("theirs-u\n:PROPERTIES:\n:id:\n:id: {u}\n:id: {v}\n:END:"),
            format!("theirs-u\n:PROPERTIES:\n:id:\n:id: {v}\n:END:"),
        ),
        // Blank-led Org head drawer with repeated later distinct V rows.
        (
            true,
            format!("mine-u\n:PROPERTIES:\n:id: {u}\n:END:"),
            format!("mine-v\n:PROPERTIES:\n:id: {v}\n:END:"),
            format!("theirs-u\n:PROPERTIES:\n:id:\n:id: {u}\n:id: {v}\n:id: {v}\n:END:"),
            format!("theirs-u\n:PROPERTIES:\n:id:\n:id: {v}\n:id: {v}\n:END:"),
        ),
        // Non-blank-led Org head drawer with later distinct V held elsewhere.
        (
            true,
            format!("mine-u\n:PROPERTIES:\n:id: {u}\n:END:"),
            format!("mine-v\n:PROPERTIES:\n:id: {v}\n:END:"),
            format!("theirs-u\n:PROPERTIES:\n:id: {u}\n:id: {v}\n:END:"),
            format!("theirs-u\n:PROPERTIES:\n:id: {v}\n:END:"),
        ),
        // Blank-led duplicate of own winning id drops both U rows and keeps blank + V.
        (
            false,
            format!("mine-u\nid:: {u}"),
            format!("mine-v\nid:: {v}"),
            format!("theirs-u\nid:: \nid:: {u}\nid:: {u}\nid:: {v}"),
            format!("theirs-u\nid:: \nid:: {v}"),
        ),
        // Org head drawer stripped without touching a later prose body drawer with the same id.
        (
            true,
            format!("mine-u\n:PROPERTIES:\n:id: {u}\n:END:"),
            format!("mine-v\n:PROPERTIES:\n:id: {v}\n:END:"),
            format!("theirs-u\n:PROPERTIES:\n:id: {u}\n:END:\nbody\n:PROPERTIES:\n:id: {u}\n:END:"),
            format!("theirs-u\nbody\n:PROPERTIES:\n:id: {u}\n:END:"),
        ),
    ] {
        let mine = vec![make(mine_u.clone(), org), make(mine_v.clone(), org)];
        let theirs = vec![make(theirs_u.clone(), org), make(mine_v.clone(), org)];
        let result = merge_blocks(&mine, &theirs, &dec);
        if want_copy.contains(v) {
            assert_eq!(result.unwrap_err().row, "0");
            let merged = merge_blocks(&mine[..1], &theirs[..1], &dec).unwrap();
            assert_eq!(merged.len(), 2);
            assert_eq!(merged[0].raw(), mine_u);
            assert_eq!(merged[1].raw(), want_copy, "org={org} theirs={theirs_u:?}");
            let keep = HashMap::from([("0".to_string(), "mine".to_string())]);
            let resolved = merge_blocks(&mine, &theirs, &keep).unwrap();
            assert_eq!(resolved[1].raw(), mine_v);
            continue;
        }
        let merged = result.unwrap();
        assert_eq!(merged.len(), 3, "org={org} theirs={theirs_u:?}");
        assert_eq!(merged[0].raw(), mine_u);
        assert_eq!(merged[1].raw(), want_copy, "org={org} theirs={theirs_u:?}");
        assert_eq!(merged[2].raw(), mine_v);
    }

    // A retained descendant blocks the resolve. Removing that holder frees V.
    for (org, mine_parent_raw, mine_child_raw, theirs_raw, want_copy) in [
        (
            false,
            format!("mine-u\nid:: {u}"),
            format!("child-v\nid:: {v}"),
            format!("theirs-u\nid:: \nid:: {u}\nid:: {v}"),
            format!("theirs-u\nid:: \nid:: {v}"),
        ),
        (
            true,
            format!("mine-u\n:PROPERTIES:\n:id: {u}\n:END:"),
            format!("child-v\n:PROPERTIES:\n:id: {v}\n:END:"),
            format!("theirs-u\n:PROPERTIES:\n:id:\n:id: {u}\n:id: {v}\n:END:"),
            format!("theirs-u\n:PROPERTIES:\n:id:\n:id: {v}\n:END:"),
        ),
    ] {
        let mut mine_parent = make(mine_parent_raw, org);
        mine_parent.children.push(make(mine_child_raw, org));
        let theirs = vec![make(theirs_raw.clone(), org)];
        let held = merge_blocks(std::slice::from_ref(&mine_parent), &theirs, &dec);
        assert_eq!(held.unwrap_err().row, "0");
        mine_parent.children.clear();
        let merged = merge_blocks(&[mine_parent], &theirs, &dec).unwrap();
        assert_eq!(merged.len(), 2, "org={org} theirs={theirs_raw:?}");
        assert_eq!(merged[1].raw(), want_copy, "org={org}");
    }

    // Incoming-only block (`Node::Theirs`) and its descendant use the same rule when both U and V
    // are owned elsewhere (under a retained root block on `mine`).
    for (org, mine_u, mine_v, incoming_raw, want_incoming) in [
        (
            false,
            format!("mine-u\nid:: {u}"),
            format!("mine-v\nid:: {v}"),
            format!("incoming\nid:: \nid:: {u}\nid:: {v}"),
            format!("incoming\nid:: \nid:: {v}"),
        ),
        (
            true,
            format!("mine-u\n:PROPERTIES:\n:id: {u}\n:END:"),
            format!("mine-v\n:PROPERTIES:\n:id: {v}\n:END:"),
            format!("incoming\n:PROPERTIES:\n:id:\n:id: {u}\n:id: {v}\n:END:"),
            format!("incoming\n:PROPERTIES:\n:id:\n:id: {v}\n:END:"),
        ),
    ] {
        let mut holder = make("holder".to_string(), org);
        holder.children.push(make(mine_u, org));
        holder.children.push(make(mine_v, org));
        let mut incoming_parent = make(incoming_raw.clone(), org);
        incoming_parent.children.push(make(incoming_raw, org));
        let resolve = |holder: &DocBlock, parent: &DocBlock| {
            merge_blocks(
                std::slice::from_ref(holder),
                std::slice::from_ref(parent),
                &HashMap::new(),
            )
        };
        assert!(resolve(&holder, &incoming_parent).is_err());
        holder.children.pop();
        assert!(resolve(&holder, &incoming_parent).is_err());
        let child = incoming_parent.children.pop().unwrap();
        let merged = resolve(&holder, &incoming_parent).unwrap();
        assert_eq!(merged.len(), 2, "org={org}");
        assert_eq!(merged[1].raw(), want_incoming, "org={org} root");
        let mut parent = make("incoming parent".to_string(), org);
        parent.children.push(child);
        let merged = resolve(&holder, &parent).unwrap();
        assert_eq!(
            merged[1].children[0].raw(),
            want_incoming,
            "org={org} child"
        );
    }
}

// --- 3-way (diff3 against a base) ---------------------------------------

#[test]
fn copies_respect_the_confirmed_proposals_id_instead_of_mines() {
    let (base, mine, mut theirs) = overlapping();
    let v = "750e8400-e29b-41d4-a716-446655440000";
    let artifact = parse(&format!("- the quick brown fox leapt\n  id:: {v}\n"));
    let incoming = parse(&format!("- former owner\n{ID}- new owner\n  id:: {v}\n"));
    theirs.roots[0].children = incoming.roots;
    let review = diff3_docs_with_artifact(&base, &mine, &theirs, Some(&artifact));
    assert_eq!(
        review.rows[0].merged.as_ref().unwrap().text,
        artifact.roots[0].raw()
    );
    let merged = merge_blocks3(
        Some(&base.roots),
        &mine.roots,
        &theirs.roots,
        Some(&artifact.roots),
        &HashMap::from([("0".to_string(), "merged".to_string())]),
    )
    .unwrap();
    assert_eq!(merged[0].raw(), artifact.roots[0].raw());
    assert_eq!(
        merged[0].children[0].raw(),
        theirs.roots[0].children[0].raw()
    );
    assert_eq!(merged[0].children[1].raw(), "new owner");
}

/// Flatten (kind, verdict, suggestion) over the whole row tree.
fn table(rows: &[DiffRow]) -> Vec<(RowKind, Option<Diff3Verdict>, Option<String>)> {
    let mut out = Vec::new();
    fn rec(rows: &[DiffRow], out: &mut Vec<(RowKind, Option<Diff3Verdict>, Option<String>)>) {
        for r in rows {
            out.push((
                r.kind,
                r.verdict,
                serde_json::json!(r.suggestion).as_str().map(str::to_owned),
            ));
            rec(&r.children, out);
        }
    }
    rec(rows, &mut out);
    out
}

#[test]
fn diff3_identical_sides_have_no_verdicts() {
    let base = parse("- one\n- two\n");
    let d = diff3_docs(&base, &base, &base);
    assert!(d.three_way);
    assert!(d.blocks_identical);
    assert!(table(&d.rows)
        .iter()
        .all(|(_, v, s)| v.is_none() && s.is_none()));
}

#[test]
fn diff3_mine_only_edit_suggests_mine() {
    let base = parse("- alpha\n- the quick brown fox jumps\n");
    let mine = parse("- alpha\n- the quick brown fox JUMPED\n");
    let theirs = base.clone();
    let d = diff3_docs(&base, &mine, &theirs);
    let t = table(&d.rows);
    assert!(
        t.iter().any(|(k, v, s)| *k == RowKind::Modified
            && *v == Some(Diff3Verdict::MineOnly)
            && s.as_deref() == Some("mine")),
        "{t:?}"
    );
}

#[test]
fn diff3_theirs_only_edit_suggests_theirs() {
    let base = parse("- alpha\n- the quick brown fox jumps\n");
    let mine = base.clone();
    let theirs = parse("- alpha\n- the quick brown fox LEAPT\n");
    let d = diff3_docs(&base, &mine, &theirs);
    let t = table(&d.rows);
    assert!(
        t.iter().any(|(k, v, s)| *k == RowKind::Modified
            && *v == Some(Diff3Verdict::TheirsOnly)
            && s.as_deref() == Some("theirs")),
        "{t:?}"
    );
}

#[test]
fn diff3_both_edited_is_a_true_conflict_without_suggestion() {
    let base = parse("- the quick brown fox jumps\n");
    let mine = parse("- the quick brown fox jumped\n");
    let theirs = parse("- the quick brown fox leaped\n");
    let d = diff3_docs(&base, &mine, &theirs);
    let t = table(&d.rows);
    assert_eq!(t.len(), 1, "{t:?}");
    assert_eq!(t[0].1, Some(Diff3Verdict::BothChanged));
    assert_eq!(t[0].2, None);
}

#[test]
fn diff3_independent_edits_to_different_blocks_suggest_each_side() {
    // The genuinely mergeable case: mine edited block one, theirs edited
    // block two — both rows get a confident suggestion.
    let base = parse("- first shared line here\n- second shared line here\n");
    let mine = parse("- first shared line herz\n- second shared line here\n");
    let theirs = parse("- first shared line here\n- second shared line herz\n");
    let d = diff3_docs(&base, &mine, &theirs);
    let suggestions: Vec<Option<String>> = table(&d.rows).into_iter().map(|(_, _, s)| s).collect();
    assert_eq!(
        suggestions,
        vec![Some("mine".to_string()), Some("theirs".to_string())],
        "{:?}",
        table(&d.rows)
    );
}

#[test]
fn diff3_addition_by_each_side_is_kept() {
    // mine added a block absent from base → Added row suggests keeping it.
    let base = parse("- alpha\n");
    let mine = parse("- alpha\n- winner addition\n");
    let theirs = parse("- alpha\n- copy addition\n");
    let d = diff3_docs(&base, &mine, &theirs);
    let t = table(&d.rows);
    assert!(
        t.iter().any(|(k, v, s)| *k == RowKind::Added
            && *v == Some(Diff3Verdict::MineOnly)
            && s.as_deref() == Some("mine")),
        "{t:?}"
    );
    // theirs added one too → Removed row suggests pulling it in.
    assert!(
        t.iter().any(|(k, v, s)| *k == RowKind::Removed
            && *v == Some(Diff3Verdict::TheirsOnly)
            && s.as_deref() == Some("theirs")),
        "{t:?}"
    );
}

#[test]
fn diff3_deletion_by_theirs_of_unchanged_block_suggests_the_deletion() {
    // theirs deleted a block mine left untouched → the Added row (winner-
    // only) is really a theirs-side deletion → suggest "theirs" (drop).
    let base = parse("- alpha\n- doomed block\n");
    let mine = base.clone();
    let theirs = parse("- alpha\n");
    let d = diff3_docs(&base, &mine, &theirs);
    let t = table(&d.rows);
    assert!(
        t.iter().any(|(k, v, s)| *k == RowKind::Added
            && *v == Some(Diff3Verdict::TheirsOnly)
            && s.as_deref() == Some("theirs")),
        "{t:?}"
    );
}

#[test]
fn diff3_deletion_by_mine_of_unchanged_block_suggests_skipping() {
    // mine deleted it, theirs still has it unchanged → Removed row suggests
    // "mine" (keep it deleted).
    let base = parse("- alpha\n- gone from winner\n");
    let mine = parse("- alpha\n");
    let theirs = base.clone();
    let d = diff3_docs(&base, &mine, &theirs);
    let t = table(&d.rows);
    assert!(
        t.iter().any(|(k, v, s)| *k == RowKind::Removed
            && *v == Some(Diff3Verdict::MineOnly)
            && s.as_deref() == Some("mine")),
        "{t:?}"
    );
}

#[test]
fn diff3_delete_vs_edit_is_a_conflict() {
    // mine edited the block, theirs deleted it → both changed → no suggestion.
    let base = parse("- alpha\n- contested block text\n");
    let mine = parse("- alpha\n- contested block texz\n");
    let theirs = parse("- alpha\n");
    let d = diff3_docs(&base, &mine, &theirs);
    let t = table(&d.rows);
    assert!(
        t.iter().any(|(k, v, s)| *k == RowKind::Added
            && *v == Some(Diff3Verdict::BothChanged)
            && s.is_none()),
        "{t:?}"
    );
}

#[test]
fn diff3_move_by_theirs_suggests_enacting_the_move() {
    // theirs moved B after C; base == mine. The diff shows B as an Added
    // (old position) + Removed (new position) pair; 3-way suggests "theirs"
    // on BOTH rows — drop at the old spot, pull in at the new — which
    // together enact the move.
    let base = parse("- aaa\n- bbb\n- ccc\n");
    let mine = base.clone();
    let theirs = parse("- aaa\n- ccc\n- bbb\n");
    let d = diff3_docs(&base, &mine, &theirs);
    let t = table(&d.rows);
    let added: Vec<_> = t.iter().filter(|(k, _, _)| *k == RowKind::Added).collect();
    let removed: Vec<_> = t
        .iter()
        .filter(|(k, _, _)| *k == RowKind::Removed)
        .collect();
    assert_eq!(added.len(), 1, "{t:?}");
    assert_eq!(removed.len(), 1, "{t:?}");
    assert_eq!(added[0].2.as_deref(), Some("theirs"), "{t:?}");
    assert_eq!(removed[0].2.as_deref(), Some("theirs"), "{t:?}");
}

#[test]
fn diff3_nested_child_edit_classifies_the_child_not_the_parent() {
    let base = parse("- parent\n\t- the first child line\n\t- the second child line\n");
    let mine = base.clone();
    let theirs = parse("- parent\n\t- the first child line\n\t- the second child lyne\n");
    let d = diff3_docs(&base, &mine, &theirs);
    // Parent row: modified subtree but identical body → no row verdict.
    assert_eq!(d.rows.len(), 1);
    assert_eq!(d.rows[0].kind, RowKind::Modified);
    assert_eq!(d.rows[0].verdict, None);
    let ct = table(&d.rows[0].children);
    assert!(
        ct.iter().any(|(k, v, s)| *k == RowKind::Modified
            && *v == Some(Diff3Verdict::TheirsOnly)
            && s.as_deref() == Some("theirs")),
        "{ct:?}"
    );
}

#[test]
fn two_way_diff_carries_no_suggestions() {
    // The 2-way path stays suggestion-free — the fallback when no base exists.
    let mine = parse("- the quick brown fox jumps\n");
    let theirs = parse("- the quick brown fox leaps\n");
    let d = diff_docs(&mine, &theirs);
    assert!(!d.three_way);
    assert!(table(&d.rows)
        .iter()
        .all(|(_, v, s)| v.is_none() && s.is_none()));
}

#[test]
fn merge_drop_added_block() {
    let mine = parse("- alpha\n- winner only\n");
    let theirs = parse("- alpha\n");
    let d = diff_docs(&mine, &theirs);
    let added_id = d
        .rows
        .iter()
        .find(|r| r.kind == RowKind::Added)
        .map(|r| r.id.clone())
        .expect("an added row");
    let dec = HashMap::from([(added_id, "theirs".to_string())]); // drop it
    let merged = merge_blocks(&mine.roots, &theirs.roots, &dec).unwrap();
    assert_eq!(raws(&merged), vec!["alpha"]);
}

// --- the fourth outcome: a proposed merged body --------------------------

const ID: &str = "  id:: aaaaaaaa-0000-0000-0000-0000000000ab\n";

/// Flagship: mine deleted the trailing " 5", theirs appended " kk" right
/// after it. The two hunks only TOUCH, so the relaxed rule composes them.
#[test]
fn diff3_disjoint_edits_offer_a_merged_body() {
    let base = parse(&format!("- Desktop 5\n{ID}"));
    let mine = parse(&format!("- Desktop\n{ID}"));
    let theirs = parse(&format!("- Desktop 5 kk\n{ID}"));
    let d = diff3_docs(&base, &mine, &theirs);
    assert_eq!(d.rows.len(), 1);
    let row = &d.rows[0];
    assert_eq!(row.kind, RowKind::Modified);
    assert_eq!(row.verdict, Some(Diff3Verdict::BothChanged));
    assert_eq!(serde_json::json!(row.suggestion).as_str(), Some("merged"));
    let proposal = row.merged.as_ref().expect("a merged proposal");
    assert_eq!(proposal.source, MergedSource::Computed);
    assert!(
        proposal.text.starts_with("Desktop kk"),
        "{:?}",
        proposal.text
    );
    // The DTO the window receives.
    let wire = serde_json::to_value(row).unwrap();
    assert_eq!(wire["suggestion"], "merged");
    assert_eq!(wire["merged"]["source"], "computed");
    assert_eq!(wire["merged"]["text"], proposal.text.as_str());
    // Absent, not null, on rows without a proposal (the field is skipped).
    let plain = serde_json::to_value(&diff_docs(&mine, &theirs).rows[0]).unwrap();
    assert!(plain.get("merged").is_none(), "{plain}");
}

/// Argument order must not change the proposal: `compose` orders hunks by
/// their base range, not by which side produced them.
#[test]
fn diff3_merged_body_is_the_same_with_the_sides_swapped() {
    let base = parse(&format!("- Desktop 5\n{ID}"));
    let mine = parse(&format!("- Desktop\n{ID}"));
    let theirs = parse(&format!("- Desktop 5 kk\n{ID}"));
    let one = diff3_docs(&base, &mine, &theirs).rows[0]
        .merged
        .as_ref()
        .map(|m| m.text.clone());
    let two = diff3_docs(&base, &theirs, &mine).rows[0]
        .merged
        .as_ref()
        .map(|m| m.text.clone());
    assert_eq!(one, two);
    assert!(one.is_some());
}

#[test]
fn diff3_overlapping_edits_offer_no_merged_body() {
    let base = parse(&format!("- the quick brown fox jumps\n{ID}"));
    let mine = parse(&format!("- the quick brown fox jumped\n{ID}"));
    let theirs = parse(&format!("- the quick brown fox leaped\n{ID}"));
    let d = diff3_docs(&base, &mine, &theirs);
    assert_eq!(d.rows[0].verdict, Some(Diff3Verdict::BothChanged));
    assert!(d.rows[0].merged.is_none());
    assert!(d.rows[0].suggestion.is_none());
}

#[test]
fn two_way_diff_never_offers_a_merged_body() {
    let d = diff_docs(&parse("- Desktop\n"), &parse("- Desktop 5 kk\n"));
    fn rec(rows: &[DiffRow]) {
        for row in rows {
            assert!(row.merged.is_none());
            rec(&row.children);
        }
    }
    rec(&d.rows);
}

/// One-sided rows keep their plain suggestion: a merge is pointless when
/// only one side moved, and `merge_disjoint` declines it outright.
#[test]
fn diff3_one_sided_rows_keep_their_side_suggestion() {
    let base = parse(&format!("- Desktop 5\n{ID}"));
    let mine = parse(&format!("- Desktop\n{ID}"));
    let d = diff3_docs(&base, &mine, &base);
    assert_eq!(
        serde_json::json!(d.rows[0].suggestion).as_str(),
        Some("mine")
    );
    assert!(d.rows[0].merged.is_none());
}

/// Both sides equal a base block yet differ from each other: the two base
/// maps paired the row with DIFFERENT base blocks (duplicate-ish content).
/// An ambiguous base is no base — conflict, and never a merged proposal.
#[test]
fn diff3_inconsistent_base_maps_offer_no_merged_body() {
    let base = parse("- the shared sentence with alpha\n- the shared sentence with beta\n");
    let mine = parse("- the shared sentence with alpha\n");
    let theirs = parse("- the shared sentence with beta\n");
    let d = diff3_docs(&base, &mine, &theirs);
    let modified: Vec<&DiffRow> = d
        .rows
        .iter()
        .filter(|r| r.kind == RowKind::Modified)
        .collect();
    assert_eq!(modified.len(), 1, "{:?}", kinds(&d.rows));
    assert_eq!(modified[0].verdict, Some(Diff3Verdict::BothChanged));
    assert!(modified[0].merged.is_none());
    assert!(modified[0].suggestion.is_none());
}

/// The two base maps each supply a block, but not the SAME body.
#[test]
fn merged_body_refuses_two_disagreeing_base_bodies() {
    let base_mine = DocBlock::new("Desktop 5");
    let base_theirs = DocBlock::new("Desktop 6");
    let mine = DocBlock::new("Desktop");
    let theirs = DocBlock::new("Desktop 5 kk");
    assert!(merged_body(Some(&base_mine), Some(&base_theirs), &mine, &theirs).is_none());
    // Agreeing bases (and only then) produce the proposal.
    assert!(merged_body(Some(&base_mine), Some(&base_mine), &mine, &theirs).is_some());
    // A missing base on either side is no base at all.
    assert!(merged_body(None, Some(&base_mine), &mine, &theirs).is_none());
    assert!(merged_body(Some(&base_mine), None, &mine, &theirs).is_none());
}

// --- validity gate -------------------------------------------------------

#[test]
fn the_gate_accepts_an_ordinary_one_block_body() {
    assert!(merged_body_is_valid("Desktop kk", false));
    assert!(merged_body_is_valid(
        "Desktop kk\nid:: aaaaaaaa-0000-0000-0000-0000000000ab",
        false
    ));
    assert!(merged_body_is_valid("Desktop kk", true));
}

/// A merged body whose continuation line became a bullet would re-parse as
/// a parent with a CHILD — a different tree than the row the user decided.
#[test]
fn the_gate_rejects_a_body_that_would_split_into_two_blocks() {
    assert!(!merged_body_is_valid("alpha\n- beta gamma", false));
    assert!(!merged_body_is_valid("alpha\n* beta gamma", true));
}

/// Empty merged text: documented behavior, whatever the serializer does
/// with an empty block — the gate is the single authority either way.
#[test]
fn the_gate_refuses_an_empty_merged_body() {
    // Complementary disjoint deletions compose to "" (audit 2026-08-24,
    // A9); emptying the block is a decision, never a merge proposal.
    assert!(!merged_body_is_valid("", false));
    assert!(!merged_body_is_valid("", true));
    assert!(!merged_body_is_valid("  ", false));
}

#[test]
fn complementary_deletions_offer_no_merged_body() {
    // mine deletes "a" ([0,1) of the base), theirs deletes "b" ([1,2)) —
    // touching, so the relaxed rule composes them, to an EMPTY body the
    // gate must refuse.
    let base = parse("- ab\n");
    let mine = parse("- b\n");
    let theirs = parse("- a\n");
    assert_eq!(
        tine_text::text_merge::merge_disjoint("ab", "b", "a").as_deref(),
        Some(""),
        "the merge itself composes, so the gate is what is under test"
    );
    assert!(merged_body(
        Some(&base.roots[0]),
        Some(&base.roots[0]),
        &mine.roots[0],
        &theirs.roots[0]
    )
    .is_none());
}

/// End to end: a char merge that produces a second bullet is never offered.
#[test]
fn diff3_offers_no_merged_body_whose_reparse_would_split() {
    // base body "alpha\nXbeta gamma": mine drops the X, theirs turns the
    // continuation line into a bullet after it. The hunks merely touch, so
    // `merge_disjoint` composes them — and the GATE is what refuses.
    let base = parse("- alpha\n  Xbeta gamma\n");
    let mine = parse("- alpha\n  beta gamma\n");
    let theirs = parse("- alpha\n  X- beta gamma\n");
    assert_eq!(base.roots.len(), 1);
    assert_eq!(theirs.roots.len(), 1);
    assert_eq!(
        tine_text::text_merge::merge_disjoint(
            &base.roots[0].raw(),
            &mine.roots[0].raw(),
            theirs.roots[0].raw()
        )
        .as_deref(),
        Some("alpha\n- beta gamma"),
        "the merge itself must succeed, so the gate is what is under test"
    );
    let d = diff3_docs(&base, &mine, &theirs);
    assert_eq!(d.rows.len(), 1);
    assert!(d.rows[0].merged.is_none());
    assert!(d.rows[0].suggestion.is_none());
}

/// The org equivalent: a merged body starting a new headline would re-parse
/// as two root blocks, so it is refused before Apply ever sees it.
#[test]
fn diff3_offers_no_org_merged_body_that_breaks_the_outline() {
    let base = tine_text::org::parse_org("* alpha\nXbeta gamma\n");
    let mine = tine_text::org::parse_org("* alpha\nbeta gamma\n");
    let theirs = tine_text::org::parse_org("* alpha\nX* beta gamma\n");
    assert_eq!(base.roots.len(), 1);
    assert_eq!(theirs.roots.len(), 1);
    let d = diff3_docs(&base, &mine, &theirs);
    assert_eq!(d.rows.len(), 1);
    assert!(d.rows[0].merged.is_none());
}

// --- apply ---------------------------------------------------------------

#[test]
fn merge3_applies_the_merged_body_and_honors_child_decisions() {
    let base = parse(&format!(
        "- Desktop 5\n{ID}\t- the child line here\n\t\tid:: aaaaaaaa-0000-0000-0000-0000000000cd\n"
    ));
    let mine = parse(&format!(
        "- Desktop\n{ID}\t- the child line here\n\t\tid:: aaaaaaaa-0000-0000-0000-0000000000cd\n"
    ));
    let theirs = parse(&format!(
        "- Desktop 5 kk\n{ID}\t- the child line THERE\n\t\tid:: aaaaaaaa-0000-0000-0000-0000000000cd\n"
    ));
    let d = diff3_docs(&base, &mine, &theirs);
    assert_eq!(
        serde_json::json!(d.rows[0].suggestion).as_str(),
        Some("merged")
    );
    let dec = HashMap::from([
        ("0".to_string(), "merged".to_string()),
        ("0.0".to_string(), "theirs".to_string()),
    ]);
    let merged = merge_blocks3(Some(&base.roots), &mine.roots, &theirs.roots, None, &dec)
        .expect("the merged decision applies");
    assert_eq!(merged.len(), 1);
    assert!(
        merged[0].raw().starts_with("Desktop kk"),
        "{:?}",
        merged[0].raw()
    );
    assert_eq!(merged[0].children.len(), 1);
    assert!(
        merged[0].children[0].raw().contains("THERE"),
        "{:?}",
        merged[0].children[0].raw()
    );
}

#[test]
fn merge3_without_a_base_refuses_a_merged_decision() {
    let mine = parse(&format!("- Desktop\n{ID}"));
    let theirs = parse(&format!("- Desktop 5 kk\n{ID}"));
    let dec = HashMap::from([("0".to_string(), "merged".to_string())]);
    let error = merge_blocks(&mine.roots, &theirs.roots, &dec).expect_err("no base");
    assert_eq!(error.row, "0");
    assert_eq!(error.reason, NO_BASE);
}

/// A row that was never offered a merge (one-sided change) refuses rather
/// than falling back to a side the user did not choose.
#[test]
fn merge3_refuses_a_merged_decision_on_a_row_with_no_offer() {
    let base = parse(&format!("- Desktop 5\n{ID}"));
    let mine = parse(&format!("- Desktop\n{ID}"));
    let dec = HashMap::from([("0".to_string(), "merged".to_string())]);
    let error = merge_blocks3(Some(&base.roots), &mine.roots, &base.roots, None, &dec)
        .expect_err("theirs never moved");
    assert_eq!(error.reason, NOT_MERGEABLE);
}

/// A forged decision on a row whose merged body would not survive the gate.
#[test]
fn merge3_refuses_a_forged_merged_decision_that_fails_the_gate() {
    let base = parse("- alpha\n  Xbeta gamma\n");
    let mine = parse("- alpha\n  beta gamma\n");
    let theirs = parse("- alpha\n  X- beta gamma\n");
    let dec = HashMap::from([("0".to_string(), "merged".to_string())]);
    let error = merge_blocks3(Some(&base.roots), &mine.roots, &theirs.roots, None, &dec)
        .expect_err("the gate refuses");
    assert_eq!(error.reason, NOT_MERGEABLE);
}

#[test]
fn merge3_refuses_a_merged_decision_on_an_added_or_removed_row() {
    let base = parse("- alpha\n");
    let mine = parse("- alpha\n- winner only line\n");
    let theirs = parse("- alpha\n- conflict only line\n");
    let d = diff3_docs(&base, &mine, &theirs);
    for row in d.rows.iter().filter(|r| r.kind != RowKind::Unchanged) {
        let dec = HashMap::from([(row.id.clone(), "merged".to_string())]);
        let error =
            merge_blocks3(Some(&base.roots), &mine.roots, &theirs.roots, None, &dec).unwrap_err();
        assert_eq!(error.reason, NOT_A_MODIFIED_ROW, "row {}", row.id);
    }
}

/// Other decisions are untouched by the new arm: the 2-way merge still
/// answers with a plain tree.
#[test]
fn merge3_with_a_base_leaves_the_other_decisions_alone() {
    let base = parse("- alpha\n- the quick brown fox jumps\n");
    let mine = parse("- alpha\n- the quick brown fox jumped\n");
    let theirs = parse("- alpha\n- the quick brown fox leaped\n");
    let dec = HashMap::from([("1".to_string(), "theirs".to_string())]);
    let merged = merge_blocks3(Some(&base.roots), &mine.roots, &theirs.roots, None, &dec).unwrap();
    assert_eq!(raws(&merged), vec!["alpha", "the quick brown fox leaped"]);
}

// --- the second source: the merge tool's own suggested resolution --------

/// The overlapping-edit case the computed merge refuses (see
/// `diff3_overlapping_edits_offer_no_merged_body`) — the only place an
/// artifact can ever show up.
fn overlapping() -> (
    tine_text::doc::Document,
    tine_text::doc::Document,
    tine_text::doc::Document,
) {
    (
        parse(&format!("- the quick brown fox jumps\n{ID}")),
        parse(&format!("- the quick brown fox jumped\n{ID}")),
        parse(&format!("- the quick brown fox leaped\n{ID}")),
    )
}

#[test]
fn diff3_offers_the_artifact_where_the_computed_merge_declines() {
    let (base, mine, theirs) = overlapping();
    let artifact = parse(&format!("- the quick brown fox leapt\n{ID}"));
    let d = diff3_docs_with_artifact(&base, &mine, &theirs, Some(&artifact));
    assert_eq!(d.rows.len(), 1);
    let row = &d.rows[0];
    // The verdict is untouched — the artifact fills a conflict, it never
    // reclassifies one.
    assert_eq!(row.verdict, Some(Diff3Verdict::BothChanged));
    assert_eq!(serde_json::json!(row.suggestion).as_str(), Some("merged"));
    let proposal = row.merged.as_ref().expect("an artifact proposal");
    assert_eq!(proposal.source, MergedSource::Artifact);
    assert!(proposal.text.starts_with("the quick brown fox leapt"));
    // On the wire for `src/types.ts`.
    let wire = serde_json::to_value(row).unwrap();
    assert_eq!(wire["merged"]["source"], "artifact");
    assert_eq!(wire["merged"]["text"], proposal.text.as_str());
}

/// PRECEDENCE: a composition of two disjoint edits is a stronger claim than
/// a third party's guess, so the artifact is never consulted when the
/// computation succeeds.
#[test]
fn diff3_computed_wins_over_an_available_artifact() {
    let base = parse(&format!("- Desktop 5\n{ID}"));
    let mine = parse(&format!("- Desktop\n{ID}"));
    let theirs = parse(&format!("- Desktop 5 kk\n{ID}"));
    let artifact = parse(&format!("- something the tool made up\n{ID}"));
    let row = &diff3_docs_with_artifact(&base, &mine, &theirs, Some(&artifact)).rows[0];
    let proposal = row.merged.as_ref().expect("a proposal");
    assert_eq!(proposal.source, MergedSource::Computed);
    assert!(
        proposal.text.starts_with("Desktop kk"),
        "{:?}",
        proposal.text
    );
}

/// A proposal equal to a side is one of the three choices the user already
/// has; offering it a fourth time is noise, not an outcome.
#[test]
fn an_artifact_equal_to_a_side_is_not_offered() {
    let (base, mine, theirs) = overlapping();
    for same_as in [&mine, &theirs] {
        let d = diff3_docs_with_artifact(&base, &mine, &theirs, Some(same_as));
        assert!(d.rows[0].merged.is_none(), "{:?}", d.rows[0].merged);
        assert!(d.rows[0].suggestion.is_none());
    }
}

/// The same structural gate a computed body passes: a body that would come
/// back as TWO blocks is never offered, whatever produced it.
#[test]
fn an_artifact_that_would_split_into_two_blocks_is_not_offered() {
    let (base, mine, theirs) = overlapping();
    let mut forged = parse(&format!("- the quick brown fox leapt\n{ID}"));
    // A body that re-parses as a bullet of its own.
    forged.roots[0].set_raw("leapt\n- and a second bullet");
    assert!(!merged_body_is_valid(&forged.roots[0].raw(), false));
    let d = diff3_docs_with_artifact(&base, &mine, &theirs, Some(&forged));
    assert!(d.rows[0].merged.is_none());
}

/// Two artifact blocks that disagree mean the two alignments paired the row
/// with DIFFERENT suggestion blocks — an ambiguous artifact is no artifact.
#[test]
fn a_disagreeing_or_missing_artifact_pair_is_not_offered() {
    let a = parse("- alpha\n");
    let b = parse("- beta\n");
    let mine = parse(&format!("- the quick brown fox jumped\n{ID}"));
    let theirs = parse(&format!("- the quick brown fox leaped\n{ID}"));
    let (m, t) = (&mine.roots[0], &theirs.roots[0]);
    assert_eq!(
        artifact_body(Some(&a.roots[0]), Some(&b.roots[0]), m, t),
        None
    );
    // A missing block on either side is likewise no artifact.
    assert_eq!(artifact_body(Some(&a.roots[0]), None, m, t), None);
    assert_eq!(artifact_body(None, Some(&a.roots[0]), m, t), None);
}

/// A proposal needs a `BothChanged` verdict, which needs a base. A merge
/// tool that wrote a suggestion but no common-ancestor section therefore
/// surfaces nothing — no special case, just the 2-way path.
#[test]
fn an_artifact_without_a_base_never_surfaces() {
    let mine = parse(&format!("- the quick brown fox jumped\n{ID}"));
    let theirs = parse(&format!("- the quick brown fox leaped\n{ID}"));
    let d = diff_docs(&mine, &theirs);
    assert!(d.rows[0].merged.is_none());
    // And the apply side refuses a forged decision for want of a base.
    let dec = HashMap::from([("0".to_string(), "merged".to_string())]);
    let error = merge_blocks(&mine.roots, &theirs.roots, &dec).expect_err("no base");
    assert_eq!(error.reason, NO_BASE);
}

#[test]
fn applying_a_confirmed_artifact_writes_the_suggested_body() {
    let (base, mine, theirs) = overlapping();
    let artifact = parse(&format!("- the quick brown fox leapt\n{ID}"));
    let offered = diff3_docs_with_artifact(&base, &mine, &theirs, Some(&artifact)).rows[0]
        .merged
        .as_ref()
        .expect("an artifact proposal")
        .text
        .clone();
    let dec = HashMap::from([("0".to_string(), "merged".to_string())]);
    let merged = merge_blocks3(
        Some(&base.roots),
        &mine.roots,
        &theirs.roots,
        Some(&artifact.roots),
        &dec,
    )
    .unwrap();
    assert_eq!(merged.len(), 1);
    // Byte-for-byte the body the user was shown, id:: and all.
    assert_eq!(merged[0].raw(), offered);
    assert_eq!(merged[0].raw(), artifact.roots[0].raw());
}

/// Determinism the other way round: with a computed body available the
/// apply writes THAT, never the artifact — the same precedence the diff
/// used to pick what the user saw.
#[test]
fn applying_prefers_the_computed_body_over_the_artifact() {
    let base = parse(&format!("- Desktop 5\n{ID}"));
    let mine = parse(&format!("- Desktop\n{ID}"));
    let theirs = parse(&format!("- Desktop 5 kk\n{ID}"));
    let artifact = parse(&format!("- something the tool made up\n{ID}"));
    let dec = HashMap::from([("0".to_string(), "merged".to_string())]);
    let merged = merge_blocks3(
        Some(&base.roots),
        &mine.roots,
        &theirs.roots,
        Some(&artifact.roots),
        &dec,
    )
    .unwrap();
    assert!(
        merged[0].raw().starts_with("Desktop kk"),
        "{:?}",
        merged[0].raw()
    );
}

/// A forged `"merged"` where NEITHER source can supply a body refuses the
/// whole resolve — it never falls back to a side.
#[test]
fn a_forged_merged_decision_refuses_when_both_sources_decline() {
    let (base, mine, theirs) = overlapping();
    let dec = HashMap::from([("0".to_string(), "merged".to_string())]);
    // No artifact at all.
    let error = merge_blocks3(Some(&base.roots), &mine.roots, &theirs.roots, None, &dec)
        .expect_err("nothing to merge");
    assert_eq!(error.row, "0");
    assert_eq!(error.reason, NOT_MERGEABLE);
    // An artifact that duplicates a side is not a fourth outcome either.
    let error = merge_blocks3(
        Some(&base.roots),
        &mine.roots,
        &theirs.roots,
        Some(&mine.roots),
        &dec,
    )
    .expect_err("the artifact duplicates mine");
    assert_eq!(error.reason, NOT_MERGEABLE);
}

/// Children of an artifact-merged row keep their own decisions, exactly as
/// for a computed one.
#[test]
fn an_artifact_merged_row_keeps_its_children_decisions() {
    const KID: &str = "\t\tid:: aaaaaaaa-0000-0000-0000-0000000000cd\n";
    let page =
        |body: &str, kid: &str| parse(&format!("- {body}\n{ID}\t- the child line {kid}\n{KID}"));
    let base = page("the quick brown fox jumps", "here");
    let mine = page("the quick brown fox jumped", "here");
    let theirs = page("the quick brown fox leaped", "THERE");
    let artifact = page("the quick brown fox leapt", "here");
    let d = diff3_docs_with_artifact(&base, &mine, &theirs, Some(&artifact));
    assert_eq!(
        d.rows[0].merged.as_ref().map(|m| m.source),
        Some(MergedSource::Artifact)
    );
    let dec = HashMap::from([
        ("0".to_string(), "merged".to_string()),
        ("0.0".to_string(), "theirs".to_string()),
    ]);
    let merged = merge_blocks3(
        Some(&base.roots),
        &mine.roots,
        &theirs.roots,
        Some(&artifact.roots),
        &dec,
    )
    .unwrap();
    assert!(merged[0].raw().starts_with("the quick brown fox leapt"));
    assert_eq!(raws(&merged[0].children), vec!["the child line THERE"]);
}

/// Row shape with absolute sibling indices: (mine, theirs, kind, children).
#[derive(Debug, PartialEq)]
struct Shape(Option<usize>, Option<usize>, RowKind, Vec<Shape>);

fn shape(rows: &[DiffRow], offset_mine: usize, offset_theirs: usize) -> Vec<Shape> {
    let (mut m, mut t) = (offset_mine, offset_theirs);
    rows.iter()
        .map(|row| {
            let mi = row.mine.as_ref().map(|_| m);
            let ti = row.theirs.as_ref().map(|_| t);
            m += usize::from(mi.is_some());
            t += usize::from(ti.is_some());
            Shape(mi, ti, row.kind, shape(&row.children, 0, 0))
        })
        .collect()
}

/// `diff_blocks_trimmed` is sound: whenever it answers, the whole-list
/// diff pairs exactly as its window rows plus the content-equal ends in place,
/// on both sides of the LCS budget, with reorders, moves, duplicates and
/// missing ids in the mix.
#[test]
fn trimmed_diff_pairs_exactly_like_the_whole_list() {
    struct Rng(u64);
    impl Rng {
        fn next(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }
    let render = |rows: &[(String, Vec<String>)]| -> String {
        rows.iter()
            .map(|(body, children)| {
                let mut out = format!("- {}\n", body.replace('\n', "\n  "));
                for child in children {
                    out.push_str(&format!("\t- {child}\n"));
                }
                out
            })
            .collect()
    };
    let mut rng = Rng(0x1234_5678_9abc_def1);
    let (mut exact, mut refused, mut exact_reorders) = (0usize, 0usize, 0usize);
    for case in 0..600 {
        let size = if case % 20 == 0 {
            520 + rng.next(80)
        } else {
            3 + rng.next(25)
        };
        let duplicates = case % 3 == 0;
        let mut old: Vec<(String, Vec<String>)> = (0..size)
            .map(|i| {
                let body = match rng.next(4) {
                    0 => format!("b{i}\nid:: id-{i}"),
                    1 if duplicates => format!("same {}", rng.next(3)),
                    1 => format!("plain {i}"),
                    2 if duplicates => format!("d\nid:: id-{}", rng.next(3)),
                    _ => format!("text {i}"),
                };
                let children = (0..rng.next(3)).map(|c| format!("c{i}.{c}")).collect();
                (body, children)
            })
            .collect();
        let mut new = old.clone();
        let mut reordered = false;
        for _ in 0..1 + rng.next(4) {
            if new.is_empty() {
                break;
            }
            let at = rng.next(new.len());
            match rng.next(6) {
                0 => new[at].0.push_str(" edited"),
                1 if at + 1 < new.len() => {
                    new.swap(at, at + 1);
                    reordered = true;
                }
                2 => {
                    let row = new.remove(at);
                    let to = rng.next(new.len() + 1);
                    new.insert(to, row);
                    reordered |= to != at;
                }
                3 => {
                    new.remove(at);
                }
                4 => new.insert(at, (format!("fresh {case}"), Vec::new())),
                _ => new[at].1.push("child added".into()),
            }
        }
        if rng.next(5) == 0 {
            std::mem::swap(&mut old, &mut new);
        }
        let mine = parse(&render(&new)).roots;
        let theirs = parse(&render(&old)).roots;
        let head = mine.iter().zip(&theirs).take_while(|(a, b)| a == b).count();
        let room = mine.len().min(theirs.len()) - head;
        let tail = mine
            .iter()
            .rev()
            .zip(theirs.iter().rev())
            .take(room)
            .take_while(|(a, b)| a == b)
            .count();
        let Some(trimmed) =
            diff_blocks_trimmed(&mine, &theirs, head, tail, &mut PersistedIds::new())
        else {
            refused += 1;
            continue;
        };
        exact += 1;
        exact_reorders += usize::from(reordered);
        assert_trim_agrees(&mine, &theirs, &trimmed, case);
    }
    assert!(
        exact > 150 && refused > 50 && exact_reorders > 15,
        "coverage: exact {exact}, refused {refused}, exact with a reorder {exact_reorders}"
    );
}

/// Row shape with content-equal pairs made canonical: a `Both` row whose
/// blocks are content-equal and whose children are paired in place (or not
/// listed) is `Unchanged` with no children. The gap pass reports such a pair
/// as `Modified`; every block still has the same partner.
fn canonical(rows: &[DiffRow], mine: &[DocBlock], theirs: &[DocBlock]) -> Vec<Shape> {
    let (mut m, mut t) = (0, 0);
    rows.iter()
        .map(|row| {
            let mi = row.mine.as_ref().map(|_| m);
            let ti = row.theirs.as_ref().map(|_| t);
            m += usize::from(mi.is_some());
            t += usize::from(ti.is_some());
            let (Some(i), Some(j)) = (mi, ti) else {
                return Shape(mi, ti, row.kind, Vec::new());
            };
            let children = canonical(&row.children, &mine[i].children, &theirs[j].children);
            let in_place = children.is_empty()
                || (children.len() == mine[i].children.len()
                    && children.iter().enumerate().all(|(k, s)| {
                        *s == Shape(Some(k), Some(k), RowKind::Unchanged, Vec::new())
                    }));
            if mine[i] == theirs[j] && in_place {
                Shape(mi, ti, RowKind::Unchanged, Vec::new())
            } else {
                Shape(mi, ti, row.kind, children)
            }
        })
        .collect()
}

/// The whole-list diff pairs every block as the window's diff plus the ends
/// paired in place. Under the exact LCS the row shapes are equal outright;
/// under patience, after [`canonical`].
fn assert_trim_agrees(mine: &[DocBlock], theirs: &[DocBlock], trimmed: &TrimmedDiff, case: usize) {
    let (n, m) = (mine.len(), theirs.len());
    let (head, tail) = (trimmed.head, trimmed.tail);
    let ends = |shapes: Vec<Shape>| -> Vec<Shape> {
        let mut out: Vec<Shape> = (0..head)
            .map(|i| Shape(Some(i), Some(i), RowKind::Unchanged, Vec::new()))
            .collect();
        out.extend(
            shapes
                .into_iter()
                .map(|Shape(a, b, k, c)| Shape(a.map(|a| a + head), b.map(|b| b + head), k, c)),
        );
        out.extend((0..tail).map(|k| {
            Shape(
                Some(n - tail + k),
                Some(m - tail + k),
                RowKind::Unchanged,
                Vec::new(),
            )
        }));
        out
    };
    let (window_mine, window_theirs) = (&mine[head..n - tail], &theirs[head..m - tail]);
    let window_rows = &trimmed.rows;
    let whole_rows = diff_blocks(mine, theirs);
    if n * m <= 250_000 {
        assert_eq!(
            shape(&whole_rows, 0, 0),
            ends(shape(window_rows, 0, 0)),
            "case {case}: exact LCS"
        );
    }
    assert_eq!(
        canonical(&whole_rows, mine, theirs),
        ends(canonical(window_rows, window_mine, window_theirs)),
        "case {case}: pairing"
    );
}

/// Pages shaped like real ones: repeated root bodies (empty bullets, `---`,
/// the same TODO line) all over the page, and an edit or two (often adding
/// another empty bullet). The check must accept most of them on both sides
/// of the LCS budget, and be sound whenever it does.
#[test]
fn trimmed_diff_accepts_repeated_bodies_on_real_shaped_pages() {
    struct Rng(u64);
    impl Rng {
        fn next(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }
    let render = |rows: &[(String, Vec<String>)]| -> String {
        rows.iter()
            .map(|(body, children)| {
                let mut out = format!("- {}\n", body.replace('\n', "\n  "));
                for child in children {
                    out.push_str(&format!("\t- {child}\n"));
                }
                out
            })
            .collect()
    };
    let mut rng = Rng(0x0dd_b1a5_e5ca_fe11);
    let mut accepted = [0usize; 2];
    let mut tried = [0usize; 2];
    let mut accepted_with_repeats_nearby = 0usize;
    for case in 0..800 {
        let large = case % 4 == 0;
        let size = if large {
            510 + rng.next(200)
        } else {
            20 + rng.next(300)
        };
        let mut old: Vec<(String, Vec<String>)> = (0..size)
            .map(|i| {
                let body = match rng.next(20) {
                    0 | 1 => String::new(),
                    2 => "---".to_owned(),
                    3 => "TODO review".to_owned(),
                    4 => format!("meeting {i}\nid:: 6720{i:04}-aaaa"),
                    5 if i > 0 => format!("same as {}", rng.next(3)),
                    _ => format!("ordinary text {i}"),
                };
                let children = match rng.next(6) {
                    0 => vec![String::new()],
                    1 => vec![format!("child {i}"), "---".to_owned()],
                    _ => Vec::new(),
                };
                (body, children)
            })
            .collect();
        let mut new = old.clone();
        for _ in 0..1 + rng.next(3) {
            let at = rng.next(new.len());
            match rng.next(8) {
                0 | 1 => new.insert(at, (String::new(), Vec::new())),
                2 => new.insert(at, ("---".to_owned(), Vec::new())),
                3 => new.insert(at, (format!("agent {case}"), Vec::new())),
                4 => {
                    new.remove(at);
                }
                5 => new[at].1.push(String::new()),
                6 if at + 1 < new.len() => new.swap(at, at + 1),
                _ => new[at].0.push_str(" edited"),
            }
        }
        if rng.next(4) == 0 {
            std::mem::swap(&mut old, &mut new);
        }
        let mine = parse(&render(&new)).roots;
        let theirs = parse(&render(&old)).roots;
        let head = mine.iter().zip(&theirs).take_while(|(a, b)| a == b).count();
        let room = mine.len().min(theirs.len()) - head;
        let tail = mine
            .iter()
            .rev()
            .zip(theirs.iter().rev())
            .take(room)
            .take_while(|(a, b)| a == b)
            .count();
        let branch = usize::from(mine.len() * theirs.len() > 250_000);
        tried[branch] += 1;
        let Some(trimmed) =
            diff_blocks_trimmed(&mine, &theirs, head, tail, &mut PersistedIds::new())
        else {
            continue;
        };
        accepted[branch] += 1;
        let near = |i: usize| i.checked_sub(1).into_iter().chain([i, i + 1]);
        accepted_with_repeats_nearby +=
            usize::from(near(head).any(|i| {
                i < theirs.len() && theirs.iter().filter(|b| **b == theirs[i]).count() > 1
            }));
        assert_trim_agrees(&mine, &theirs, &trimmed, case);
    }
    eprintln!(
        "trimmed check on real-shaped pages: exact LCS {}/{} accepted, patience {}/{}; \
         {accepted_with_repeats_nearby} accepted with a repeated body next to the edit",
        accepted[0], tried[0], accepted[1], tried[1]
    );
    assert!(
        accepted[0] * 10 > tried[0] * 6 && accepted[1] * 10 > tried[1] * 4,
        "acceptance: exact LCS {}/{}, patience {}/{}",
        accepted[0],
        tried[0],
        accepted[1],
        tried[1]
    );
}

/// Patience pages where the gap pass cannot pair equal repeated blocks in
/// place: 600 empty bullets in a row (past the gap budget), and a repeated
/// block whose 600 identical children exceed it one level down. The trimmed
/// diff must not answer there, or must agree.
#[test]
fn trimmed_diff_respects_the_gap_budget_edges() {
    let unique: String = (0..600).map(|i| format!("- unique {i}\n")).collect();
    let empties = "- \n".repeat(600);
    let kids = format!("- parent\n{}", "\t- \n".repeat(600));
    for (case, middle) in [(0, empties), (1, format!("{kids}{kids}"))] {
        let old = format!("{unique}{middle}- after\n- last\n");
        let new = format!("{unique}{middle}- after\n- last edited\n");
        let (mine, theirs) = (parse(&new).roots, parse(&old).roots);
        let head = mine.len() - 1;
        assert!(mine.len() * theirs.len() > 250_000);
        match diff_blocks_trimmed(&mine, &theirs, head, 0, &mut PersistedIds::new()) {
            Some(trimmed) => assert_trim_agrees(&mine, &theirs, &trimmed, case),
            None => {}
        }
    }
}

/// The Hirschberg anchors (id read once) are exactly `anchor_eq`, over ids,
/// empty ids, missing ids, same text with different children, and
/// duplicate ids on different text.
#[test]
fn precomputed_anchors_are_exactly_anchor_eq() {
    let text = "- a\n  id:: x\n- a\n  id:: x\n\t- kid\n- b\n  id:: x\n- a\n- a\n\t- kid\n\
                - a\n  id:: \n- c\n  id:: y\n- a\n  id:: y\n- plain\n- plain\n";
    let roots = parse(text).roots;
    let anchors = Anchor::all(&roots);
    // The trimmed diff's anchors read ids and fingerprints through the memo.
    let mut memo_ids = PersistedIds::new();
    let prints: Vec<u64> = roots.iter().map(|b| memo_ids.fingerprint(b)).collect();
    let memo = Anchor::memo(&roots, &prints, &mut memo_ids);
    for (i, a) in roots.iter().enumerate() {
        for (j, b) in roots.iter().enumerate() {
            assert_eq!(anchors[i].eq(&anchors[j]), anchor_eq(a, b), "{i} vs {j}");
            assert_eq!(memo[i].eq(&memo[j]), anchor_eq(a, b), "memo {i} vs {j}");
        }
    }
    // The memoized fingerprint is exactly the patience one, warm or cold.
    let mut ids = PersistedIds::new();
    for _ in 0..2 {
        for block in &roots {
            let read = anchor_fingerprint(block, &mut |b| b.property("id"));
            assert_eq!(ids.fingerprint(block), read);
        }
    }
}

/// The resolver's opening decisions (`seedSuggestedOrNoLoss` in DiffRows.tsx):
/// the suggestion where there is one, else the no-loss choice for the kind.
fn opening_decisions(rows: &[DiffRow], out: &mut HashMap<String, String>) {
    for r in rows {
        let no_loss = match r.kind {
            RowKind::Added => "mine",
            RowKind::Removed => "theirs",
            _ => "both",
        };
        if r.kind != RowKind::Unchanged {
            out.insert(
                r.id.clone(),
                serde_json::json!(r.suggestion)
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| no_loss.to_owned()),
            );
        }
        opening_decisions(&r.children, out);
    }
}

fn all_raws(blocks: &[DocBlock]) -> Vec<String> {
    let mut out = Vec::new();
    let mut pending: Vec<&DocBlock> = blocks.iter().rev().collect();
    while let Some(b) = pending.pop() {
        out.push(b.raw().lines().next().unwrap_or("").to_string());
        pending.extend(b.children.iter().rev());
    }
    out
}

#[test]
fn gh901_a_moved_block_is_never_suggested_away_on_both_sides() {
    // Mine moved the task above Alpha; theirs edited it. Neither side deleted
    // Alpha, but the sibling alignment splits it into a copy-only row before the
    // task and a winner-only row after it. Each used to be classified "unchanged
    // from base, gone on the other side" and suggested away: Alpha was lost.
    let id = "  id:: 11111111-1111-4111-8111-111111111111";
    let base = parse(&format!(
        "- Anchor alpha\n- Prepare a detailed weekly report\n{id}\n- Anchor omega\n"
    ));
    let mine = parse(&format!(
        "- Prepare a detailed weekly report\n{id}\n- Anchor alpha\n- Anchor omega\n"
    ));
    let theirs = parse(&format!(
        "- Anchor alpha\n- Prepare a detailed monthly report\n{id}\n- Anchor omega\n"
    ));
    let d = diff3_docs(&base, &mine, &theirs);
    let mut dec = HashMap::new();
    opening_decisions(&d.rows, &mut dec);
    let merged = merge_blocks3(Some(&base.roots), &mine.roots, &theirs.roots, None, &dec).unwrap();
    let lines = all_raws(&merged);
    assert!(lines.iter().any(|l| l == "Anchor alpha"), "{lines:?}");
    assert!(lines.iter().any(|l| l == "Anchor omega"), "{lines:?}");
    assert!(
        lines.iter().any(|l| l.contains("weekly")) && lines.iter().any(|l| l.contains("monthly")),
        "{lines:?}"
    );
}

#[test]
fn gh901_a_real_deletion_is_still_suggested() {
    let base = parse("- Anchor alpha\n- Delete me please now\n- Anchor omega\n");
    let mine = parse("- Anchor alpha\n- Anchor omega\n");
    let theirs = base.clone();
    let d = diff3_docs(&base, &mine, &theirs);
    let rows = table(&d.rows);
    assert!(
        rows.iter()
            .any(|(k, _, s)| *k == RowKind::Removed && s.as_deref() == Some("mine")),
        "{rows:?}"
    );
}

#[test]
fn gh901_both_on_a_parent_whose_text_differs_still_keeps_both_sections() {
    let mine = parse("- Projects for this week\n  - one\n");
    let theirs = parse("- Projects for this wek\n  - two\n");
    let d = diff_docs(&mine, &theirs);
    let mut dec = HashMap::new();
    dec.insert(d.rows[0].id.clone(), "both".to_owned());
    let merged = merge_blocks(&mine.roots, &theirs.roots, &dec).unwrap();
    assert_eq!(merged.len(), 2, "{:?}", all_raws(&merged));
}

#[test]
fn gh901_a_block_both_sides_still_have_survives_the_opening_choices() {
    // Review fixture: mine's "Beta task" pairs with theirs' "Delta task" as
    // Modified, so mine's own Delta is an Added row suggested away. Both on
    // the equal-body parent must not compose that into a loss of Delta.
    let base = parse("- Inbox\n  - Delta task\n");
    let mine = parse("- Inbox\n  - Beta task\n  - Alpha task\n  - Delta task\n");
    let theirs = parse("- Inbox\n  - Delta task\n  - Alpha task\n");
    let d = diff3_docs(&base, &mine, &theirs);
    let mut dec = HashMap::new();
    opening_decisions(&d.rows, &mut dec);
    let merged = merge_blocks3(Some(&base.roots), &mine.roots, &theirs.roots, None, &dec).unwrap();
    let raws = all_raws(&merged);
    assert!(raws.iter().any(|r| r == "Delta task"), "{raws:?}");
    assert!(raws.iter().any(|r| r == "Beta task"), "{raws:?}");
}

#[test]
fn gh901_a_moved_block_keeps_its_id_under_the_opening_choices() {
    let id = "11111111-1111-4111-8111-111111111111";
    let base = parse(&format!(
        "- Projects\n  - Task to move\n    id:: {id}\n  - Stable anchor\n  - Omega anchor\n"
    ));
    let mine = parse(&format!("- Projects\n  - Task to move\n    id:: {id}\n  - Stable anchor\n  - Omega anchor\n- Local capture\n"));
    let theirs = parse(&format!(
        "- Projects\n  - Stable anchor\n  - Omega anchor\n  - Task to move\n    id:: {id}\n"
    ));
    let d = diff3_docs(&base, &mine, &theirs);
    let mut dec = HashMap::new();
    opening_decisions(&d.rows, &mut dec);
    let merged = merge_blocks3(Some(&base.roots), &mine.roots, &theirs.roots, None, &dec).unwrap();
    fn has_id(blocks: &[DocBlock], id: &str) -> bool {
        blocks
            .iter()
            .any(|b| b.raw().contains(id) || has_id(&b.children, id))
    }
    assert!(has_id(&merged, id), "{:?}", all_raws(&merged));
}

#[test]
fn gh901_a_block_both_sides_have_survives_either_whole_side_on_its_parent() {
    // Review fixture again: the opening suggestion dropped mine's Delta because
    // the alignment paired theirs' Delta with mine's Beta. Choosing Mine or
    // Theirs on the parent then lost Delta, though both sides kept it.
    let base = parse("- Inbox\n  - Delta task\n");
    let mine = parse("- Inbox\n  - Beta task\n  - Alpha task\n  - Delta task\n");
    let theirs = parse("- Inbox\n  - Delta task\n  - Alpha task\n");
    for (a, b) in [(&mine, &theirs), (&theirs, &mine)] {
        let d = diff3_docs(&base, a, b);
        for parent in ["mine", "theirs", "both"] {
            let mut dec = HashMap::new();
            opening_decisions(&d.rows, &mut dec);
            dec.insert(d.rows[0].id.clone(), parent.to_string());
            let merged = merge_blocks3(Some(&base.roots), &a.roots, &b.roots, None, &dec).unwrap();
            let raws = all_raws(&merged);
            assert!(
                raws.iter().any(|r| r == "Delta task"),
                "{parent}: {raws:?} {:?}",
                d.rows
            );
        }
    }
}

#[test]
fn gh1090_a_one_sided_row_names_the_blocks_it_only_counts() {
    let row = |theirs: &str| {
        let mut rows = diff_docs(&parse("- a\n"), &parse(theirs)).rows;
        assert_eq!(rows.len(), 2, "{rows:?}");
        rows.pop().unwrap()
    };
    let below = |theirs: &str| row(theirs).below;
    assert_eq!(below("- a\n- new\n"), None);
    let one = below("- a\n- new\n  - child\n    - deep\n");
    assert!(one.is_some());
    assert_eq!(one, below("- a\n- other\n  - child\n    - deep\n"));
    assert_ne!(one, below("- a\n- new\n  - child\n    - deeper\n"));
    assert_ne!(one, below("- a\n- new\n  - child\n  - deep\n"));
}

//! The kernel's paste: each created block's final raw is the kernel's (the
//! reused host's metadata joined into the first block, the inherited list
//! type on every block), read as reopen reads it, in document order.
use std::collections::HashMap;
use tine_outline::block_identity::{claim, Lookups};
use tine_outline::editor_text::HidePolicy;
use tine_outline::outline::{
    apply, paste_ids, Block, Change, Format, KeySource, OutlineNode, OutlinePage, PasteIds, Place,
    Reason, Verb,
};

pub const U: &str = "aaaaaaaa-0000-4000-8000-000000000001";
pub const Z: &str = "cccccccc-0000-4000-8000-00000000000c";
pub const X: &str = "dddddddd-0000-4000-8000-00000000000d";

pub fn page(format: Format, blocks: &[(&str, &str)]) -> OutlinePage {
    OutlinePage {
        name: "P".into(),
        format,
        pre_block: None,
        roots: blocks.iter().map(|(k, _)| k.to_string()).collect(),
        blocks: blocks
            .iter()
            .map(|(k, raw)| {
                (
                    k.to_string(),
                    Block {
                        raw: raw.to_string(),
                        children: vec![],
                    },
                )
            })
            .collect::<HashMap<_, _>>(),
        header_root: None,
        read_only: false,
        frozen: false,
    }
}
pub fn node(raw: &str, children: Vec<OutlineNode>) -> OutlineNode {
    OutlineNode {
        raw: raw.into(),
        children,
    }
}

/// The paste of `nodes` at `place`, its ids asked as the window asks them
/// (`held` the graph's holders, lower case), then applied.
pub fn paste(
    p: &OutlinePage,
    place: Place,
    reuse: Option<&str>,
    nodes: Vec<OutlineNode>,
    held: &[&str],
) -> Result<Change, Reason> {
    let mut verb = Verb::InsertOutline {
        place,
        blocks: nodes,
        live_ids: vec![],
        reuse: reuse.map(str::to_string),
        lookups: Some(Lookups::default()),
    };
    let pages = [p.clone()];
    for _ in 0..3 {
        let answer = paste_ids(&pages, &verb, &HidePolicy::Builtin)?;
        let Verb::InsertOutline { lookups, .. } = &mut verb else {
            unreachable!()
        };
        match answer {
            PasteIds::Lookup {
                ids,
                lookups: mut next,
            } => {
                next.held.extend(
                    ids.iter()
                        .filter(|id| held.iter().any(|h| h.eq_ignore_ascii_case(id)))
                        .cloned(),
                );
                next.asked.extend(ids);
                *lookups = Some(next);
            }
            PasteIds::Ready { lookups: ready } => {
                *lookups = Some(ready);
                return apply(
                    &pages,
                    &verb,
                    &KeySource {
                        prefix: "n".into(),
                        next: 0,
                    },
                );
            }
        }
    }
    panic!("a third lookup")
}

/// The created blocks' raws in document order, and their live folds.
pub fn created(change: &Change, p: &OutlinePage) -> Vec<(String, Option<bool>)> {
    let mut page = p.clone();
    change.pages[0].apply_to(&mut page);
    let folds: HashMap<_, _> = change.pages[0]
        .upserts
        .iter()
        .map(|u| (u.key.clone(), u.collapsed))
        .collect();
    let mut out = Vec::new();
    fn walk(
        page: &OutlinePage,
        keys: &[String],
        folds: &HashMap<String, Option<bool>>,
        out: &mut Vec<(String, Option<bool>)>,
    ) {
        for k in keys {
            if let Some(f) = folds.get(k) {
                out.push((page.blocks[k].raw.clone(), *f));
            }
            walk(page, &page.blocks[k].children, folds, out);
        }
    }
    walk(&page, &page.roots, &folds, &mut out);
    out
}

fn ids(raw: &str) -> String {
    raw.replace(Z, "Z").replace(X, "X")
}
/// The created blocks as `(raw, fold)` with the ids spelled `Z` and `X`; and
/// for each, M1's id on that raw is what reopen reads, which the test checks.
fn outcome(r: Result<Change, Reason>, p: &OutlinePage) -> Result<Vec<(String, bool)>, Reason> {
    let change = r?;
    let org = p.format == Format::Org;
    Ok(created(&change, p)
        .into_iter()
        .map(|(raw, fold)| {
            assert_eq!(fold, Some(claim(&raw, org).collapsed), "{raw:?}");
            (ids(&raw), fold.unwrap())
        })
        .collect())
}
fn texts(r: Result<Vec<(String, bool)>, Reason>) -> Vec<String> {
    r.unwrap().into_iter().map(|(raw, _)| raw).collect()
}
fn id_row(org: bool, v: &str) -> String {
    if org {
        format!(":PROPERTIES:\n:id: {v}\n:END:")
    } else {
        format!("id:: {v}")
    }
}
/// A parent with a child, then a later sibling, all three carrying `X`,
/// pasted into the visually empty host `host`.
fn into_host(
    format: Format,
    host: &str,
    parent: &str,
    held: &[&str],
) -> Result<Vec<(String, bool)>, Reason> {
    let org = format == Format::Org;
    let p = page(format, &[("h", host)]);
    let nodes = vec![
        node(
            parent,
            vec![node(&format!("C\n{}", id_row(org, X)), vec![])],
        ),
        node(&format!("S\n{}", id_row(org, X)), vec![]),
    ];
    outcome(
        paste(
            &p,
            Place::Before { key: "h".into() },
            Some("h"),
            nodes,
            held,
        ),
        &p,
    )
}

#[test]
fn the_reuse_path_reads_the_joined_raw_in_document_order() {
    for org in [false, true] {
        let format = if org { Format::Org } else { Format::Md };
        let host = id_row(org, Z);
        let parent = format!("P\n{}", id_row(org, X));
        let kept = format!("P\n{}", id_row(org, "Z"));
        // The host's id is the block's: the join keeps Z and drops the
        // parent's X, so the child keeps X and the later sibling loses it.
        assert_eq!(
            texts(into_host(format, &host, &parent, &[])),
            [kept.clone(), format!("C\n{}", id_row(org, "X")), "S".into()]
        );
        // N1: X held: the parent keeps Z, the child and sibling lose X.
        assert_eq!(
            texts(into_host(format, &host, &parent, &[X])),
            [kept.clone(), "C".into(), "S".into()]
        );
        // N1 with no child: unheld X goes too (develop kept X, dropped Z).
        let p = page(format, &[("h", &host)]);
        let alone = paste(
            &p,
            Place::Before { key: "h".into() },
            Some("h"),
            vec![node(&parent, vec![])],
            &[],
        );
        assert_eq!(texts(outcome(alone, &p)), [kept]);
        // A parent with no id claims the host's Z; the child keeps X.
        let joined = format!("P\n{}", id_row(org, "Z"));
        assert_eq!(
            texts(into_host(format, &host, "P", &[])),
            [joined, format!("C\n{}", id_row(org, "X")), "S".into()]
        );
        // The host is not a holder against itself: a pasted Z is kept.
        let own = format!("P\n{}", id_row(org, Z));
        assert_eq!(texts(into_host(format, &host, &own, &[]))[0], ids(&own));
    }
    // The parent's x after body text, below its title once the host drawer
    // precedes it (Org), or as `#+id: x`.
    let org_host = id_row(true, Z);
    assert_eq!(
        texts(into_host(
            Format::Org,
            &org_host,
            &format!("P\nbody\n{}", id_row(true, X)),
            &[X]
        )),
        [
            "P\n:PROPERTIES:\n:id: Z\n:END:\nbody\n:PROPERTIES:\n:id: X\n:END:",
            "C",
            "S"
        ]
    );
    assert_eq!(
        texts(into_host(
            Format::Org,
            &org_host,
            &format!("P\n#+id: {X}"),
            &[]
        )),
        [
            "P\n:PROPERTIES:\n:id: Z\n:END:\n#+id: X".to_string(),
            format!("C\n{}", id_row(true, "X")),
            "S".into()
        ]
    );
    assert_eq!(
        texts(into_host(
            Format::Md,
            &id_row(false, Z),
            &format!("P\n#+id: {X}"),
            &[X]
        )),
        ["P\n#+id: X\nid:: Z", "C", "S"]
    );
}

#[test]
fn the_reverse_case_a_host_fold_makes_a_directive_the_parents_id() {
    let host = ":PROPERTIES:\n:collapsed: false\n:END:";
    // `#+id: x` below the host's drawer is a property: the parent claims X.
    assert_eq!(
        into_host(Format::Org, host, &format!("P\n#+id: {X}"), &[]).unwrap(),
        [
            (
                "P\n:PROPERTIES:\n:collapsed: false\n:END:\n#+id: X".to_string(),
                false
            ),
            ("C".into(), false),
            ("S".into(), false)
        ]
    );
    // Held, its row goes and the host's fold stays.
    assert_eq!(
        texts(into_host(Format::Org, host, &format!("P\n#+id: {X}"), &[X])),
        ["P\n:PROPERTIES:\n:collapsed: false\n:END:", "C", "S"]
    );
    // A host fold reads as the joined raw reads it.
    assert_eq!(
        into_host(
            Format::Md,
            "collapsed:: true",
            &format!("P\nid:: {X}"),
            &[X]
        )
        .unwrap()[0],
        ("P\ncollapsed:: true".to_string(), true)
    );
}

/// After a numbered anchor: every block gets the list type, children included.
fn after_numbered(nodes: Vec<OutlineNode>, held: &[&str]) -> Result<Vec<(String, bool)>, Reason> {
    let p = page(
        Format::Org,
        &[(
            "a",
            "A\n:PROPERTIES:\n:logseq.order-list-type: number\n:END:",
        )],
    );
    outcome(
        paste(&p, Place::After { key: "a".into() }, None, nodes, held),
        &p,
    )
}

#[test]
fn the_list_type_is_part_of_the_raw_paste_reads() {
    let list = ":PROPERTIES:\n:logseq.order-list-type: number\n:END:";
    // N2: `#+id: X` below the list-type drawer is a property; held, it goes.
    assert_eq!(
        texts(after_numbered(
            vec![node(&format!("P\n#+id: {X}"), vec![])],
            &[X]
        )),
        [format!("P\n{list}")]
    );
    assert_eq!(
        texts(after_numbered(
            vec![node(&format!("P\n#+id: {X}"), vec![])],
            &[]
        )),
        [format!("P\n{list}\n#+id: X")]
    );
    // `#+collapsed: true` folds as reopen reads it.
    assert_eq!(
        after_numbered(vec![node("P\n#+collapsed: true", vec![])], &[]).unwrap(),
        [(format!("P\n{list}\n#+collapsed: true"), true)]
    );
    // A child `#+id: X` under a parent that claims X.
    let tree = vec![node(
        &format!("P\n{}", id_row(true, X)),
        vec![node(&format!("C\n#+id: {X}"), vec![])],
    )];
    assert_eq!(
        texts(after_numbered(tree, &[])),
        [
            "P\n:PROPERTIES:\n:id: X\n:logseq.order-list-type: number\n:END:".to_string(),
            format!("C\n{list}")
        ]
    );
}

#[test]
fn a_parent_claims_before_its_children() {
    for org in [false, true] {
        let format = if org { Format::Org } else { Format::Md };
        let p = page(format, &[("a", "A")]);
        let tree = vec![node(
            &format!("P\n{}", id_row(org, X)),
            vec![node(&format!("C\n{}", id_row(org, X)), vec![])],
        )];
        let got = texts(outcome(
            paste(&p, Place::After { key: "a".into() }, None, tree, &[]),
            &p,
        ));
        assert_eq!(got, [format!("P\n{}", id_row(org, "X")), "C".into()]);
    }
}

#[test]
fn a_block_still_held_after_one_removal_refuses_the_paste() {
    for (format, raw) in [
        (Format::Md, format!("P\nid:: {X}\nid:: {X}")),
        (Format::Md, format!("P\nid:: {X}\nid:: {U}")),
        (
            Format::Org,
            format!("P\n:PROPERTIES:\n:id: {X}\n:id: {U}\n:END:"),
        ),
        (Format::Md, format!("\nid:: {U}\n\u{feff}id:: {X}")),
    ] {
        let p = page(format, &[("a", "A")]);
        let r = paste(
            &p,
            Place::After { key: "a".into() },
            None,
            vec![node("fine", vec![]), node(&raw, vec![])],
            &[X, U],
        );
        assert_eq!(r.err(), Some(Reason::IdHeld), "{raw:?}");
    }
    // Without a graph to ask (an import), the loaded holders still refuse it.
    let p = page(Format::Md, &[("a", &format!("A\nid:: {X}"))]);
    let verb = Verb::InsertOutline {
        place: Place::After { key: "a".into() },
        blocks: vec![node(&format!("P\nid:: {X}\nid:: {X}"), vec![])],
        live_ids: vec![],
        reuse: None,
        lookups: None,
    };
    assert_eq!(
        apply(&[p], &verb, &KeySource::default()).err(),
        Some(Reason::IdHeld)
    );
}

#[test]
fn a_paste_asks_for_its_ids_twice_at_most() {
    let p = page(Format::Md, &[("a", "A")]);
    let tree = vec![node(
        &format!("P\nid:: {X}\nid:: {U}"),
        vec![node(&format!("C\nid:: {Z}"), vec![])],
    )];
    let mut verb = Verb::InsertOutline {
        place: Place::After { key: "a".into() },
        blocks: tree,
        live_ids: vec![],
        reuse: None,
        lookups: Some(Lookups::default()),
    };
    let mut asked = Vec::new();
    let pages = [p];
    loop {
        let answer = paste_ids(&pages, &verb, &HidePolicy::Builtin).unwrap();
        let Verb::InsertOutline { lookups, .. } = &mut verb else {
            unreachable!()
        };
        match answer {
            PasteIds::Lookup {
                ids,
                lookups: mut next,
            } => {
                next.held
                    .extend(ids.iter().filter(|id| id.as_str() == X).cloned());
                next.asked.extend(ids.iter().cloned());
                asked.push(ids);
                *lookups = Some(next);
            }
            PasteIds::Ready { .. } => break,
        }
    }
    assert_eq!(
        asked,
        [vec![X.to_string(), Z.to_string()], vec![U.to_string()]]
    );
}

#[test]
fn a_host_id_stays_the_first_blocks_whatever_id_rows_the_parent_has() {
    let u = "bbbbbbbb-0000-4000-8000-00000000000b";
    for (raw, kept) in [
        (format!("id:: {X}"), "id:: Z"),
        (format!("P\nid:: {X}\nid:: {u}"), "P\nid:: Z"),
        (format!("P\n\u{1a}id:: {X}"), "P\nid:: Z"),
        (
            format!("P\ncollapsed:: false\nid:: {X}"),
            "P\ncollapsed:: false\nid:: Z",
        ),
    ] {
        for held in [&[][..], &[X][..]] {
            let got = texts(into_host(Format::Md, &id_row(false, Z), &raw, held));
            assert_eq!(got[0], kept, "{raw:?} {held:?}");
        }
    }
}

use super::*;

pub(super) fn move_to_page_end(
    cx: &mut Cx,
    keys: &[Key],
    page: &str,
    lead: Option<&str>,
    stub: Option<&str>,
) -> Result<(), Reason> {
    let d = cx.tx_of_page(page)?;
    let roots = cx.txs[d].siblings(None)?;
    let at = roots.len();
    let placeholder = match roots {
        [p] if !header::is_first_root_header(&cx.txs[d], p) => cx.txs[d]
            .block(p)
            .filter(|b| b.children.is_empty() && blank(&b.raw))
            .map(|_| p.clone()),
        _ => None,
    };
    let target = Place::Slot {
        parent: None,
        page: page.into(),
        index: at,
    };
    move_to(cx, keys, &target, None)?;
    if let Some(raw) = lead {
        let key = cx.fresh_key();
        cx.txs[d].insert(key.clone(), Block::new(raw.into(), vec![]));
        cx.txs[d].siblings_mut(None)?.insert(at, key);
        cx.txs[d].kind(&[EditKind::InsertBlocks]);
    }
    if let Some(raw) = stub {
        let sources: Vec<_> = cx.transfers.iter().map(|edge| edge.0.clone()).collect();
        for source in sources {
            let s = cx.tx_of_page(&source)?;
            let key = cx.fresh_key();
            cx.txs[s].insert(key.clone(), Block::new(raw.into(), vec![]));
            cx.txs[s].siblings_mut(None)?.push(key);
            cx.txs[s].kind(&[EditKind::InsertBlocks]);
        }
    }
    if let Some(p) = placeholder {
        let tx = &mut cx.txs[d];
        tx.detach(&p)?;
        tx.remove_subtree(&p)?;
        tx.kind(&[EditKind::DeleteBlocks]);
    }
    Ok(())
}

/// Blank as the window's JavaScript `trim` reads it (develop's placeholder
/// test): Unicode White_Space except U+0085, and U+FEFF.
fn blank(raw: &str) -> bool {
    raw.chars()
        .all(|c| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::tests::{page, run};

    fn verb(keys: &[&str], page: &str, lead: Option<&str>, stub: Option<&str>) -> Verb {
        Verb::MoveToPageEnd {
            keys: keys.iter().map(|k| k.to_string()).collect(),
            page: page.into(),
            lead: lead.map(str::to_string),
            stub: stub.map(str::to_string),
        }
    }

    #[test]
    fn moves_in_key_order_with_a_lead_and_drops_the_placeholder() {
        let first = page(
            "First",
            &[("f", "TODO first", &["child"]), ("child", "note", &[])],
            &["f"],
        );
        let second = page("Second", &[("s", "TODO second", &[])], &["s"]);
        let mut today = page("Today", &[("p", " ", &[])], &["p"]);
        let change = run(
            &[first, second, today.clone()],
            verb(&["s", "f"], "Today", Some("Carried over"), None),
        )
        .unwrap();
        let edges: Vec<_> = change
            .transfers
            .iter()
            .map(|(from, to)| (from.as_str(), to.as_str()))
            .collect();
        assert_eq!(edges, [("Second", "Today"), ("First", "Today")]);
        let destination = change.pages.iter().find(|p| p.name == "Today").unwrap();
        assert_eq!(
            destination.kinds,
            [
                EditKind::MoveBlocks,
                EditKind::InsertBlocks,
                EditKind::DeleteBlocks
            ]
        );
        assert_eq!(destination.deleted, ["p"]);
        for source in change.pages.iter().filter(|p| p.name != "Today") {
            assert_eq!(source.kinds, [EditKind::MoveBlocks]);
        }
        assert_eq!(change.keys_used, 1);
        change.apply_to(&mut today);
        assert_eq!(today.roots, ["n0", "s", "f"]);
        assert_eq!(today.blocks["n0"].raw, "Carried over");
        assert_eq!(today.blocks["f"].children, ["child"]);
        assert_eq!(today.blocks["child"].raw, "note");
    }

    #[test]
    fn moves_the_headers_children_and_appends_a_stub_to_the_source() {
        let mut day = page(
            "Day",
            &[
                ("h", "alias:: a", &["c"]),
                ("c", "child", &[]),
                ("r", "root", &[]),
            ],
            &["h", "r"],
        );
        day.header_root = Some("h".into());
        let mut trip = page("Trip", &[("t", "trip plan", &[])], &["t"]);
        let change = run(
            &[day.clone(), trip.clone()],
            verb(&["c", "r"], "Trip", None, Some("Moved to [[Trip]]")),
        )
        .unwrap();
        let source = change.pages.iter().find(|p| p.name == "Day").unwrap();
        let destination = change.pages.iter().find(|p| p.name == "Trip").unwrap();
        assert_eq!(source.kinds, [EditKind::MoveBlocks, EditKind::InsertBlocks]);
        assert_eq!(destination.kinds, [EditKind::MoveBlocks]);
        change.apply_to(&mut day);
        change.apply_to(&mut trip);
        assert_eq!(day.roots, ["h", "n0"]);
        assert_eq!(day.blocks["h"].raw, "alias:: a");
        assert!(day.blocks["h"].children.is_empty());
        assert_eq!(day.blocks["n0"].raw, "Moved to [[Trip]]");
        assert_eq!(trip.roots, ["t", "c", "r"]);
    }

    #[test]
    fn only_a_lone_blank_leaf_outside_the_header_is_a_placeholder() {
        let source = page("Day", &[("r", "note", &[])], &["r"]);
        let mut header = page("Header", &[("p", "", &[])], &["p"]);
        header.header_root = Some("p".into());
        for (mut dest, expected) in [
            (
                page("Next line", &[("p", "\u{85}", &[])], &["p"]),
                vec!["p", "r"],
            ),
            (page("BOM", &[("p", "\u{feff}", &[])], &["p"]), vec!["r"]),
            (page("Spaces", &[("p", "  ", &[])], &["p"]), vec!["r"]),
            (
                page("Parent", &[("p", "", &["c"]), ("c", "note", &[])], &["p"]),
                vec!["p", "r"],
            ),
            (
                page("Two roots", &[("p", "", &[]), ("q", "", &[])], &["p", "q"]),
                vec!["p", "q", "r"],
            ),
            (header, vec!["p", "r"]),
        ] {
            let change = run(
                &[source.clone(), dest.clone()],
                verb(&["r"], &dest.name, None, None),
            )
            .unwrap();
            change.apply_to(&mut dest);
            assert_eq!(dest.roots, expected, "{}", dest.name);
            assert_eq!(
                dest.blocks.contains_key("p"),
                expected.contains(&"p"),
                "{}",
                dest.name
            );
        }
    }

    #[test]
    fn refuses_to_move_a_first_root_marked_as_the_header() {
        let mut day = page("Day", &[("h", "alias:: a", &[])], &["h"]);
        day.header_root = Some("h".into());
        let dest = page("Dest", &[], &[]);
        assert_eq!(
            run(&[day, dest], verb(&["h"], "Dest", None, Some("stub"))),
            Err(Reason::HeaderRoot)
        );
    }

    #[test]
    fn refuses_a_read_only_destination() {
        let day = page("Day", &[("r", "note", &[])], &["r"]);
        let mut dest = page("Dest", &[], &[]);
        dest.read_only = true;
        assert_eq!(
            run(&[day, dest], verb(&["r"], "Dest", None, None)),
            Err(Reason::ReadOnly)
        );
    }

    #[test]
    fn move_to_refuses_a_key_missing_from_its_parents_list() {
        let pages = [page(
            "Day",
            &[("p", "parent", &["c"]), ("c", "child", &[])],
            &["p"],
        )];
        let mut cx = Cx {
            pages: &pages,
            hide: &HidePolicy::Builtin,
            txs: Vec::new(),
            keys: KeySource::default(),
            used: 0,
            focus: None,
            notices: Vec::new(),
            transfers: Vec::new(),
        };
        let tx = cx.tx_of_page("Day").unwrap();
        cx.txs[tx].block_mut("p").unwrap().children.clear();
        let target = Place::Slot {
            parent: None,
            page: "Day".into(),
            index: 1,
        };
        assert_eq!(
            move_to(&mut cx, &["c".into()], &target, None),
            Err(Reason::Incomplete)
        );
    }
}

//! The materialized Markdown page header ([`OutlinePage::header_root`]) stays
//! the page's header through every verb (GH #210 F1).
use super::*;

/// `key` is the page's header and its first root.
pub(super) fn is_first_root_header(tx: &PageTx, key: &str) -> bool {
    first_root_header(tx.base).map(String::as_str) == Some(key)
}

fn first_root_header(page: &OutlinePage) -> Option<&Key> {
    page.header_root
        .as_ref()
        .filter(|id| page.roots.first() == Some(id))
}

pub(super) fn insert_page_start(
    cx: &mut Cx,
    page: &str,
    key: &str,
    raw: &str,
    header: bool,
) -> Result<(), Reason> {
    let t = cx.tx_of_page(page)?;
    cx.writable(t)?;
    let tx = &mut cx.txs[t];
    let previous = first_root_header(tx.base);
    if tx.parent.contains_key(key) {
        return Err(Reason::Incomplete);
    }
    let index = usize::from(!header && previous.is_some());
    if header {
        tx.header = Some((previous.cloned(), key.into()));
    }
    tx.siblings_mut(None)?.insert(index, key.into());
    tx.insert(key.into(), Block::new(raw.into(), vec![]));
    tx.kind(&[EditKind::InsertBlocks]);
    Ok(())
}

pub(super) fn remove_page_header(
    cx: &mut Cx,
    key: &str,
    successor: Option<&str>,
) -> Result<(), Reason> {
    let t = cx.tx_of(key)?;
    cx.writable(t)?;
    let tx = &mut cx.txs[t];
    if !is_first_root_header(tx, key)
        || !tx.block(key).ok_or(Reason::Incomplete)?.children.is_empty()
    {
        return Err(Reason::HeaderRoot);
    }
    if let Some(next) = successor {
        if tx.base.roots.get(1).map(String::as_str) != Some(next) {
            return Err(Reason::HeaderRoot);
        }
        tx.header = Some((None, next.into()));
    }
    tx.siblings_mut(None)?.remove(0);
    tx.blocks.insert(key.into(), None);
    tx.kind(&[EditKind::DeleteBlocks]);
    Ok(())
}

/// Enter in the page header (`split`): the header is one text field, as OG's
/// page-properties editor is, where Enter on a property line inserts a newline
/// (`dwim-in-properties`, `handler/editor.cljs:2288`, `(insert "\n")`). A
/// split that would put a block above the header or carry any of its text out
/// of it inserts that newline at the caret instead; only Enter with nothing
/// after the caret leaves the header, into a new block below it (never a
/// child). Differs from OG on a non-property line of a header draft, where OG
/// splits: here the split would leave page properties in the outline (see
/// [`header_root_kept`]). `cut` is where the caret cuts the block's text.
pub(super) fn newline_in_header(
    cx: &mut Cx,
    t: usize,
    key: &str,
    cut: &editor_text::Cut,
) -> Result<(), Reason> {
    let (raw, caret) = cut.newline()?;
    let tx = &mut cx.txs[t];
    tx.block_mut(key)?.raw = raw;
    tx.kind(&[EditKind::SaveBlock]);
    cx.focus = Some(Focus {
        key: key.to_string(),
        raw_offset: Some(caret),
    });
    Ok(())
}

/// The page header stays the page's header (GH #210 F1). A block materialized
/// from an unbulleted Markdown page header ([`OutlinePage::header_root`]) that
/// is the page's first root before a verb is still its first root, and still
/// on the page, after it, unless the verb deletes it. (Nesting a block under
/// the header is the GH #638 family: indent refuses it, a pasted outline may
/// do it (fixture m1), and the window reports and repairs it.) Any other result is the shape the store's page-header firewall
/// refuses to save ("refusing to move page-header property into outline
/// content", GH #163; threat: a frontend edit that would reclassify page
/// properties as outline content, the malformed-input row): the page would then
/// retry forever and no later edit on it would save. So the verb refuses here,
/// before anything changes, with [`Reason::HeaderRoot`], as indenting under the
/// header already does (GH #638). OG has no such state: its Enter on a property
/// line inserts a newline (`dwim-in-properties`), and its writer re-promotes
/// whatever first block carries properties. O(touched pages).
pub(super) fn header_root_kept(cx: &Cx, verb: &Verb) -> Result<(), Reason> {
    for tx in &cx.txs {
        let next = tx.header.as_ref().map(|(_, next)| next);
        let Some(header) = next.or_else(|| first_root_header(tx.base)) else {
            continue;
        };
        let roots = tx.roots.as_deref().unwrap_or(&tx.base.roots);
        let deleted = matches!(tx.blocks.get(header), Some(None));
        if deleted
            && matches!(
                verb,
                Verb::Delete { .. }
                    | Verb::RemovePageHeader { .. }
                    | Verb::InsertOutline {
                        source: Source::Copy | Source::Move,
                        ..
                    }
            )
        {
            continue;
        }
        if deleted || roots.first() != Some(header) {
            return Err(Reason::HeaderRoot);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_start_placement_and_header_replay() {
        let insert = |key: &str, raw: &str, header| Verb::InsertPageStart {
            page: "page".into(),
            key: key.into(),
            raw: raw.into(),
            header,
        };
        let remove = |key: &str, successor: Option<&str>| Verb::RemovePageHeader {
            key: key.into(),
            successor: successor.map(String::from),
        };
        let cases = [
            (
                "empty",
                Format::Md,
                vec![],
                None,
                insert("a", "tags:: old", true),
                vec!["a"],
                Some((None, "a")),
            ),
            (
                "body only",
                Format::Md,
                vec!["body"],
                None,
                insert("a", "tags:: old", true),
                vec!["a", "body"],
                Some((None, "a")),
            ),
            (
                "header only",
                Format::Md,
                vec!["a"],
                Some("a"),
                remove("a", None),
                vec![],
                None,
            ),
            (
                "remove the last property",
                Format::Md,
                vec!["a", "b", "body"],
                Some("a"),
                remove("a", None),
                vec!["b", "body"],
                None,
            ),
            (
                "Undo after save adopted b",
                Format::Md,
                vec!["b", "body"],
                Some("b"),
                insert("a", "tags:: edited", true),
                vec!["a", "b", "body"],
                Some((Some("b"), "a")),
            ),
            (
                "Redo reinstates b",
                Format::Md,
                vec!["a", "b", "body"],
                Some("a"),
                remove("a", Some("b")),
                vec!["b", "body"],
                Some((None, "b")),
            ),
            (
                "opening without a header",
                Format::Md,
                vec!["body"],
                None,
                insert("opening", "Opening.", false),
                vec!["opening", "body"],
                None,
            ),
            (
                "opening with a header",
                Format::Md,
                vec!["a", "body"],
                Some("a"),
                insert("opening", "Opening.", false),
                vec!["a", "opening", "body"],
                None,
            ),
            (
                "Org opening",
                Format::Org,
                vec!["body"],
                None,
                insert("opening", "Opening.", false),
                vec!["opening", "body"],
                None,
            ),
        ];
        for (case, format, roots, header_root, verb, expected_roots, marks) in cases {
            let page = OutlinePage {
                name: "page".into(),
                format,
                pre_block: None,
                blocks: roots
                    .iter()
                    .map(|&id| (id.into(), Block::new(id.into(), vec![])))
                    .collect(),
                roots: roots.into_iter().map(String::from).collect(),
                header_root: header_root.map(String::from),
                read_only: false,
                frozen: false,
            };
            let change = apply(&[page], &verb, &KeySource::default()).unwrap();
            let patch = &change.pages[0];
            assert_eq!(patch.roots.as_ref().unwrap(), &expected_roots, "{case}");
            assert_eq!(
                patch.header,
                marks.map(|(old, new)| (old.map(String::from), new.into())),
                "{case}"
            );
            match verb {
                Verb::InsertPageStart { key, raw, .. } => {
                    assert_eq!(patch.upserts.len(), 1, "{case}");
                    assert_eq!(
                        (&patch.upserts[0].key, &patch.upserts[0].raw),
                        (&key, &raw),
                        "{case}"
                    );
                    assert!(patch.deleted.is_empty(), "{case}");
                }
                Verb::RemovePageHeader { key, .. } => {
                    assert_eq!(patch.deleted, [key], "{case}");
                    assert!(patch.upserts.is_empty(), "{case}");
                }
                _ => unreachable!(),
            }
        }
    }
}

//! Imported-forest insertion, shared by the window and command line.
use super::*;
use crate::block_identity::{self, Built, Lookups, Plan};
use std::collections::HashSet;

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> OutlinePage {
        OutlinePage {
            name: "P".into(),
            format: Format::Md,
            pre_block: None,
            roots: vec!["a".into()],
            blocks: HashMap::from([(
                "a".into(),
                Block {
                    raw: "anchor".into(),
                    children: vec![],
                },
            )]),
            header_root: None,
            read_only: false,
            frozen: false,
        }
    }

    #[test]
    fn imported_forests_check_depth_before_creating_any_blocks() {
        let mut node = OutlineNode {
            raw: "leaf".into(),
            children: vec![],
        };
        for _ in 1..OUTLINE_MAX_DEPTH {
            node = OutlineNode {
                raw: "parent".into(),
                children: vec![node],
            };
        }
        let mut verb = Verb::InsertOutline {
            place: Place::After { key: "a".into() },
            blocks: vec![node],
            live_ids: vec![],
            reuse: None,
            lookups: None,
        };
        assert_eq!(
            apply(&[page()], &verb, &Default::default())
                .unwrap()
                .keys_used,
            128
        );
        if let Verb::InsertOutline { place, .. } = &mut verb {
            *place = Place::LastChild { key: "a".into() };
        }
        assert_eq!(
            apply(&[page()], &verb, &Default::default()),
            Err(Reason::DepthCap)
        );
    }

    #[test]
    fn insertion_checks_writability_and_graph_identity_context() {
        let uuid = "6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f";
        let verb = Verb::InsertOutline {
            place: Place::After { key: "a".into() },
            blocks: vec![OutlineNode {
                raw: format!("new\nid:: {uuid}"),
                children: vec![],
            }],
            live_ids: vec![uuid.to_uppercase()],
            reuse: None,
            lookups: None,
        };
        let mut p = page();
        p.frozen = true;
        assert_eq!(
            apply(&[p.clone()], &verb, &Default::default()),
            Err(Reason::Frozen)
        );
        p.frozen = false;
        p.read_only = true;
        assert_eq!(
            apply(&[p.clone()], &verb, &Default::default()),
            Err(Reason::ReadOnly)
        );
        p.read_only = false;
        let change = apply(&[p], &verb, &Default::default()).unwrap();
        assert!(change.pages[0].upserts.iter().any(|b| b.raw == "new"));
    }
}

/// Where an imported forest goes, and what the kernel's steps add to its
/// blocks: the anchor's inherited list type, and the reused host's hidden
/// metadata, with whether the host has an id (as reopen reads it).
struct Target {
    t: usize,
    parent: Option<Key>,
    at: usize,
    inherited: Option<String>,
    hidden: Option<(String, bool)>,
}

fn target(
    cx: &mut Cx,
    place: &Place,
    nodes: &[OutlineNode],
    reuse: Option<&str>,
) -> Result<Target, Reason> {
    let (t, parent, anchor) = match place {
        Place::Before { key } | Place::After { key } => {
            let t = cx.tx_of(key)?;
            (
                t,
                cx.txs[t].parent_of(key).map(str::to_string),
                Some(key.as_str()),
            )
        }
        Place::LastChild { key } => (cx.tx_of(key)?, Some(key.clone()), Some(key.as_str())),
        Place::Slot { parent, page, .. } => {
            (cx.tx_of_page(page)?, parent.clone(), parent.as_deref())
        }
    };
    cx.writable(t)?;
    let first = parent.as_deref().map_or(0, |p| cx.txs[t].depth_of(p) + 1);
    let mut pending: Vec<_> = nodes.iter().map(|n| (n, first)).collect();
    while let Some((node, depth)) = pending.pop() {
        if depth >= OUTLINE_MAX_DEPTH {
            return Err(Reason::DepthCap);
        }
        pending.extend(node.children.iter().map(|n| (n, depth + 1)));
    }
    let list = cx.txs[t].siblings(parent.as_deref())?;
    let at = match place {
        Place::Before { key } | Place::After { key } => {
            list.iter()
                .position(|k| k == key)
                .ok_or(Reason::Incomplete)?
                + usize::from(matches!(place, Place::After { .. }))
        }
        Place::LastChild { .. } => list.len(),
        Place::Slot { index, .. } if *index <= list.len() => *index,
        _ => return Err(Reason::Incomplete),
    };
    let format = cx.txs[t].base.format;
    let inherited = anchor
        .map(|k| {
            let b = cx.txs[t].block(k).ok_or(Reason::Incomplete)?;
            Ok(own_property(&b.raw, format, ORDER_LIST_KEY, false))
        })
        .transpose()?
        .flatten();
    let hidden = if let Some(key) = reuse {
        let b = cx.txs[t].block(key).ok_or(Reason::Incomplete)?;
        let text = editor_text::split(&b.raw, format.is_org(), &HidePolicy::Structural);
        if nodes.is_empty()
            || !b.children.is_empty()
            || !js_blank(&text.visible)
            || !editor_text::logbook_hidden(&b.raw, format.is_org()).is_empty()
            || list.get(at).map(String::as_str) != Some(key)
        {
            return Err(Reason::Incomplete);
        }
        Some((
            text.hidden,
            block_identity::claim(&b.raw, format.is_org()).id.is_some(),
        ))
    } else {
        None
    };
    Ok(Target {
        t,
        parent,
        at,
        inherited,
        hidden,
    })
}

/// Paste's rule ([`block_identity::plan`]) over the forest in document order
/// (a block before its children). Block `i`'s final raw is the kernel's: the
/// first block joined with the reused host's hidden metadata, then the
/// inherited list type on every block without its own; when the host has an
/// id, the first block is pasted as [`editor_text::under_host_id`] gives it.
/// An id is held when
/// `live_ids` names it (the window's loaded blocks and graph lookup), a block
/// of the given pages other than the reused host claims it, `lookups` holds
/// it, or an earlier pasted block claims it. Without `lookups` every id is
/// known (an import with no graph to ask).
fn planned(
    cx: &Cx,
    target: &Target,
    nodes: &[OutlineNode],
    live_ids: &[String],
    reuse: Option<&str>,
    lookups: &mut Lookups,
    asks: bool,
) -> Result<Plan, Reason> {
    fn preorder<'a>(nodes: &'a [OutlineNode], out: &mut Vec<&'a str>) {
        for node in nodes {
            out.push(&node.raw);
            preorder(&node.children, out);
        }
    }
    let mut raws = Vec::new();
    preorder(nodes, &mut raws);
    let format = cx.txs[target.t].base.format;
    let org = format.is_org();
    let first = match (&target.hidden, raws.first()) {
        (Some((_, true)), Some(raw)) => Some(editor_text::under_host_id(raw, org)),
        _ => None,
    };
    if let Some(first) = &first {
        raws[0] = first;
    }
    // A step that fails is a quarantined parse.
    let mut build = |i: usize, raw: &str| -> Option<Built> {
        let mut out = raw.to_string();
        if let Some((hidden, _)) = target.hidden.as_ref().filter(|_| i == 0) {
            out = join(&out, hidden, format).ok()?;
        }
        if let Some(value) = target.inherited.as_deref() {
            if own_property(&out, format, ORDER_LIST_KEY, true).is_none() {
                out = raw_with_order_list_type(&out, Some(value), format).ok()?;
            }
        }
        Some(if out == raw {
            Built::same(raw, org)
        } else {
            Built::from_steps(raw, out, org)
        })
    };
    let live: HashSet<String> = live_ids.iter().map(|id| id.to_lowercase()).collect();
    let mut pages: Option<HashSet<String>> = None;
    let mut holds = |id: &str| {
        live.contains(id)
            || pages
                .get_or_insert_with(|| {
                    cx.pages
                        .iter()
                        .flat_map(|page| {
                            page.blocks
                                .iter()
                                .filter(|(key, _)| Some(key.as_str()) != reuse)
                                .filter_map(|(_, block)| {
                                    block_identity::claim(&block.raw, page.format.is_org()).id
                                })
                        })
                        .map(|id| id.to_lowercase())
                        .collect()
                })
                .contains(id)
    };
    block_identity::plan(&raws, org, &mut build, &mut holds, lookups, asks)
        .ok_or(Reason::Unparseable)
}

/// The window's createOutline / insertOutlineBeside / insertOutlineChildren.
/// Keys are allocated in pre-order; each block's raw and fold are
/// [`planned`]'s. `lookups` are a paste's ([`paste_ids`]): an id they
/// leave unknown refuses as incomplete, a block still holding a held id
/// after its one removal as [`Reason::IdHeld`]. Every descendant inherits
/// from the same anchor.
pub(super) fn insert_outline(
    cx: &mut Cx,
    place: &Place,
    nodes: &[OutlineNode],
    live_ids: &[String],
    reuse: Option<&str>,
    lookups: Option<&Lookups>,
) -> Result<(), Reason> {
    let target = target(cx, place, nodes, reuse)?;
    let mut lookups = lookups.cloned();
    let asks = lookups.is_some();
    let plan = planned(
        cx,
        &target,
        nodes,
        live_ids,
        reuse,
        lookups.get_or_insert_with(Lookups::default),
        asks,
    )?;
    let blocks = match plan {
        Plan::Pasted(blocks) => blocks,
        Plan::Lookup(_) => return Err(Reason::Incomplete),
        Plan::Refused => return Err(Reason::IdHeld),
    };
    let Target { t, parent, at, .. } = target;
    fn create(
        cx: &mut Cx,
        t: usize,
        node: &OutlineNode,
        blocks: &mut std::vec::IntoIter<block_identity::Pasted>,
        host: Option<&str>,
    ) -> Result<Key, Reason> {
        let key = host.map_or_else(|| cx.fresh_key(), str::to_string);
        if host.is_none() && cx.pages.iter().any(|p| p.blocks.contains_key(&key)) {
            return Err(Reason::Incomplete);
        }
        let pasted = blocks.next().ok_or(Reason::Incomplete)?;
        let mut children = Vec::new();
        for child in &node.children {
            children.push(create(cx, t, child, blocks, None)?);
        }
        cx.txs[t].insert(
            key.clone(),
            Block {
                raw: pasted.built,
                children,
            },
        );
        cx.txs[t].collapsed.insert(key.clone(), pasted.collapsed);
        Ok(key)
    }
    let mut blocks = blocks.into_iter();
    let mut roots = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        let host = reuse.filter(|_| index == 0);
        roots.push(create(cx, t, node, &mut blocks, host)?);
    }
    if roots.is_empty() {
        return Ok(());
    }
    let focus = if reuse.is_none() && matches!(place, Place::Before { .. }) {
        roots.first()
    } else {
        roots.last()
    }
    .cloned();
    cx.txs[t]
        .siblings_mut(parent.as_deref())?
        .splice(at..at + usize::from(reuse.is_some()), roots);
    cx.txs[t].kind(if reuse.is_some() {
        &[EditKind::SaveBlock, EditKind::InsertBlocks]
    } else {
        &[EditKind::InsertBlocks]
    });
    cx.focus = focus.map(|key| Focus {
        key,
        raw_offset: None,
    });
    Ok(())
}

/// What the paste `verb` ([`Verb::InsertOutline`]) must still ask, given what
/// it was told (`lookups`), over the snapshot [`apply_with_policy`] reads: the
/// ids to ask about next, or lookups with which it applies. A block still
/// holding a held id after its one removal refuses with [`Reason::IdHeld`];
/// any other verb is incomplete. Cost: [`block_identity::plan`]'s.
pub fn paste_ids(
    pages: &[OutlinePage],
    verb: &Verb,
    hide: &HidePolicy,
) -> Result<PasteIds, Reason> {
    let Verb::InsertOutline {
        place,
        blocks: nodes,
        live_ids,
        reuse,
        lookups,
    } = verb
    else {
        return Err(Reason::Incomplete);
    };
    let mut cx = Cx {
        pages,
        hide,
        txs: Vec::new(),
        keys: KeySource::default(),
        used: 0,
        focus: None,
        notices: Vec::new(),
        transfers: Vec::new(),
    };
    let (reuse, mut lookups) = (reuse.as_deref(), lookups.clone().unwrap_or_default());
    let target = target(&mut cx, place, nodes, reuse)?;
    match planned(&cx, &target, nodes, live_ids, reuse, &mut lookups, true)? {
        Plan::Lookup(ids) => Ok(PasteIds::Lookup { ids, lookups }),
        Plan::Pasted(_) => Ok(PasteIds::Ready { lookups }),
        Plan::Refused => Err(Reason::IdHeld),
    }
}

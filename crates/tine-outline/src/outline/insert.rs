//! Outline insertion, shared by the window and command line.
use super::*;
use std::collections::HashSet;
use tine_text::block_regions;

/// Whether the incoming text is an import, private copy or eligible cut.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    Imported,
    Copy,
    Move,
}

/// When insertion beside a childless host may replace it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostRule {
    #[default]
    Keep,
    IfEmpty,
    IfBlank,
}

struct Incoming<'a> {
    node: &'a OutlineNode,
    text: editor_text::Pasted<'a>,
    move_key: Option<String>,
    ids: Vec<String>,
}

impl Incoming<'_> {
    fn remove_held(&mut self, held: &HashSet<String>) {
        if self.ids.iter().any(|id| held.contains(id)) {
            self.ids = self.text.remove_ids();
        }
    }
}

fn paste_nodes(
    nodes: &[OutlineNode],
    first: usize,
    org: bool,
) -> impl Iterator<Item = (&OutlineNode, usize, bool)> {
    let mut pending: Vec<_> = nodes.iter().rev().map(|n| (n, first)).collect();
    std::iter::from_fn(move || {
        let (node, depth) = pending.pop()?;
        pending.extend(node.children.iter().rev().map(|n| (n, depth + 1)));
        Some((node, depth, node.format.map_or(org, Format::is_org)))
    })
}

/// Whether `nodes` fit under [`OUTLINE_MAX_DEPTH`] with their roots at depth
/// `first`: the insert's own rule, which the window also asks before a
/// gesture's awaits. O(nodes).
pub fn fits(nodes: &[OutlineNode], first: usize) -> bool {
    paste_nodes(nodes, first, false).all(|(_, depth, _)| depth < OUTLINE_MAX_DEPTH)
}

/// `nodes` as an Org page reads them: a body line that opens a block there is a
/// child of the block it stood in, before that block's own children, so saving
/// and reading the page again changes no block. O(pasted bytes).
fn org_nodes(nodes: &[OutlineNode]) -> Vec<OutlineNode> {
    let read = |node: &OutlineNode| {
        let block = |raw, children| OutlineNode {
            format: node.format,
            ..OutlineNode::new(raw, children)
        };
        let mut texts = editor_text::org_openings(&node.raw)
            .unwrap_or_else(|| vec![node.raw.clone()])
            .into_iter();
        let own = texts.next().unwrap_or_default();
        let mut children: Vec<_> = texts.map(|raw| block(raw, vec![])).collect();
        children.extend(org_nodes(&node.children));
        OutlineNode {
            key: node.key.clone(),
            ..block(own, children)
        }
    };
    nodes.iter().map(read).collect()
}

/// Distinct ID claims to look up before insertion, including non-primary rows.
/// O(pasted bytes). A quarantined node refuses the whole lookup.
pub fn paste_ids(nodes: &[OutlineNode], org: bool) -> Option<Vec<String>> {
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for (node, _, from_org) in paste_nodes(nodes, 0, org) {
        let text = editor_text::Pasted::read(&node.raw, from_org)?;
        ids.extend(
            text.id_claims()
                .filter(|id| !id.is_empty() && seen.insert(id.clone())),
        );
    }
    Some(ids)
}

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
        let mut node = OutlineNode::new("leaf".into(), vec![]);
        for _ in 1..OUTLINE_MAX_DEPTH {
            node = OutlineNode::new("parent".into(), vec![node]);
        }
        let mut verb = Verb::InsertOutline {
            place: Place::After { key: "a".into() },
            blocks: vec![node],
            live_ids: vec![],
            source: Source::Imported,
            host: HostRule::Keep,
            host_referenced: false,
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
        if let Verb::InsertOutline { blocks, .. } = &verb {
            assert!(fits(blocks, 0) && !fits(blocks, 1));
        }
    }

    #[test]
    fn insertion_checks_writability_and_graph_identity_context() {
        let uuid = "6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f";
        let verb = Verb::InsertOutline {
            place: Place::After { key: "a".into() },
            blocks: vec![OutlineNode::new(format!("new\nid:: {uuid}"), vec![])],
            live_ids: vec![uuid.to_uppercase()],
            source: Source::Imported,
            host: HostRule::Keep,
            host_referenced: false,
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

    #[test]
    fn an_insert_gives_the_blocks_a_reopened_org_page_has() {
        const LINES: [&str; 12] = [
            "* a",
            "** b",
            "*",
            "***\tc",
            "  * d",
            "- e",
            "# F",
            "text",
            "",
            "#+BEGIN_SRC",
            "#+END_SRC",
            "* \u{17e} g",
        ];
        fn dto(p: &OutlinePage, keys: &[String]) -> Vec<tine_text::DocBlock> {
            let block = |key: &String| {
                let mut b = tine_text::DocBlock::new(p.blocks[key].raw.clone());
                b.children = dto(p, &p.blocks[key].children);
                b
            };
            keys.iter().map(block).collect()
        }
        fn rows(blocks: &[tine_text::DocBlock], depth: usize, out: &mut Vec<(usize, String)>) {
            for b in blocks {
                out.push((depth, b.raw().trim_end_matches('\n').to_string()));
                rows(&b.children, depth + 1, out);
            }
        }
        let (mut seed, mut opened) = (7usize, 0);
        let mut pick = |n: usize| {
            seed = (seed * 1_103_515_245 + 12_345) % (1 << 31);
            (seed >> 8) % n
        };
        for _ in 0..3000 {
            let mut text = |title: &str| {
                let mut lines = vec![title];
                (0..pick(6)).for_each(|_| lines.push(LINES[pick(LINES.len())]));
                lines.join("\n")
            };
            // An unclosed literal reaches over the blocks after it, however they came to be.
            let blocks = [text("one"), text("two"), text("")];
            if blocks
                .iter()
                .any(|b| b.contains("#+") && !b.ends_with("#+END_SRC"))
            {
                continue;
            }
            let [one, two, three] = blocks;
            let child = OutlineNode::new(two, vec![]);
            let nodes = vec![
                OutlineNode::new(one.clone(), vec![child]),
                OutlineNode::new(three, vec![]),
            ];
            let mut p = page();
            p.format = Format::Org;
            let verb = Verb::InsertOutline {
                place: Place::After { key: "a".into() },
                blocks: nodes,
                live_ids: vec![],
                source: Source::Imported,
                host: HostRule::Keep,
                host_referenced: false,
            };
            apply(&[p.clone()], &verb, &Default::default())
                .unwrap()
                .apply_to(&mut p);
            opened += usize::from(p.blocks.len() > 4);
            let doc = tine_text::Document {
                pre_block: None,
                roots: dto(&p, &p.roots),
                org: true,
            };
            let (mut before, mut after) = (vec![], vec![]);
            rows(&doc.roots, 0, &mut before);
            let saved = tine_text::org::serialize_org(&doc);
            rows(&tine_text::org::parse_org(&saved).roots, 0, &mut after);
            assert_eq!(before, after, "{one:?}\n{saved}");
        }
        assert!(opened > 100, "{opened}");
    }

    #[test]
    fn moved_keys_distinct() {
        let id = "6512bd43-d9ca-0e3b-7f7a-1a2b3c4d5e6f";
        let mut first = OutlineNode::new("One".into(), vec![]);
        first.key = Some(id.into());
        let second = OutlineNode::new(format!("Two\nid:: {id}"), vec![]);
        let verb = Verb::InsertOutline {
            place: Place::After { key: "a".into() },
            blocks: vec![first, second],
            live_ids: vec![],
            source: Source::Move,
            host: HostRule::Keep,
            host_referenced: false,
        };
        let mut p = page();
        let change = apply(&[p.clone()], &verb, &Default::default()).unwrap();
        change.apply_to(&mut p);
        assert_eq!(change.moved_ids, Some(vec![id.into()]));
        assert_eq!(p.roots[2], id);
        assert_ne!(p.roots[1], id);
        assert_eq!(p.blocks[&p.roots[1]].raw, "One");
        assert_eq!(p.blocks[id].raw, format!("Two\nid:: {id}"));
    }
}

/// Insert a forest, deciding which IDs travel and whether to replace the host.
/// Imported IDs are reserved in creation order, before host and list metadata.
pub(super) fn insert_outline(
    cx: &mut Cx,
    place: &Place,
    nodes: &[OutlineNode],
    live_ids: &[String],
    mut source: Source,
    host: HostRule,
    host_referenced: bool,
) -> Result<(), Reason> {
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
    let org = cx.txs[t].base.format.is_org();
    let read;
    let nodes = if org && fits(nodes, first) {
        read = org_nodes(nodes);
        &read
    } else {
        nodes
    };
    if !fits(nodes, first) {
        return Err(Reason::DepthCap);
    }
    let imported = source == Source::Imported;
    let mut live: HashSet<_> = live_ids.iter().map(|id| id.to_lowercase()).collect();
    let mut moved = HashSet::new();
    let mut incoming = Vec::new();
    for (node, _, from_org) in paste_nodes(nodes, first, org) {
        let text = editor_text::Pasted::read(&node.raw, from_org).ok_or(Reason::Unparseable)?;
        let (move_key, ids) = if source == Source::Copy {
            (None, Vec::new())
        } else {
            text.primary_ids()
        };
        let mut block = Incoming {
            node,
            text,
            ids,
            move_key,
        };
        if imported {
            block.remove_held(&live);
        } else if source == Source::Move
            && block.ids.iter().any(|id| {
                tine_text::authored::AuthoredId::parse(id).is_none()
                    || live.contains(id)
                    || !moved.insert(id.clone())
            })
        {
            source = Source::Copy;
        }
        incoming.push(block);
    }
    let list = cx.txs[t].siblings(parent.as_deref())?;
    let mut at = match place {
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
    let inherited = anchor
        .filter(|_| imported)
        .map(|k| {
            let b = cx.txs[t].block(k).ok_or(Reason::Incomplete)?;
            Ok::<_, Reason>(own_list_type(&b.raw, org))
        })
        .transpose()?
        .flatten();
    let replacement = match place {
        Place::Before { key } | Place::After { key } if host != HostRule::Keep => {
            let b = cx.txs[t].block(key).ok_or(Reason::Incomplete)?;
            (b.children.is_empty()
                && (host != HostRule::IfBlank || editor_text::js_blank(&b.raw))
                && (imported || !host_referenced && block_regions::block_id(&b.raw, org).is_none()))
            .then(|| editor_text::reusable_host(&b.raw, org))
            .flatten()
            .map(|hidden| (key.as_str(), hidden))
        }
        _ => None,
    };
    if imported {
        for page in cx.pages {
            for block in page.blocks.values() {
                if let Some(id) = block_regions::block_id(&block.raw, page.format.is_org()) {
                    live.insert(id.to_lowercase());
                }
            }
        }
    }
    let keeping = source == Source::Move;
    let ids = if keeping { &mut moved } else { &mut live };
    fn create<'a>(
        cx: &mut Cx,
        t: usize,
        incoming: &mut impl Iterator<Item = Incoming<'a>>,
        source: Source,
        inherited: Option<&str>,
        ids: &mut HashSet<String>,
        host: Option<(&str, &str)>,
    ) -> Result<Key, Reason> {
        let mut block = incoming.next().ok_or(Reason::Incomplete)?;
        let keeping = source == Source::Move;
        let key = if let Some((key, _)) = host {
            key.to_owned()
        } else if keeping {
            let key = block.move_key.take().or_else(|| {
                block
                    .node
                    .key
                    .clone()
                    .filter(|key| !ids.contains(&key.to_lowercase()))
            });
            key.unwrap_or_else(|| cx.fresh_key())
        } else {
            cx.fresh_key()
        };
        if host.is_none() && cx.pages.iter().any(|p| p.blocks.contains_key(&key)) {
            return Err(Reason::Incomplete);
        }
        let mut children = Vec::new();
        for _ in &block.node.children {
            children.push(create(cx, t, incoming, source, inherited, ids, None)?);
        }
        let org = cx.txs[t].base.format.is_org();
        if source == Source::Imported {
            block.remove_held(ids);
            ids.extend(block.ids);
        }
        let source_collapsed = block.text.collapsed();
        let mut raw = if source == Source::Imported {
            block.text.into_raw()
        } else {
            block.text.translated(org, keeping)?
        };
        if let Some((_, hidden)) = host {
            raw = editor_text::join(&raw, hidden, org).map_err(|_| Reason::Unparseable)?;
        }
        let inherited = inherited.filter(|_| own_list_type(&raw, org).is_none());
        if let Some(value) = inherited {
            raw = editor_text::with_list_type(&raw, org, Some(value))?;
        }
        let collapsed = if block.node.format.is_none() && (host.is_some() || inherited.is_some()) {
            block_regions::is_collapsed(&raw, org)
        } else {
            source_collapsed
        };
        cx.txs[t].insert(key.clone(), Block { raw, children });
        cx.txs[t].collapsed.insert(key.clone(), collapsed);
        Ok(key)
    }
    let mut roots = Vec::new();
    let mut incoming = incoming.into_iter();
    for index in 0..nodes.len() {
        let reuse = replacement
            .as_ref()
            .filter(|_| imported && index == 0)
            .map(|(key, hidden)| (*key, hidden.as_str()));
        roots.push(create(
            cx,
            t,
            &mut incoming,
            source,
            inherited.as_deref(),
            ids,
            reuse,
        )?);
    }
    if roots.is_empty() {
        return Ok(());
    }
    let focus = if replacement.is_none() && matches!(place, Place::Before { .. }) {
        roots.first()
    } else {
        roots.last()
    }
    .cloned();
    if let Some((key, _)) = &replacement {
        at -= usize::from(matches!(place, Place::After { .. }));
        if !imported {
            cx.txs[t].remove_subtree(key)?;
        }
    }
    cx.txs[t]
        .siblings_mut(parent.as_deref())?
        .splice(at..at + usize::from(replacement.is_some()), roots);
    let inserted = if keeping {
        EditKind::MoveBlocks
    } else {
        EditKind::InsertBlocks
    };
    let replaced = [inserted, EditKind::DeleteBlocks];
    cx.txs[t].kind(if replacement.is_some() && imported {
        &[EditKind::SaveBlock, EditKind::InsertBlocks]
    } else if replacement.is_some() {
        &replaced
    } else {
        std::slice::from_ref(&inserted)
    });
    if keeping {
        let mut ids = moved.into_iter().collect::<Vec<_>>();
        ids.sort_unstable();
        cx.moved_ids = Some(ids);
    }
    cx.focus = focus.map(|key| Focus {
        key,
        raw_offset: None,
    });
    Ok(())
}

use super::{Cx, EditKind, Key, Reason};
use std::collections::{HashMap, HashSet};

pub(super) fn replace_child_orders(cx: &mut Cx, orders: &[(Key, Vec<Key>)]) -> Result<(), Reason> {
    let mut txs = Vec::with_capacity(orders.len());
    for (parent, children) in orders {
        let t = cx.tx_of(parent)?;
        cx.writable(t)?;
        for child in children {
            if cx.tx_of(child)? != t {
                return Err(Reason::Incomplete);
            }
            if !cx.txs[t].subtree_fits(child, Some(parent))? {
                return Err(Reason::DepthCap);
            }
        }
        txs.push(t);
    }

    let mut parents = HashSet::with_capacity(orders.len());
    let mut before = Vec::new();
    let mut after = Vec::new();
    for ((parent, children), &t) in orders.iter().zip(&txs) {
        if !parents.insert(parent.as_str()) {
            return Err(Reason::Incomplete);
        }
        before.extend(cx.txs[t].siblings(Some(parent))?.iter().map(|key| (t, key)));
        after.extend(children.iter().map(|key| (t, key)));
    }
    before.sort_unstable();
    after.sort_unstable();
    if before != after {
        return Err(Reason::Incomplete);
    }
    drop((parents, before, after));

    let new_parent: HashMap<_, _> = orders
        .iter()
        .flat_map(|(parent, children)| children.iter().map(|key| (key.as_str(), parent.as_str())))
        .collect();
    let mut done = HashSet::with_capacity(orders.len());
    for ((parent, _), &t) in orders.iter().zip(&txs) {
        let tx = &cx.txs[t];
        let mut path = HashSet::new();
        let mut current = Some(parent.as_str());
        while let Some(key) = current.filter(|key| !done.contains(key)) {
            if !path.insert(key) {
                return Err(Reason::Cycle);
            }
            current = new_parent.get(key).copied().or_else(|| tx.parent_of(key));
        }
        done.extend(path);
    }

    for ((parent, children), t) in orders.iter().zip(txs) {
        let tx = &mut cx.txs[t];
        tx.block_mut(parent)?.children.clone_from(children);
        tx.kind(&[EditKind::MoveBlocks]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{apply, Block, KeySource, OutlinePage, Verb, OUTLINE_MAX_DEPTH};
    use super::*;
    use tine_base::format::Format;

    #[test]
    fn replacing_child_orders_refuses_a_subtree_beyond_the_depth_cap() {
        let keys: Vec<_> = (0..OUTLINE_MAX_DEPTH)
            .map(|depth| format!("d{depth}"))
            .collect();
        let mut blocks: HashMap<_, _> = keys
            .iter()
            .enumerate()
            .map(|(i, key)| {
                let children = keys.get(i + 1).cloned().into_iter().collect();
                (key.clone(), Block::new(key.clone(), children))
            })
            .collect();
        blocks.insert(
            "donor".into(),
            Block::new("donor".into(), vec!["child".into()]),
        );
        blocks.insert("child".into(), Block::new("child".into(), vec![]));
        let pages = [OutlinePage {
            name: "Deep".into(),
            format: Format::Md,
            pre_block: None,
            roots: vec![keys[0].clone(), "donor".into()],
            blocks,
            header_root: None,
            read_only: false,
            frozen: false,
        }];
        let before = pages.clone();
        let verb = Verb::ReplaceChildOrders {
            orders: vec![
                ("donor".into(), vec![]),
                (keys.last().unwrap().clone(), vec!["child".into()]),
            ],
        };

        assert_eq!(
            apply(&pages, &verb, &KeySource::default()),
            Err(Reason::DepthCap)
        );
        assert_eq!(pages, before);
    }
}

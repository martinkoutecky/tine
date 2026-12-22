use super::{Cx, EditKind, Key, Reason};
use std::collections::{HashMap, HashSet};

pub(super) fn replace_child_orders(cx: &mut Cx, orders: &[(Key, Vec<Key>)]) -> Result<(), Reason> {
    let mut txs = Vec::with_capacity(orders.len());
    for (parent, _) in orders {
        let t = cx.tx_of(parent)?;
        cx.writable(t)?;
        txs.push(t);
    }

    let mut parents = HashSet::with_capacity(orders.len());
    let mut before = HashMap::new();
    for ((parent, _), &t) in orders.iter().zip(&txs) {
        if !parents.insert(parent.as_str()) {
            return Err(Reason::Incomplete);
        }
        let depth = cx.txs[t].depth_of(parent) + 1;
        for key in cx.txs[t].siblings(Some(parent))? {
            if before.insert(key.as_str(), (t, depth)).is_some() {
                return Err(Reason::Incomplete);
            }
        }
    }
    let mut placed = HashSet::with_capacity(before.len());
    for ((parent, children), &t) in orders.iter().zip(&txs) {
        let depth = cx.txs[t].depth_of(parent) + 1;
        for child in children {
            let Some(&(from, old)) = before.get(child.as_str()) else {
                return Err(Reason::Incomplete);
            };
            if from != t || !placed.insert(child.as_str()) {
                return Err(Reason::Incomplete);
            }
            if depth > old && !cx.txs[t].fits_from(child, depth)? {
                return Err(Reason::DepthCap);
            }
        }
    }
    if placed.len() != before.len() {
        return Err(Reason::Incomplete);
    }
    drop((parents, before, placed));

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

    /// A page `rows` of children under `grid`, and `deep` one level below it.
    /// The rows' own children are listed but not given.
    fn partial() -> [OutlinePage; 1] {
        let block = |key: &str, children: &[&str]| {
            let children = children.iter().map(|c| c.to_string()).collect();
            (key.to_string(), Block::new(key.into(), children))
        };
        [OutlinePage {
            name: "Grid".into(),
            format: Format::Md,
            pre_block: None,
            roots: vec!["grid".into(), "other".into()],
            blocks: HashMap::from([
                block("grid", &["a", "b", "c"]),
                block("other", &["deep"]),
                block("deep", &["d"]),
            ]),
            header_root: None,
            read_only: false,
            frozen: false,
        }]
    }

    fn reorder(orders: &[(&str, &[&str])]) -> Result<super::super::Change, Reason> {
        let list = |keys: &[&str]| keys.iter().map(|k| k.to_string()).collect();
        let orders = orders.iter().map(|(p, c)| (p.to_string(), list(c)));
        let verb = Verb::ReplaceChildOrders {
            orders: orders.collect(),
        };
        assert!(verb.reads().iter().all(|read| !read.subtree));
        apply(&partial(), &verb, &KeySource::default())
    }

    #[test]
    fn a_reorder_needs_only_the_lists_of_the_parents_involved() {
        assert!(reorder(&[("grid", &["c", "a", "b"])]).is_ok());
        // `d` rises from depth 2 to depth 1: it fitted deeper.
        assert!(reorder(&[("grid", &["a", "d", "b", "c"]), ("deep", &[])]).is_ok());
    }

    #[test]
    fn a_child_that_goes_deeper_needs_its_subtree() {
        assert_eq!(
            reorder(&[("grid", &["a", "b"]), ("deep", &["d", "c"])]).err(),
            Some(Reason::Incomplete)
        );
    }

    #[test]
    fn a_reorder_that_loses_adds_or_repeats_a_child_is_refused() {
        for children in [&["a", "b"][..], &["a", "b", "c", "x"], &["a", "b", "b"]] {
            assert_eq!(
                reorder(&[("grid", children)]).err(),
                Some(Reason::Incomplete),
                "{children:?}"
            );
        }
    }
}

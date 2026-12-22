use super::*;

/// Run a verb with the host's graph-configured editor projection. No graph
/// reads or mutable global policy: every offset and mutation sees one snapshot.
pub fn apply_with_policy(
    pages: &[OutlinePage],
    verb: &Verb,
    keys: &KeySource,
    hide: &HidePolicy,
) -> Result<Change, Reason> {
    let mut cx = Cx {
        pages,
        hide,
        txs: Vec::new(),
        keys: keys.clone(),
        used: 0,
        focus: None,
        notices: Vec::new(),
        transfers: Vec::new(),
        moved_ids: None,
    };
    match verb {
        Verb::InsertPageStart {
            page,
            key,
            raw,
            header,
        } => header::insert_page_start(&mut cx, page, key, raw, *header)?,
        Verb::RemovePageHeader { key, successor } => {
            header::remove_page_header(&mut cx, key, successor.as_deref())?
        }
        Verb::InsertOutline {
            place,
            blocks,
            live_ids,
            source,
            host,
            host_referenced,
        } => insert_outline(
            &mut cx,
            place,
            blocks,
            live_ids,
            *source,
            *host,
            *host_referenced,
        )?,
        Verb::Split {
            key,
            raw_offset,
            editor_text,
            force_child,
            children_visible,
            keep_start_in_scope,
            intent,
        } => split(
            &mut cx,
            key,
            (*raw_offset, editor_text.as_deref()),
            *force_child,
            *children_visible,
            *keep_start_in_scope,
            *intent,
        )?,
        Verb::Merge {
            survivor,
            absorbed,
            absorbed_referenced,
        } => merge(&mut cx, survivor, absorbed, *absorbed_referenced)?,
        Verb::MergeMany {
            survivor,
            absorbed,
            referenced,
        } => merge_many::merge_many(&mut cx, survivor, absorbed, referenced)?,
        Verb::Indent { keys } => indent(&mut cx, keys)?,
        Verb::Outdent {
            keys,
            logical,
            retain,
        } => outdent::outdent(&mut cx, keys, *logical, retain)?,
        Verb::Delete { keys } => delete(&mut cx, keys)?,
        Verb::MoveTo {
            keys,
            to,
            inherit_from,
        } => move_to(&mut cx, keys, to, inherit_from.as_deref())?,
        Verb::MoveToPageEnd {
            keys,
            page,
            lead,
            stub,
            placeholder,
        } => page_end::move_to_page_end(
            &mut cx,
            keys,
            page,
            lead.as_deref(),
            stub.as_deref(),
            placeholder.as_deref(),
        )?,
        Verb::MoveUpDown {
            keys,
            up,
            within_siblings,
        } => move_up_down(&mut cx, keys, *up, *within_siblings)?,
        Verb::InsertEmptyChild { parent, at } => insert_empty_child(&mut cx, parent, *at)?,
        Verb::ReplaceChildOrders { orders } => reorder::replace_child_orders(&mut cx, orders)?,
    }
    header::header_root_kept(&cx, verb)?;
    Ok(cx.finish())
}

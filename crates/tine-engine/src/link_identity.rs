//! Creating the graph's link identity (GH #181): one file through a transaction.
use crate::transaction::WriteEngine;
use crate::{Area, Content, Store, StoreError, TxOutcome, Why};
use tine_store::link_identity::{decode, NAME};

/// The identity file of a graph that Tine is creating: a random UUID and LF.
pub fn new_link_identity() -> (Area, String, Vec<u8>) {
    let id = uuid::Uuid::new_v4();
    (Area::Meta, NAME.to_owned(), format!("{id}\n").into_bytes())
}

/// Return the graph UUID, or create it: at the first opening, or for Copy link and
/// `tine page current`. When it was not there before, `new` runs: it tells the list of this
/// device's graphs, which knows a renamed folder by its id.
/// O(128 bytes), plus transaction publication cost on first creation. One
/// file, 37 bytes independent of page size; no per-edit or transport record.
/// Disk/layout errors and malformed existing identity are returned unchanged.
/// Only a clean create collision reads the concurrent winner. Other failed
/// transactions reject, even when new bytes remain visible on disk.
pub fn ensure_link_identity(store: &Store, new: impl FnOnce()) -> Result<String, String> {
    let file = store
        .file_id(Area::Meta, NAME)
        .map_err(|e| format!("{e:?}"))?;
    match store.read(&file, Some(128)) {
        Ok((bytes, _)) => return decode(&bytes),
        Err(StoreError::NotFound(_)) => {}
        Err(e) => return Err(format!("{e:?}")),
    }
    let (_, _, bytes) = new_link_identity();
    let id = decode(&bytes);
    let tx = store.transaction(None);
    let change = tx.create(&file, Content::Bytes(bytes));
    let winner = || {
        store
            .read(&file, Some(128))
            .map_err(|e| format!("Couldn't read concurrent graph identity: {e:?}"))
            .and_then(|(bytes, _)| decode(&bytes))
    };
    match change.commit() {
        TxOutcome::Committed { .. } => {
            new();
            id
        }
        TxOutcome::NotCommitted {
            why: Why::Conflict { disk: Some(_), .. },
            rollback,
            publication_errors,
            ..
        } if rollback.undo_failed.is_empty() && publication_errors.is_empty() => {
            winner().inspect(|_| new())
        }
        TxOutcome::Overtaken { disk: Some(_), .. } => winner().inspect(|_| new()),
        outcome => Err(format!("Couldn't save graph link identity: {outcome:?}")),
    }
}

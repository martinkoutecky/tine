//! Creating the graph's link identity (GH #181): one file through a transaction.
use crate::transaction::WriteEngine;
use crate::{Area, Content, Store, StoreError, TxOutcome, Why};
use tine_store::link_identity::{decode, NAME};

/// Return the graph UUID, or create it: at the first opening, or for Copy link and
/// `tine page current`.
/// O(128 bytes), plus transaction publication cost on first creation. One
/// file, 37 bytes independent of page size; no per-edit or transport record.
/// Disk/layout errors and malformed existing identity are returned unchanged.
/// Only a clean create collision reads the concurrent winner. Other failed
/// transactions reject, even when new bytes remain visible on disk.
pub fn ensure_link_identity(store: &Store) -> Result<String, String> {
    let file = store
        .file_id(Area::Meta, NAME)
        .map_err(|e| format!("{e:?}"))?;
    match store.read(&file, Some(128)) {
        Ok((bytes, _)) => return decode(&bytes),
        Err(StoreError::NotFound(_)) => {}
        Err(e) => return Err(format!("{e:?}")),
    }
    let id = uuid::Uuid::new_v4().to_string();
    let tx = store.transaction(None);
    let change = tx.create(&file, Content::Bytes(format!("{id}\n").into_bytes()));
    match change.commit() {
        TxOutcome::Committed { .. } => Ok(id),
        TxOutcome::NotCommitted {
            why: Why::Conflict { disk: Some(_), .. },
            rollback,
            publication_errors,
            ..
        } if rollback.undo_failed.is_empty() && publication_errors.is_empty() => store
            .read(&file, Some(128))
            .map_err(|e| format!("Couldn't read concurrent graph identity: {e:?}"))
            .and_then(|(bytes, _)| decode(&bytes)),
        outcome => Err(format!("Couldn't save graph link identity: {outcome:?}")),
    }
}

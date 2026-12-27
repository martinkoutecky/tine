//! A page read's stamp for the watcher, and what a failed check of a save's
//! read back (`tine_store::host_seam::read_back`) is called.
use super::*;

/// A read's own stamp, for the watcher: its handle's metadata from before the
/// bytes, with their revision.
pub(super) fn observed(bytes: &[u8], metadata: &fs::Metadata) -> Option<Stamp> {
    Stamp::from_metadata(metadata).map(|stamp| stamp.with_rev(Some(FileRev::from_bytes(bytes))))
}

/// The failed check, for the page's notice (GH #811: it named no step, as
/// this failure has no OS error).
pub(super) fn failed_check(proof: UncertainProof) -> IoFailure {
    let operation = match proof {
        UncertainProof::PublicationUnread => "publication check: no stamp after rename",
        UncertainProof::PublicationDiffers => "publication check: read back other text",
        UncertainProof::PublicationMissing => "publication check: no file after directory sync",
        _ => "publication check: changed before directory sync",
    };
    IoFailure {
        kind: ErrorKind::Io,
        completed: true,
        operation: Some(operation),
        os_error: None,
    }
}

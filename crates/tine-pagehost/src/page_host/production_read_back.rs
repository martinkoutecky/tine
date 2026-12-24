//! The publication read: what a save finds at the page's path right after it
//! put its file there, and what a failed check of it is called.
use super::*;

/// A read's own stamp, for the watcher: its handle's metadata from before the
/// bytes, with their revision.
pub(super) fn observed(bytes: &[u8], metadata: &fs::Metadata) -> Option<Stamp> {
    Stamp::from_metadata(metadata).map(|stamp| stamp.with_rev(Some(FileRev::from_bytes(bytes))))
}

/// Read `path` back after its save wrote `written`: the first read's stamp
/// for the watcher ([`observed`]), and the same handle's file after the bytes
/// for the post-sync check (GH #811), if those bytes are `written`. Reading can
/// itself move a file's times: on Android shared storage with FUSE passthrough
/// the read copies the backing file's times into the inode, so only the
/// post-read stamp still describes the file the path holds (storage contract,
/// M3-1). A size or modification time that moved in the read may as well be
/// another program's write behind the bytes already read: then, and only then,
/// the file is read once more.
pub(super) fn read_published(
    path: &Path,
    written: &[u8],
) -> io::Result<(Option<Stamp>, Result<FileStamp, UncertainProof>)> {
    use std::io::Seek;
    let mut input = fs::File::open(path)?;
    let (mut bytes, mut opened) = read_parse_open_file(&mut input)?;
    let before = observed(&bytes, &opened);
    #[cfg(test)]
    if let Some(run) = PUBLICATION_READ_HOOK.take() {
        run();
    }
    for again in [true, false] {
        if bytes != written {
            return Ok((before, Err(UncertainProof::PublicationDiffers)));
        }
        let Some(after) = FileStamp::of(&input, &bytes) else {
            break;
        };
        let (modified, len, ..) = after.parts();
        if (modified, len) == (opened.modified().ok(), opened.len()) {
            return Ok((before, Ok(after)));
        }
        if again {
            input.rewind()?;
            (bytes, opened) = read_parse_open_file(&mut input)?;
        }
    }
    Ok((before, Err(UncertainProof::PublicationUnread)))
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

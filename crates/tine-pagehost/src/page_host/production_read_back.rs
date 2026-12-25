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
/// for the post-sync check (GH #811), if the file holds `written`. Reading can
/// itself move a file's times: on Android shared storage with FUSE passthrough
/// the read copies the backing file's times into the inode, so only the
/// post-read stamp still describes the file the path holds (storage contract,
/// M3-1). But a modification time that moved in the read, or a file no longer as
/// long as the bytes read (it gives no stamp, [`FileStamp::of`]), may as well be
/// another program's write around them. Such a read says nothing
/// about the text, equal or not: the file is read once more, and that read's
/// bytes decide. If the file moved in that read too, its post-read stamp may be
/// the other program's, so the post-sync check compares the bytes with it.
pub(super) fn read_published(
    path: &Path,
    written: &[u8],
) -> io::Result<(Option<Stamp>, Result<FileStamp, UncertainProof>)> {
    use std::io::Seek;
    let mut input = fs::File::open(path)?;
    let mut read = || {
        input.rewind()?;
        let (bytes, opened) = read_parse_open_file(&mut input)?;
        // Before the post-read stamp: on a WSL folder the first look at a file
        // gives another creation time than every later one (GH #1033).
        let before = observed(&bytes, &opened);
        #[cfg(test)]
        if let Some(run) = PUBLICATION_READ_HOOK.take() {
            run();
        }
        let after = FileStamp::of(&input, &bytes);
        let moved = (after.as_ref()).is_none_or(|after| after.parts().0 != opened.modified().ok());
        io::Result::Ok((bytes, before, after, moved))
    };
    let (mut bytes, before, mut after, moved) = read()?;
    if moved {
        let again;
        (bytes, _, after, again) = read()?;
        if again {
            after = after.and_then(|after| after.with_bytes(&bytes));
        }
    }
    let verdict = if bytes == written {
        after.ok_or(UncertainProof::PublicationUnread)
    } else {
        Err(UncertainProof::PublicationDiffers)
    };
    Ok((before, verdict))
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

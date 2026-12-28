//! The one answer to "does the file hold what Tine wrote": every writer of a
//! graph's files asks it after its file is in place (the page host for a page,
//! the engine's transaction for any other file, a restore, a new graph).
use super::*;
use crate::FileRev;
use tine_files::stamp::FileStamp;
use tine_files::storage_diag::UncertainProof;

#[cfg(any(test, feature = "test-faults"))]
thread_local! {
    /// Run once after a read back's last byte, before its handle is asked
    /// what it read.
    pub static PUBLICATION_READ_HOOK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

/// What a writer put at a path.
#[derive(Clone, Copy)]
pub enum Written<'a> {
    /// A page's text: read behind the parse-input bound, with the watcher's stamp.
    Page(&'a [u8]),
    /// Another file's bytes.
    File(&'a [u8]),
    /// A file copied from a stream, known by its revision: never held in memory.
    Streamed(&'a FileRev),
}

/// What stands at the path.
enum Found {
    /// The file's bytes.
    Bytes(Vec<u8>),
    /// A streamed file's revision and length.
    Rev(FileRev, u64),
}

impl Found {
    /// The revision of what was found.
    fn rev(&self) -> FileRev {
        match self {
            Found::Bytes(bytes) => FileRev::from_bytes(bytes),
            Found::Rev(rev, _) => rev.clone(),
        }
    }
}

/// A read back's answer.
pub struct ReadBack {
    found: Found,
    /// The first read's stamp from before its bytes, for the watcher (a page's).
    pub before: Option<crate::watch::Stamp>,
    /// The file as it was after its bytes, if it holds what was written.
    pub written: Result<FileStamp, UncertainProof>,
}

impl ReadBack {
    /// Whether the file holds what was written (`false`: another program's
    /// version); an error when it kept changing, so neither can be said.
    pub fn holds_written(&self) -> io::Result<bool> {
        match self.written {
            Ok(_) => Ok(true),
            Err(UncertainProof::PublicationDiffers) => Ok(false),
            Err(_) => Err(io::Error::other(
                "the file kept changing as it was read back",
            )),
        }
    }

    /// The bytes the deciding read found, or for a stream only their revision.
    pub fn into_bytes(self) -> Result<Vec<u8>, FileRev> {
        match self.found {
            Found::Bytes(bytes) => Ok(bytes),
            Found::Rev(rev, _) => Err(rev),
        }
    }
}

impl Written<'_> {
    fn read(self, input: &mut fs::File) -> io::Result<(Found, fs::Metadata)> {
        if let Written::Page(_) = self {
            return read_parse_open_file(input)
                .map(|(bytes, opened)| (Found::Bytes(bytes), opened));
        }
        let opened = input.metadata()?;
        let found = if let Written::Streamed(_) = self {
            let (rev, len) = FileRev::from_reader(input)?;
            Found::Rev(rev, len)
        } else {
            let mut bytes = Vec::with_capacity(opened.len() as usize);
            input.read_to_end(&mut bytes)?;
            Found::Bytes(bytes)
        };
        Ok((found, opened))
    }

    fn is(self, found: &Found) -> bool {
        match (self, found) {
            (Written::Page(written) | Written::File(written), Found::Bytes(now)) => written == now,
            (Written::Streamed(written), Found::Rev(now, _)) => written == now,
            _ => false,
        }
    }
}

/// Read `path` back after its writer put `written` there: what it holds, and
/// whether that is what was written. Reading can itself move a file's times:
/// on Android shared storage with FUSE passthrough the read copies the backing
/// file's times into the inode, so only the post-read stamp still describes the
/// file the path holds (storage contract, M3-1; GH #811). But a modification
/// time that moved in the read, or a file no longer as long as the bytes read
/// (it gives no stamp, [`FileStamp::of`]), may as well be another program's
/// write around them. Such a read says nothing about the text, equal or not:
/// the file is read once more, and that read's bytes decide. If the file moved
/// in that read too, its post-read stamp may be the other program's, so a check
/// of it compares the bytes with it. One read of the file, or two.
pub fn read_back(path: &Path, written: Written<'_>) -> io::Result<ReadBack> {
    let mut input = fs::File::open(path)?;
    let mut read = || {
        std::io::Seek::rewind(&mut input)?;
        let (found, opened) = written.read(&mut input)?;
        // Before the post-read stamp: on a WSL folder the first look at a file
        // gives another creation time than every later one (GH #1033).
        let before = match written {
            Written::Page(_) => crate::watch::Stamp::from_metadata(&opened)
                .map(|stamp| stamp.with_rev(Some(found.rev()))),
            _ => None,
        };
        #[cfg(any(test, feature = "test-faults"))]
        if let Some(run) = PUBLICATION_READ_HOOK.take() {
            run();
        }
        let after = match &found {
            Found::Bytes(bytes) => FileStamp::of(&input, bytes),
            Found::Rev(_, len) => (input.metadata().ok())
                .and_then(|now| FileStamp::from_metadata(&now))
                .filter(|now| now.parts().1 == *len),
        };
        let moved = (after.as_ref()).is_none_or(|after| after.parts().0 != opened.modified().ok());
        io::Result::Ok((found, before, after, moved))
    };
    let (mut found, before, mut after, moved) = read()?;
    if moved {
        let again;
        (found, _, after, again) = read()?;
        if let (true, Found::Bytes(bytes)) = (again, &found) {
            after = after.and_then(|after| after.with_bytes(bytes));
        }
    }
    let written = if written.is(&found) {
        after.ok_or(UncertainProof::PublicationUnread)
    } else {
        Err(UncertainProof::PublicationDiffers)
    };
    Ok(ReadBack {
        found,
        before,
        written,
    })
}

/// Read back a new file that no transaction wrote (a new graph's): an error
/// unless it holds `bytes`. One read.
pub(crate) fn check_written(path: &Path, bytes: &[u8]) -> io::Result<()> {
    match read_back(path, Written::File(bytes))?.written {
        Ok(_) => Ok(()),
        Err(_) => Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "another program wrote it at the same moment",
        )),
    }
}

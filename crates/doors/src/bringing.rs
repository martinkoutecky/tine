//! Files that a window brings into the graph (N15): the one way for bytes from there. They come in pieces, each when the one
//! before it was taken, so that no file has to fit into the memory; what comes only in part is never in the graph.
//! WebKitGTK shows its page no file that is pasted or dropped. There the app takes it from the system and offers it: the page
//! is told a number and a name, and says whether it goes into the graph. It can't name a file itself.
use crate::device::InLanguage;
use crate::words;
use authority::Running;
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Cursor, Error, ErrorKind, Read, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use ts_rs::TS;

/// So often the store may ask whether the graph is being closed, while no piece comes.
const A_WHILE: Duration = Duration::from_millis(100);

/// A piece of a file from a window.
pub struct Piece {
    /// The window's own number for this file.
    pub number: u64,
    /// What the file is called; its first piece says it.
    pub name: Option<String>,
    pub bytes: Vec<u8>,
    pub is_last: bool,
}

/// `None`: no more will come.
type Next = Option<Vec<u8>>;
type Added = Receiver<std::result::Result<String, String>>;
/// By window and number.
type Files = HashMap<(usize, u64), (SyncSender<Next>, Added)>;

/// What the user has pasted, or dropped on a window.
pub enum Given {
    File(PathBuf),
    /// A picture that is in no file.
    Bytes {
        name: String,
        bytes: Vec<u8>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct Offered {
    pub number: u64,
    pub name: String,
}

/// All that the clipboard has for whoever pastes now. No words: `null`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
pub struct OnClipboard {
    pub text: Option<String>,
    pub html: Option<String>,
    /// Also a picture, if there is nothing else.
    pub files: Vec<Offered>,
}

#[derive(Default)]
pub(crate) struct Offers {
    given: HashMap<(usize, u64), Given>,
    /// The last number.
    last: u64,
}

impl Offers {
    pub(crate) fn offer(&mut self, window: usize, given: Vec<Given>) -> Vec<Offered> {
        let offered = given.into_iter().map(|given| {
            self.last += 1;
            let name = match &given {
                Given::File(path) => path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                Given::Bytes { name, .. } => name.clone(),
            };
            self.given.insert((window, self.last), given);
            Offered { number: self.last, name }
        });
        offered.collect()
    }

    /// Each can be had once.
    pub(crate) fn take(&mut self, window: usize, number: u64) -> Option<Given> {
        self.given.remove(&(window, number))
    }

    pub(crate) fn has_gone(&mut self, window: usize) {
        self.given.retain(|(of, _), _| *of != window);
    }
}

impl Given {
    /// The way to it from the graph's folder, when it stands there whole; else why it doesn't.
    /// `is_over`: nobody wants it any more.
    pub(crate) fn add_to(
        self,
        graph: &Running,
        folder: &Path,
        pattern: &str,
        language: InLanguage,
        is_over: Arc<AtomicBool>,
    ) -> std::result::Result<String, String> {
        let (name, content): (String, Box<dyn Read + Send>) = match self {
            Given::File(path) => {
                if path.is_dir() {
                    return Err(words::adding_is_folder(language));
                }
                if let Some(there) = is_there(graph, folder, &path) {
                    return Ok(there);
                }
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                (name, store::outside::file(&path).map_err(|e| e.to_string())?)
            }
            Given::Bytes { name, bytes } => (name, Box::new(Cursor::new(bytes))),
        };
        graph.add(&name, pattern, Box::new(Copied { content, is_over })).recv().unwrap_or_else(|_| Err(String::new()))
    }
}

/// A file that lies beside the notes already, as a picture copied from them does, is linked and not doubled. If it was removed
/// after it was copied, the link has it back.
fn is_there(graph: &Running, folder: &Path, path: &Path) -> Option<String> {
    let there =
        path.canonicalize().ok().or_else(|| Some(path.parent()?.canonicalize().ok()?.join(path.file_name()?)))?;
    let within = there.strip_prefix(folder.join("assets").canonicalize().ok()?).ok()?;
    let parts: Option<Vec<&str>> = within.iter().map(|part| part.to_str()).collect();
    let file = format!("assets/{}", parts?.join("/"));
    let lies = store::outside::file_in(folder, &file)?;
    (lies.exists() || graph.has_gone(&file)).then_some(file)
}

/// What stands in a file that is copied.
pub fn content(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    store::outside::file(path).and_then(|mut file| file.read_to_end(&mut bytes)).ok()?;
    Some(bytes)
}

/// What the app itself reads, until nobody wants it any more.
struct Copied {
    content: Box<dyn Read + Send>,
    is_over: Arc<AtomicBool>,
}

impl Read for Copied {
    fn read(&mut self, into: &mut [u8]) -> Result<usize> {
        if self.is_over.load(Relaxed) { Err(Error::from(ErrorKind::UnexpectedEof)) } else { self.content.read(into) }
    }
}

#[derive(Default)]
pub(crate) struct Bringing(Mutex<Files>, Mutex<HashMap<(usize, u64), Arc<AtomicBool>>>);

impl Bringing {
    fn all(&self) -> MutexGuard<'_, Files> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns when the piece was taken; after the last with the way to the file from the graph's folder.
    pub(crate) fn piece(
        &self,
        graph: &Running,
        window: usize,
        piece: Piece,
        pattern: &str,
    ) -> std::result::Result<Option<String>, String> {
        let key = (window, piece.number);
        if let Some(name) = piece.name {
            let (give, pieces) = sync_channel(1);
            let added = graph.add(&name, pattern, Box::new(Coming { pieces, piece: vec![], at: 0, is_whole: false }));
            self.all().insert(key, (give, added));
        }
        let Some(give) = self.all().get(&key).map(|(give, _)| give.clone()) else { return Err(String::new()) };
        // It fails if the store has given up; then `added` says why.
        let is_taken = give.send(Some(piece.bytes)).is_ok();
        if is_taken && !piece.is_last {
            return Ok(None);
        }
        let _ = give.send(None);
        // not there: the window has gone meanwhile
        let Some((_, added)) = self.all().remove(&key) else { return Err(String::new()) };
        added.recv().unwrap_or_else(|_| Err(String::new())).map(Some)
    }

    /// The window can't go on with this one, or he has called it off: also if the app has not begun to copy it.
    pub(crate) fn no_more(&self, window: usize, number: u64) {
        self.all().remove(&(window, number));
        self.is_over(window, number).store(true, Relaxed);
    }

    fn copied(&self) -> MutexGuard<'_, HashMap<(usize, u64), Arc<AtomicBool>>> {
        self.1.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// For what the app copies.
    pub(crate) fn is_over(&self, window: usize, number: u64) -> Arc<AtomicBool> {
        self.copied().entry((window, number)).or_default().clone()
    }
    pub(crate) fn is_copied(&self, window: usize, number: u64) {
        self.copied().remove(&(window, number));
    }

    /// The files of this window that the app copies by itself, wanted still. `None`: the window brings some itself.
    pub(crate) fn go_on_without(&self, window: usize) -> Option<Vec<u64>> {
        let copied = self
            .copied()
            .iter()
            .filter(|((of, _), is_over)| *of == window && !is_over.load(Relaxed))
            .map(|((_, n), _)| *n)
            .collect();
        (!self.all().keys().any(|(of, _)| *of == window)).then_some(copied)
    }

    /// What it has not brought to the end is given up.
    pub(crate) fn has_gone(&self, window: usize) {
        self.all().retain(|(of, _), _| *of != window);
        self.copied().retain(|(of, _), is_over| {
            *of != window || {
                is_over.store(true, Relaxed);
                false
            }
        });
    }
}

/// A file as the store reads it.
struct Coming {
    pieces: Receiver<Next>,
    piece: Vec<u8>,
    at: usize,
    is_whole: bool,
}

impl Read for Coming {
    fn read(&mut self, into: &mut [u8]) -> Result<usize> {
        while self.at == self.piece.len() && !self.is_whole {
            match self.pieces.recv_timeout(A_WHILE) {
                Ok(Some(piece)) => (self.piece, self.at) = (piece, 0),
                Ok(None) => self.is_whole = true,
                Err(RecvTimeoutError::Timeout) => return Err(ErrorKind::Interrupted.into()),
                Err(RecvTimeoutError::Disconnected) => return Err(Error::from(ErrorKind::UnexpectedEof)),
            }
        }
        let read = (&self.piece[self.at..]).read(into)?;
        self.at += read;
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_had_once_and_only_by_its_window() {
        let mut offers = Offers::default();
        let picture = || Given::Bytes { name: "image.png".into(), bytes: vec![1] };
        let one = offers.offer(1, vec![Given::File("/there/a plan.pdf".into()), picture()]);
        let two = offers.offer(2, vec![picture()]);
        assert_eq!(one.iter().map(|o| &*o.name).collect::<Vec<_>>(), ["a plan.pdf", "image.png"]);
        assert!(offers.take(2, one[0].number).is_none());
        assert!(matches!(offers.take(1, one[0].number), Some(Given::File(_))));
        assert!(offers.take(1, one[0].number).is_none());
        offers.has_gone(1);
        assert!(offers.take(1, one[1].number).is_none());
        assert!(offers.take(2, two[0].number).is_some());
    }
}

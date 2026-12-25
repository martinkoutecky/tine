//! Texts the user typed that no page holds: put here to be offered, and gone
//! once the user placed them or threw them away. It has a lock of its own, so
//! it answers while the page host's disk step is stuck.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::{fs, io};

use serde::{Deserialize, Serialize};
use tine_files::directory_durability as durability;

/// One kept text. It belongs to one stretch of typing, named by `id`: only
/// text typed on from it replaces it, so two texts typed in one place are two.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptText {
    pub id: String,
    /// The page (its file's path in the graph) it was typed on: a label.
    pub page: String,
    pub text: Vec<u8>,
}

/// The kept texts, and the names of the files that could not be read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeptList {
    pub texts: Vec<KeptText>,
    pub unreadable: Vec<String>,
}

/// A kept text as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct KeptEntry {
    pub(super) id: String,
    pub(super) page: String,
    pub(super) text: String,
}

/// The answer of `page_kept`, and the part of one the user throws away.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct KeptTexts {
    pub(super) texts: Vec<KeptEntry>,
    /// Files of kept texts that could not be read.
    pub(super) unreadable: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Body {
    page: String,
    text: Vec<u8>,
}

#[derive(Clone)]
pub struct Kept {
    dir: PathBuf,
}

/// Between threads of this process: a file lock may not tell them apart.
static TURN: Mutex<()> = Mutex::new(());

const NAME: &str = ".kept";
/// `<app data>/kept/<graph id>/`.
const FOLDER: &str = "kept";
/// Held by whoever changes an entry, also another Tine process.
const LOCK: &str = "lock";

impl Kept {
    /// The kept texts beside the draft directory `<app data>/drafts-v2/<graph>`.
    pub(super) fn beside(drafts: &Path) -> Self {
        let graph = drafts.file_name().unwrap_or_default();
        let app = (drafts.parent().and_then(Path::parent)).unwrap_or(drafts);
        Self {
            dir: app.join(FOLDER).join(graph),
        }
    }

    /// The name of a new stretch of typing.
    pub fn stretch() -> String {
        uuid::Uuid::new_v4().simple().to_string()
    }

    /// Keep `text` as the newest of stretch `id`. Durable once it returns.
    pub fn put(&self, id: &str, page: &str, text: &[u8]) -> io::Result<()> {
        self.store(&[(id.into(), page.into(), text)])
    }

    /// Keep each `(page, text)` that is not kept already, a stretch of its
    /// own. One look at the folder and one sync of it, however many; also
    /// when all are there: the Tine that wrote them may have died before its
    /// sync.
    pub(super) fn put_all(&self, mut texts: Vec<(String, &[u8])>) -> io::Result<()> {
        let there: BTreeSet<_> = (self.list().texts.into_iter())
            .map(|kept| (kept.page, kept.text))
            .collect();
        texts.retain(|(page, text)| !there.contains(&(page.clone(), text.to_vec())));
        let new = |(page, text)| (Self::stretch(), page, text);
        self.store(&texts.into_iter().map(new).collect::<Vec<_>>())
    }

    fn store(&self, texts: &[(String, String, &[u8])]) -> io::Result<()> {
        durability::create_dir_all_with_sync(&self.dir, durability::sync_private_directory)?;
        self.alone(|| {
            for (id, page, text) in texts {
                let body = super::drafts::seal_kept(&Body {
                    page: page.clone(),
                    text: text.to_vec(),
                });
                super::production::temp(&self.entry(id)?, &body)?.publish(false)?;
            }
            // A folder that is there may have been made by a Tine that died
            // before it synced the one above.
            for dir in self.dir.ancestors().take(3) {
                durability::sync_private_directory(dir)?;
            }
            Ok(())
        })
    }

    pub fn list(&self) -> KeptList {
        let mut list = KeptList::default();
        let Ok(entries) = entries(&self.dir) else {
            list.unreadable.push(self.dir.display().to_string());
            return list;
        };
        for entry in entries.into_iter().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(id) = name.strip_suffix(NAME) else {
                continue;
            };
            match read(&entry.path()) {
                Ok(Body { page, text }) => list.texts.push(KeptText {
                    id: id.into(),
                    page,
                    text,
                }),
                // Thrown away meanwhile.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(_) => list.unreadable.push(entry.path().display().to_string()),
            }
        }
        list.texts
            .sort_by(|a, b| (&a.page, &a.id).cmp(&(&b.page, &b.id)));
        list
    }

    /// Remove entry `id`, which the user saw as `shown`. False, with nothing
    /// removed, when it holds another text by now.
    pub fn remove(&self, id: &str, shown: &str) -> io::Result<bool> {
        let path = self.entry(id)?;
        if !path.try_exists()? {
            return Ok(true);
        }
        self.alone(|| {
            match read(&path) {
                Ok(body) if String::from_utf8_lossy(&body.text) != shown => return Ok(false),
                Ok(_) => fs::remove_file(&path)?,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            durability::sync_private_directory(&self.dir)?;
            Ok(true)
        })
    }

    /// An id comes back from the window: only a name this store gave.
    fn entry(&self, id: &str) -> io::Result<PathBuf> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(self.dir.join(format!("{id}{NAME}")))
    }

    fn alone<T>(&self, change: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut open = fs::OpenOptions::new();
        let file = (open.create(true).truncate(false).write(true)).open(self.dir.join(LOCK))?;
        match file.lock() {
            // A folder without file locks: this process's turn is all there is.
            Err(error) if error.kind() != io::ErrorKind::Unsupported => return Err(error),
            _ => {}
        }
        change()
    }
}

/// The graphs with kept texts under app data `data`, by graph id.
pub fn kept_graphs(data: &Path) -> io::Result<Vec<String>> {
    let mut graphs = vec![];
    for graph in entries(&data.join(FOLDER))? {
        let graph = graph?;
        let texts = entries(&graph.path())?;
        if (texts.into_iter()).any(|entry| entry.map_or(true, |entry| is_text(&entry))) {
            graphs.push(graph.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(graphs)
}

/// The kept texts follow their graph from id `old` to `new`, beside what is
/// there: no two texts share a name. A text that could not go stays.
pub fn move_kept(data: &Path, old: &str, new: &str) -> io::Result<()> {
    let (old, new) = (data.join(FOLDER).join(old), data.join(FOLDER).join(new));
    let texts = entries(&old)?.into_iter().collect::<io::Result<Vec<_>>>()?;
    let texts: Vec<_> = texts.into_iter().filter(is_text).collect();
    if texts.is_empty() {
        return Ok(());
    }
    durability::create_dir_all_with_sync(&new, durability::sync_private_directory)?;
    for text in texts {
        tine_files::no_replace::move_file_noreplace(&text.path(), &new.join(text.file_name()))?;
    }
    durability::sync_private_directory(&new)
}

fn is_text(entry: &fs::DirEntry) -> bool {
    entry.file_name().to_string_lossy().ends_with(NAME)
}

fn entries(dir: &Path) -> io::Result<Vec<io::Result<fs::DirEntry>>> {
    match fs::read_dir(dir) {
        Ok(entries) => Ok(entries.collect()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(vec![]),
        Err(error) => Err(error),
    }
}

fn read(path: &Path) -> io::Result<Body> {
    let damaged = |()| io::Error::from(io::ErrorKind::InvalidData);
    super::drafts::open_kept(&fs::read(path)?).map_err(damaged)
}

//! Reading what is no note, in parts: pictures, sound, PDF (M9); or whole: the looks. It asks neither the desk nor a lane, and leaves nothing.
use crate::add::{FOLDER, approved_one};
use crate::graph::Graph;
use crate::inventory::{self, Inventory};
use crate::{FilePath, Held};
use calls::{Kind, Make, Open, System};
use std::io::{ErrorKind, Result};
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

/// Never through a link that leads outside, nor one that the file itself is (M2).
const READ: Open = Open { write: false, make: Make::No, empty: false, follow: false };
/// More than anybody shows at a time; a file may be larger than the memory.
const MOST: u64 = 64 << 20;

/// A part of a file, and what the whole was known by when it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub bytes: Vec<u8>,
    pub size: u64,
    pub time: SystemTime,
}

/// Reads on the thread that asks, so that nobody else waits for a slow drive. While it is held, so is the graph's folder,
/// but not its lock.
#[derive(Clone)]
pub struct Parts(Arc<dyn Reads>);

trait Reads: Send + Sync {
    fn part(&self, file: &FilePath, from: u64, length: u64, approved: Option<&Path>) -> Result<Part>;
    fn whole(&self, file: &FilePath) -> Result<Option<Held>>;
    fn inventory(&self, stop: &dyn Fn() -> bool) -> Option<Inventory>;
    fn is_there(&self) -> bool;
    fn ignores(&self, rules: &[&str]) -> Result<()>;
}

impl<S: System> Reads for Graph<S> {
    fn part(&self, file: &FilePath, from: u64, length: u64, approved: Option<&Path>) -> Result<Part> {
        let path: &Path = file.as_ref();
        match (part(&self.inside, path, from, length), path.strip_prefix(FOLDER), approved) {
            (Err(e), Ok(rest), Some(approved)) if e.kind() == ErrorKind::CrossesDevices => {
                // from the folder itself, so that nothing in it leads out of it either
                part(&approved_one(self, approved).map_err(|_| e)?, rest, from, length)
            }
            (part, ..) => part,
        }
    }

    fn whole(&self, file: &FilePath) -> Result<Option<Held>> {
        Ok(self.read(file.as_ref())?.map(|seen| seen.holds))
    }

    fn inventory(&self, stop: &dyn Fn() -> bool) -> Option<Inventory> {
        inventory::take(self, stop)
    }

    fn is_there(&self) -> bool {
        Graph::is_there(self).is_ok()
    }

    fn ignores(&self, rules: &[&str]) -> Result<()> {
        if !Reads::is_there(self) {
            return Err(ErrorKind::NotFound.into());
        }
        crate::git_files::ignores(&self.place, rules)
    }
}

impl Parts {
    pub(crate) fn of<S: System>(graph: Arc<Graph<S>>) -> Parts {
        Parts(graph)
    }

    /// `None`: it was stopped.
    pub fn inventory(&self, stop: &dyn Fn() -> bool) -> Option<Inventory> {
        self.0.inventory(stop)
    }

    /// The folder that was opened still lies there.
    pub fn is_there(&self) -> bool {
        self.0.is_there()
    }

    /// Adds these lines to `.gitignore` at the graph's top.
    pub fn ignores(&self, rules: &[&str]) -> Result<()> {
        self.0.ignores(rules)
    }

    /// Less than was asked for where the file ends, and never more than 64 MB. `approved`: as for `Store::add`.
    pub fn read(&self, file: &FilePath, from: u64, length: u64, approved: Option<&Path>) -> Result<Part> {
        self.0.part(file, from, length, approved)
    }

    /// For a small file of which it matters why nothing came. `Ok(None)`: it changed while it was read, and will be heard of
    /// again. `Ok(Some(None))`: there is none; a link that leads nowhere is an error.
    pub fn whole(&self, file: &FilePath) -> Result<Option<Held>> {
        self.0.whole(file)
    }
}

fn part<S: System>(files: &S, path: &Path, from: u64, length: u64) -> Result<Part> {
    let file = files.open(path, READ)?;
    let stat = files.stat_file(&file)?;
    if stat.kind != Kind::File {
        return Err(ErrorKind::IsADirectory.into());
    }
    let mut bytes = vec![0; stat.len.saturating_sub(from).min(length).min(MOST) as usize];
    let mut there = 0;
    while there < bytes.len() {
        match files.read(&file, from + there as u64, &mut bytes[there..])? {
            0 => break,
            n => there += n,
        }
    }
    bytes.truncate(there);
    Ok(Part { bytes, size: stat.len, time: stat.modified })
}

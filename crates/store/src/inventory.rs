//! Which files the graph holds, and a print of each: read twice, as others may write meanwhile.
use crate::eyes::{self, There};
use crate::graph::{Graph, READ};
use crate::text::{Print, Printer};
use crate::{FilePath, backup};
use calls::{Kind, Stat, System};
use std::io::{ErrorKind, Result};
use std::path::Path;

/// Enough that a film is read at the drive's speed.
const AT_A_TIME: usize = 128 << 10;

pub struct Inventory {
    /// Both readings found the same, and nothing that could not be read.
    pub stable: bool,
    /// In the order of their paths.
    pub files: Vec<(String, String)>,
}

impl Inventory {
    /// Could an inventory on any system name this path?
    pub fn includes(path: &str) -> bool {
        let is_portable = !path.contains('\\') && path.as_bytes().get(1) != Some(&b':');
        is_portable && !eyes::is_left_out(path) && !backup::is_export(path) && FilePath::new(path).is_some()
    }
}

/// `None`: it was stopped.
pub(crate) fn take<S: System>(graph: &Graph<S>, stop: &dyn Fn() -> bool) -> Option<Inventory> {
    let (files, is_whole) = read(graph, stop)?;
    let stable = is_whole && read(graph, stop)? == (files.clone(), true);
    let files = files.into_iter().map(|(path, _, Print(print))| (path, format!("{print:032x}"))).collect();
    Some(Inventory { stable, files })
}

/// All that can be read, and whether that is all.
#[allow(clippy::type_complexity)] // it goes no further
fn read<S: System>(graph: &Graph<S>, stop: &dyn Fn() -> bool) -> Option<(Vec<(String, Stat, Print)>, bool)> {
    let Ok(There::Folder { files, closed, has_more }) = eyes::explore(graph, "") else { return Some((vec![], false)) };
    let (mut all, mut is_whole) = (vec![], closed.is_empty() && !has_more);
    let mut buffer = vec![0; AT_A_TIME];
    for path in files.iter().map(FilePath::as_str).filter(|path| !backup::is_export(path)) {
        match print_of(&graph.inside, Path::new(path), &mut buffer, stop) {
            _ if stop() => return None,
            Ok((stat, print)) if Inventory::includes(path) => all.push((path.to_owned(), stat, print)),
            _ => is_whole = false,
        }
    }
    Some((all, is_whole && graph.is_there().is_ok()))
}

/// In parts, as a film may be larger than the memory.
fn print_of<S: System>(files: &S, path: &Path, buffer: &mut [u8], stop: &dyn Fn() -> bool) -> Result<(Stat, Print)> {
    let file = files.open(path, READ)?;
    let before = files.stat_file(&file)?;
    if before.kind != Kind::File {
        return Err(ErrorKind::InvalidData.into());
    }
    let (mut printer, mut at) = (Printer::new(), 0);
    loop {
        match files.read(&file, at, buffer)? {
            0 => break,
            _ if stop() => return Err(ErrorKind::Interrupted.into()),
            n => {
                printer.update(&buffer[..n]);
                at += n as u64;
            }
        }
    }
    if at != before.len || files.stat_file(&file)? != before {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok((before, Print(printer.digest128())))
}

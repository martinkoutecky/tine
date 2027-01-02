//! A picture or another file that the user puts into his notes. First the file stands whole under a free name, then the
//! caller writes the link: a crash between leaves a file that nobody uses, never a dead link (12, C9).

use crate::graph::{Graph, flush_folder, rename_if_free};
use crate::log::is_missing;
use crate::{Added, FilePath, Hindrance, Number, TEMPS, Why};
use calls::{Kind, Make, Open, Rename, Stat, System, read_all, write_all};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Error, ErrorKind, Read};
use std::path::{Path, PathBuf};

pub(crate) const FOLDER: &str = "assets";
const PIECE: usize = 1 << 16;
/// Bytes in a name, on nearly every drive.
const LONGEST: usize = 255;
/// Endings of two parts that belong together; a drawing is known by them (chapter 03).
const DOUBLE: [&str; 3] = ["drawio", "excalidraw", "tar"];

/// Where the files lie, and where one is written before it gets its name: always on the same drive.
pub(crate) struct Place<S> {
    /// The folder's, in the graph; empty for the graph's own.
    name: String,
    files: S,
    folder: PathBuf,
    part: PathBuf,
}

/// What stood in a file, and its copy in the trash.
pub(crate) struct Copied<'a, S> {
    pub(crate) text: &'a [u8],
    pub(crate) trash: &'a Place<S>,
    pub(crate) name: String,
}

fn another_writes() -> Why {
    Why { kind: Hindrance::Failed, detail: "another program is writing it".into() }
}

fn read_whole(files: &impl System, path: &Path) -> std::io::Result<Vec<u8>> {
    read_all(files, &files.open(path, Open { write: false, make: Make::No, empty: false, follow: false })?)
}

/// `approved`: the user has agreed that `assets` is a link to this folder outside the graph. `may_go_on` is asked before
/// each piece, and before the file gets its name.
pub(crate) fn add<S: System>(
    graph: &Graph<S>,
    number: Number,
    name: &str,
    content: &mut dyn Read,
    approved: Option<&Path>,
    may_go_on: &dyn Fn() -> Result<(), Why>,
) -> Result<Added, Why> {
    may_go_on()?;
    let place = Place::find(graph, number, FOLDER, approved)?;
    let name = plain(name);
    let path = place.path(&name)?;
    let there = place.fill(content, may_go_on).and_then(|()| place.has_it(&name, may_go_on));
    let added = match there {
        Ok(None) => place.give_name(&name, may_go_on).map(|name| (name, true)),
        Ok(Some(name)) => Ok((name, false)),
        Err(why) => Err(why),
    };
    if !matches!(added, Ok((_, true))) {
        drop(place.files.remove(&place.part)); // else the next start does it (M6), or the next file added there
    }
    let (last, is_new) = added?;
    Ok(Added { path: if last == name { path } else { place.path(&last)? }, is_new })
}

impl<S: System> Place<S> {
    pub(crate) fn find(graph: &Graph<S>, number: Number, name: &str, approved: Option<&Path>) -> Result<Place<S>, Why> {
        let (folder, part) = (Path::new(name), graph.part(number));
        graph.make_folder_of(&folder.join("any"))?;
        graph.make_folder_of(&part)?;
        let place = match graph.inside.inside(folder) {
            Err(e) if e.kind() == ErrorKind::CrossesDevices => approved_one(graph, approved.ok_or(e)?)?,
            there => {
                let there = there?;
                let drive_of = |files: &S| files.stat(Path::new("")).map(|stat| stat.device);
                if drive_of(&there)? == drive_of(&graph.inside.inside(Path::new(TEMPS))?)? {
                    return Ok(Place { name: name.into(), files: graph.inside.clone(), folder: folder.into(), part });
                }
                there
            }
        };
        // Another drive: there the file is written beside its later name. Nobody else clears away what a crash has left.
        for listed in place.list(Path::new(""))? {
            if listed.name.starts_with(&graph.part_elsewhere(None)) {
                drop(place.remove(listed.name.as_ref()));
            }
        }
        let part = graph.part_elsewhere(Some(number)).into();
        Ok(Place { name: name.into(), files: place, folder: PathBuf::new(), part })
    }

    /// The file gets this name, or one like it.
    pub(crate) fn take(
        &self,
        name: &str,
        content: &mut dyn Read,
        may_go_on: &dyn Fn() -> Result<(), Why>,
    ) -> Result<FilePath, Why> {
        self.path(name)?;
        self.path(&self.take_there(name, content, may_go_on)?)
    }

    fn path(&self, name: &str) -> Result<FilePath, Why> {
        FilePath::new(format!("{}/{name}", self.name).trim_start_matches('/'))
            .ok_or(Why::from(Error::from(ErrorKind::InvalidFilename)))
    }

    /// The file of this name, or of one like it, that holds the very same bytes as the new one: it is not to lie there twice.
    fn has_it(&self, name: &str, may_go_on: &dyn Fn() -> Result<(), Why>) -> Result<Option<String>, Why> {
        let new = self.files.stat(&self.part)?.len;
        let listed = self.files.list(&self.folder)?;
        let there: BTreeMap<String, &str> = listed.iter().map(|l| (l.name.to_lowercase(), l.name.as_str())).collect();
        let like_it = (1..).map_while(|n| there.get(&numbered(name, n).to_lowercase()));
        for name in like_it {
            let path = self.folder.join(name);
            let is_like = self.files.stat(&path).is_ok_and(|stat| stat.kind == Kind::File && stat.len == new);
            // one that can't be read is another one
            if is_like && self.is_same(&path, may_go_on)? {
                flush_folder(&self.files, &self.folder)?;
                return Ok(Some((*name).to_owned()));
            }
        }
        Ok(None)
    }

    fn is_same(&self, there: &Path, may_go_on: &dyn Fn() -> Result<(), Why>) -> Result<bool, Why> {
        let new = self.files.open(&self.part, Open::default())?;
        let Ok(there) = self.files.open(there, Open::default()) else { return Ok(false) };
        let (mut one, mut other, mut at) = (vec![0; PIECE], vec![0; PIECE], 0);
        loop {
            may_go_on()?;
            let n = self.files.read(&new, at, &mut one)?;
            let is_so = match n {
                0 => self.files.read(&there, at, &mut other[..1]).is_ok_and(|more| more == 0),
                _ => fills(&self.files, &there, at, &mut other[..n]) && one[..n] == other[..n],
            };
            if !is_so || n == 0 {
                return Ok(is_so);
            }
            at += n as u64;
        }
    }

    /// The same for a folder of Tine's own, the trash. The answer is the name.
    pub(crate) fn take_there(
        &self,
        name: &str,
        content: &mut dyn Read,
        may_go_on: &dyn Fn() -> Result<(), Why>,
    ) -> Result<String, Why> {
        let taken = self.fill(content, may_go_on).and_then(|()| self.give_name(name, may_go_on));
        if taken.is_err() {
            drop(self.files.remove(&self.part)); // else the next start does it (M6), or the next file added there
        }
        taken
    }

    /// The file of this name goes to that place, under this name or one like it, which is the answer. By a move, or if that
    /// place is on another drive, by a copy; one that is written meanwhile stays. `None`: there is none.
    /// `is_torn`: a loss of power may take both names of a file that is being moved.
    pub(crate) fn give(
        &self,
        last: &str,
        to: &Self,
        name: &str,
        is_torn: bool,
        may_go_on: &dyn Fn() -> Result<(), Why>,
    ) -> Result<Option<String>, Why> {
        let from = self.folder.join(last);
        match self.files.stat(&from) {
            Ok(stat) if stat.kind == Kind::File => {}
            Ok(_) => return Err(Error::from(ErrorKind::InvalidInput).into()),
            Err(e) if is_missing(&e) => return Ok(None),
            Err(e) => return Err(e.into()),
        }
        if self.is_in_graph() && to.is_in_graph() {
            // straight there: in no moment does it lie where a start clears away
            let given =
                if is_torn { self.give_over(&from, to, name, may_go_on)? } else { to.name_it(&from, name, may_go_on)? };
            flush_folder(&self.files, &self.folder)?;
            return Ok(Some(given));
        }
        let file = self.files.open(&from, Open::default())?;
        let before = self.files.stat_file(&file)?;
        let given = to.take_there(name, &mut Reader { files: &self.files, file, at: 0 }, may_go_on)?;
        let is_same = |now: Stat| (now.number, now.len, now.modified) == (before.number, before.len, before.modified);
        if !self.files.stat(&from).is_ok_and(is_same) {
            drop(to.files.remove(&to.folder.join(&given)));
            return Err(another_writes());
        }
        self.files.remove(&from)?;
        flush_folder(&self.files, &self.folder)?;
        Ok(Some(given))
    }

    /// A copy first, and the file itself over it: with the power its old name may go and the new one not be there yet, and
    /// then the copy is.
    fn give_over(
        &self,
        from: &Path,
        to: &Self,
        name: &str,
        may_go_on: &dyn Fn() -> Result<(), Why>,
    ) -> Result<String, Why> {
        let file = self.files.open(from, Open::default())?;
        let given = to.take_there(name, &mut Reader { files: &self.files, file, at: 0 }, may_go_on)?;
        let copy = to.folder.join(&given);
        if let Err(e) = self.files.rename(from, &copy, Rename::Over) {
            // the answer alone may have been lost: then this is the file itself
            if self.files.stat(from).is_ok() {
                drop(self.files.remove(&copy));
            }
            return Err(e.into());
        }
        flush_folder(&to.files, &to.folder)?;
        Ok(given)
    }

    /// On the drive of the notes, not beside them on another one.
    fn is_in_graph(&self) -> bool {
        !self.folder.as_os_str().is_empty()
    }

    /// The file has exactly this name. If something else than `seen` stands there by now, nothing is done.
    pub(crate) fn put_over(
        &self,
        graph: &Graph<S>,
        number: Number,
        name: &str,
        content: &[u8],
        seen: Option<Copied<S>>,
        may_go_on: &dyn Fn() -> Result<(), Why>,
    ) -> Result<(), Why> {
        let path = self.folder.join(name);
        let put = self.fill(&mut &*content, may_go_on).and_then(|()| {
            let there = graph.read(&path)?.ok_or_else(another_writes)?.holds;
            if there.as_deref() != seen.as_ref().map(|s| s.text) {
                return Err(another_writes());
            }
            match &seen {
                None => rename_if_free(&self.files, &self.part, &path)?,
                Some(seen) if graph.ways()?.swap => return self.swap(&path, content, seen, &graph.temp(number)),
                Some(_) => self.files.rename(&self.part, &path, Rename::Over)?, // a gap remains, as in M1
            }
            Ok(())
        });
        if put.is_err() {
            drop(self.files.remove(&self.part));
        }
        put?;
        Ok(flush_folder(&self.files, &self.folder)?)
    }

    /// What comes out goes to the trash itself: whoever has it open may be writing still. It may be a text that nobody has
    /// seen, so it comes out as `aside`, a name with a number: a start throws away what is only a part, and keeps this (M6).
    fn swap(&self, path: &Path, content: &[u8], seen: &Copied<S>, aside: &Path) -> Result<(), Why> {
        if !self.part.starts_with(TEMPS) {
            return Err(Error::from(ErrorKind::CrossesDevices).into()); // it could not go on to the trash from there
        }
        rename_if_free(&self.files, &self.part, aside)?;
        let (trash, name) = (seen.trash, &seen.name);
        let swapped = self.files.rename(aside, path, Rename::Swap);
        let has_swapped = swapped.is_ok();
        let kept = swapped.and_then(|()| read_whole(&self.files, aside)).map_err(Why::from).and_then(|out| {
            if out == seen.text {
                return Ok(self.files.rename(aside, &trash.folder.join(name), Rename::Over)?);
            }
            trash.name_it(aside, name, &|| Ok(())).map(drop)
        });
        if kept.is_err() {
            let back = || self.files.rename(aside, path, Rename::Swap).is_ok();
            let left = || read_whole(&self.files, aside);
            if has_swapped && back() && left().is_ok_and(|out| out != content) {
                back(); // he has written since: that stays where it was
            }
            // An answer may have been lost: only what is known goes, the rest waits for the next start.
            if left().is_ok_and(|left| left == content || left == seen.text) {
                drop(self.files.remove(aside));
            }
        }
        kept
    }

    fn fill(&self, content: &mut dyn Read, may_go_on: &dyn Fn() -> Result<(), Why>) -> Result<(), Why> {
        let file = self.files.open(&self.part, Open { write: true, make: Make::New, empty: false, follow: false })?;
        let (mut piece, mut at) = (vec![0; PIECE], 0);
        loop {
            may_go_on()?;
            match content.read(&mut piece) {
                Ok(0) => break,
                Ok(n) => {
                    write_all(&self.files, &file, at, &piece[..n])?;
                    at += n as u64;
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(self.files.flush(&file)?)
    }

    fn give_name(&self, name: &str, may_go_on: &dyn Fn() -> Result<(), Why>) -> Result<String, Why> {
        self.name_it(&self.part, name, may_go_on)
    }

    fn name_it(&self, from: &Path, name: &str, may_go_on: &dyn Fn() -> Result<(), Why>) -> Result<String, Why> {
        // Two names that differ in capitals only are one file on the user's other devices.
        let listed = self.files.list(&self.folder)?;
        let taken: BTreeSet<String> = listed.iter().map(|l| l.name.to_lowercase()).collect();
        let free = (1..).map(|n| numbered(name, n)).filter(|name| !taken.contains(&name.to_lowercase()));
        // More than a few are taken only if somebody else puts files there at this moment.
        for name in free.take(100) {
            may_go_on()?;
            match rename_if_free(&self.files, from, &self.folder.join(&name)) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
                Ok(()) => {
                    flush_folder(&self.files, &self.folder)?;
                    return Ok(name);
                }
            }
        }
        Err(Error::from(ErrorKind::AlreadyExists).into())
    }
}

/// Reads until this is full. `false`: there isn't as much, or it can't be read.
fn fills<S: System>(files: &S, file: &S::File, at: u64, into: &mut [u8]) -> bool {
    let mut has = 0;
    while has < into.len() {
        match files.read(file, at + has as u64, &mut into[has..]) {
            Ok(n) if n > 0 => has += n,
            _ => return false,
        }
    }
    true
}

/// The text of a file, piece by piece.
pub(crate) struct Reader<'a, S: System> {
    pub(crate) files: &'a S,
    pub(crate) file: S::File,
    pub(crate) at: u64,
}

impl<S: System> Read for Reader<'_, S> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        let n = self.files.read(&self.file, self.at, into)?;
        self.at += n as u64;
        Ok(n)
    }
}

/// The folder outside, held open: only that one is written to, wherever the link leads afterwards.
pub(crate) fn approved_one<S: System>(graph: &Graph<S>, approved: &Path) -> Result<S, Why> {
    let held = graph.outside.inside(approved)?;
    let now = graph.outside.inside(&graph.place.join(FOLDER))?;
    let [held_is, now_is] = [&held, &now].map(|files| files.stat(Path::new("")).map(|s| (s.device, s.number)));
    if held_is? == now_is? {
        return Ok(held);
    }
    let detail = format!("the link leads elsewhere now, not to {}", approved.display());
    Err(Why { kind: Hindrance::LeadsOut, detail })
}

/// A name that every system the user may have can bear.
fn plain(name: &str) -> String {
    let is_odd = |c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c);
    let name = name.trim().trim_end_matches(['.', ' ']).replace(is_odd, "_");
    match name.strip_prefix('.') {
        Some(rest) => format!("_{rest}"), // else it is hidden, and no part of the graph
        None if name.is_empty() => "file".into(),
        None => name,
    }
}

/// The name, for `n` above one with a number before its ending; what makes it too long is cut off before that.
pub fn numbered(name: &str, n: usize) -> String {
    let (stem, ending) = in_two(name);
    let end = if n == 1 { ending.to_string() } else { format!("_{n}{ending}") };
    let mut len = stem.len().min(LONGEST.saturating_sub(end.len()));
    while !stem.is_char_boundary(len) {
        len -= 1;
    }
    format!("{}{end}", &stem[..len])
}

/// A name and its ending. The ending has its dot. What is longer than any ending is none.
pub fn in_two(name: &str) -> (&str, &str) {
    let dot = |name: &str| name.rfind('.').filter(|at| *at > 0 && name.len() - at <= 16);
    let Some(at) = dot(name) else { return (name, "") };
    let double = dot(&name[..at]).filter(|before| DOUBLE.contains(&&name[before + 1..at]));
    name.split_at(double.unwrap_or(at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_free_name_keeps_its_ending() {
        let cases = [
            ("photo.png", "photo_2.png"),
            ("plan.drawio.svg", "plan_2.drawio.svg"),
            ("notes.v2.pdf", "notes.v2_2.pdf"),
            ("README", "README_2"),
        ];
        for (name, second) in cases {
            assert_eq!((numbered(name, 1).as_str(), numbered(name, 2).as_str()), (name, second));
        }
        let long = numbered(&format!("{}.jpeg", "ž".repeat(200)), 12);
        assert!(long.len() <= LONGEST && long.ends_with("ž_12.jpeg"), "{long}");
    }

    #[test]
    fn a_name_is_one_on_every_system() {
        let cases =
            [("a/b: c?.png", "a_b_ c_.png"), (" x.png. ", "x.png"), ("..", "file"), (".env", "_env"), ("", "file")];
        for (name, wanted) in cases {
            assert_eq!(plain(name), wanted, "{name:?}");
        }
    }
}

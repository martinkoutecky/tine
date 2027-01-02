//! What stands in the log, line by line, and how it is written as bytes.
//!
//! Every text is written as the difference from the text that was last written for the same file in the same log; so
//! the first time a file appears, its whole old text stands there (D2).

use crate::text::{Print, Stretch, Was, difference, print_of};
use crate::{Answer, FilePath, Held, Number};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    /// The first line of every log: all that is owed when it begins, and all that is still looked at. Older logs say
    /// nothing about that any more (D2).
    Opening(Vec<OwedLine>, Vec<AsideLine>),
    /// D2, D4: one act, or the changes of some tenths of a second.
    Entry(EntryLine),
    /// Before a rename that leaves nothing behind from which one could see later that it was done (M1).
    Tried(Number),
    /// The file holds what this errand wanted; so all errands of the file up to it are done.
    Finished(FilePath, Number),
    /// These never happen (D10).
    Void(Vec<Number>),
    /// The file was saved without the log; what was owed for it is over, and what it holds now is the truth (D10).
    Loose(FilePath, Number),
    /// For the history alone: this text has stood in a file, or was to. In a log, one that no entry has, as the log took
    /// nothing then (D10); the history consists of nothing else.
    Stood(StoodLine),
    /// For the history alone: `Entry::moved`, behind its entry.
    /// The last: also what was there under other spellings of the first (`Files::moves_alone`).
    Moved(FilePath, FilePath, bool),
}

impl Line {
    /// All errands it speaks of.
    pub(crate) fn numbers(&self) -> impl Iterator<Item = Number> {
        let all: Vec<Number> = match self {
            Line::Opening(owed, asides) => {
                owed.iter().map(|o| o.number).chain(asides.iter().map(|a| a.number)).collect()
            }
            Line::Entry(entry) => entry.errands.iter().map(|e| e.number).collect(),
            Line::Tried(n) | Line::Finished(_, n) | Line::Loose(_, n) => vec![*n],
            Line::Void(numbers) => numbers.clone(),
            Line::Stood(_) | Line::Moved(..) => vec![],
        };
        all.into_iter()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OwedLine {
    pub(crate) number: Number,
    /// The first number of its entry: errands with the same one are carried out in their order (D4).
    pub(crate) act: Number,
    pub(crate) path: FilePath,
    pub(crate) from: Held,
    pub(crate) to: Held,
    pub(crate) note: Arc<[u8]>,
    pub(crate) tried: bool,
    /// Milliseconds since 1970: since when the file lacks something.
    pub(crate) since: u64,
}

/// What an errand has swapped out, or moved to the trash, and some program may still write into (D3).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AsideLine {
    pub(crate) number: Number,
    pub(crate) path: FilePath,
    pub(crate) in_trash: bool,
    /// All that it held and that is no news.
    pub(crate) known: Vec<Was>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EntryLine {
    /// Milliseconds since 1970.
    pub(crate) at: u64,
    pub(crate) note: Arc<[u8]>,
    pub(crate) answers: Vec<Answer>,
    pub(crate) seen: Vec<SeenLine>,
    pub(crate) errands: Vec<ErrandLine>,
    /// `Entry::apart`.
    pub(crate) apart: usize,
}

impl EntryLine {
    /// The errands that are one act over several files.
    pub(crate) fn act(&self) -> &[ErrandLine] {
        &self.errands[..crate::words::act_of(self.errands.len(), self.apart)]
    }
}

/// A foreign version that this entry takes in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SeenLine {
    pub(crate) path: FilePath,
    pub(crate) holds: Held,
    /// It came out when this errand was carried out; else it stood in the file.
    pub(crate) out_by: Option<Number>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ErrandLine {
    pub(crate) number: Number,
    pub(crate) path: FilePath,
    pub(crate) from: Held,
    pub(crate) to: Held,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StoodLine {
    /// Milliseconds since 1970.
    pub(crate) at: u64,
    pub(crate) path: FilePath,
    /// It is known that Tine wrote it.
    pub(crate) ours: bool,
    pub(crate) holds: Held,
}

/// The last text of each file in one log.
pub(crate) type Said = BTreeMap<FilePath, Arc<[u8]>>;

// ---- Writing

pub(crate) struct Writer<'a> {
    pub(crate) bytes: Vec<u8>,
    said: &'a Said,
    /// Said in lines that do not stand in the log yet.
    new: &'a mut Said,
}

impl<'a> Writer<'a> {
    pub(crate) fn new(said: &'a Said, new: &'a mut Said) -> Writer<'a> {
        Writer { bytes: Vec::new(), said, new }
    }

    fn u8(&mut self, n: u8) {
        self.bytes.push(n);
    }
    fn u32(&mut self, n: u32) {
        self.bytes.extend(n.to_le_bytes());
    }
    fn u64(&mut self, n: u64) {
        self.bytes.extend(n.to_le_bytes());
    }
    fn number(&mut self, n: Number) {
        self.u32(n.log);
        self.u32(n.count);
    }
    fn many(&mut self, bytes: &[u8]) {
        self.u64(bytes.len() as u64);
        self.bytes.extend(bytes);
    }
    fn path(&mut self, path: &FilePath) {
        self.many(path.as_str().as_bytes());
    }
    fn all<T>(&mut self, items: &[T], mut write: impl FnMut(&mut Self, &T)) {
        self.u32(items.len() as u32);
        items.iter().for_each(|item| write(self, item));
    }

    fn was(&mut self, was: &Was) {
        self.all(was.print.as_slice(), |w, print| w.bytes.extend(print.0.to_le_bytes()));
        self.u64(was.len);
        self.many(&was.last_line);
    }

    fn held(&mut self, path: &FilePath, held: &Held) {
        let Some(text) = held else {
            return self.u8(0);
        };
        match self.new.get(path).or_else(|| self.said.get(path)).cloned() {
            Some(last) => {
                let Stretch { at, cut, put } = difference(&last, text);
                self.u8(2);
                self.u64(at as u64);
                self.u64(cut as u64);
                self.many(&text[at..at + put]);
                self.bytes.extend(print_of(text).0.to_le_bytes());
            }
            None => {
                self.u8(1);
                self.many(text);
            }
        }
        self.new.insert(path.clone(), text.clone());
    }

    pub(crate) fn line(&mut self, line: &Line) {
        match line {
            Line::Opening(owed, asides) => {
                self.u8(1);
                self.all(owed, |w, o| {
                    w.number(o.number);
                    w.number(o.act);
                    w.path(&o.path);
                    w.held(&o.path, &o.from);
                    w.held(&o.path, &o.to);
                    w.many(&o.note);
                    w.u8(u8::from(o.tried));
                    w.u64(o.since);
                });
                self.all(asides, |w, a| {
                    w.number(a.number);
                    w.path(&a.path);
                    w.u8(u8::from(a.in_trash));
                    w.all(&a.known, Writer::was);
                });
            }
            Line::Entry(entry) => {
                self.u8(2);
                self.u64(entry.at);
                self.many(&entry.note);
                self.all(&entry.answers, |w, a| {
                    w.number(a.sender);
                    w.u64(a.number);
                    w.many(&a.bytes);
                });
                self.all(&entry.seen, |w, s| {
                    w.path(&s.path);
                    w.held(&s.path, &s.holds);
                    w.all(s.out_by.as_slice(), |w, n| w.number(*n));
                });
                self.all(&entry.errands, |w, e| {
                    w.number(e.number);
                    w.path(&e.path);
                    w.held(&e.path, &e.from);
                    w.held(&e.path, &e.to);
                });
                self.u32(entry.apart as u32);
            }
            Line::Tried(n) => {
                self.u8(3);
                self.number(*n);
            }
            Line::Finished(path, n) => {
                self.u8(4);
                self.path(path);
                self.number(*n);
            }
            Line::Void(numbers) => {
                self.u8(5);
                self.all(numbers, |w, n| w.number(*n));
            }
            Line::Loose(path, n) => {
                self.u8(6);
                self.path(path);
                self.number(*n);
            }
            Line::Stood(stood) => {
                self.u8(7);
                self.u64(stood.at);
                self.path(&stood.path);
                self.u8(u8::from(stood.ours));
                self.held(&stood.path, &stood.holds);
            }
            Line::Moved(from, to, is_alone) => {
                self.u8(if *is_alone { 8 } else { 9 });
                self.path(from);
                self.path(to);
            }
        }
    }
}

// ---- Reading. `None`: not what the writer above makes.

pub(crate) struct Reader<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) said: &'a mut Said,
}

impl Reader<'_> {
    fn some(&mut self, n: usize) -> Option<&[u8]> {
        let (these, rest) = self.bytes.split_at_checked(n)?;
        self.bytes = rest;
        Some(these)
    }
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.some(N)?.try_into().ok()
    }
    fn u8(&mut self) -> Option<u8> {
        self.array::<1>().map(|[n]| n)
    }
    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }
    fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_le_bytes)
    }
    fn number(&mut self) -> Option<Number> {
        Some(Number { log: self.u32()?, count: self.u32()? })
    }
    fn many(&mut self) -> Option<Arc<[u8]>> {
        let len = self.u64()?.try_into().ok()?;
        self.some(len).map(Arc::from)
    }
    fn path(&mut self) -> Option<FilePath> {
        FilePath::new(std::str::from_utf8(&self.many()?).ok()?)
    }
    fn all<T>(&mut self, mut read: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        (0..self.u32()?).map(|_| read(self)).collect()
    }

    fn was(&mut self) -> Option<Was> {
        let print = self.all(|r| r.array().map(|print| Print(u128::from_le_bytes(print))))?.pop();
        // Whether it had gaps is not written: if it had, its next change is waited for once, for nothing.
        Some(Was { print, len: self.u64()?, last_line: self.many()?[..].into(), has_gaps: false })
    }

    fn held(&mut self, path: &FilePath) -> Option<Held> {
        let text: Arc<[u8]> = match self.u8()? {
            0 => return Some(None),
            1 => self.many()?,
            2 => {
                let last = self.said.get(path)?.clone();
                let (at, cut) = (self.u64()? as usize, self.u64()? as usize);
                let put = self.many()?;
                let text = [last.get(..at)?, &put, last.get(at.checked_add(cut)?..)?].concat();
                let print = u128::from_le_bytes(self.array()?);
                (print_of(&text).0 == print).then_some(text)?.into()
            }
            _ => return None,
        };
        self.said.insert(path.clone(), text.clone());
        Some(Some(text))
    }

    pub(crate) fn line(&mut self) -> Option<Line> {
        Some(match self.u8()? {
            1 => {
                let owed = self.all(|r| {
                    let (number, act, path) = (r.number()?, r.number()?, r.path()?);
                    let (from, to, note) = (r.held(&path)?, r.held(&path)?, r.many()?);
                    Some(OwedLine { number, act, path, from, to, note, tried: r.u8()? != 0, since: r.u64()? })
                })?;
                let asides = self.all(|r| {
                    let (number, path, in_trash) = (r.number()?, r.path()?, r.u8()? != 0);
                    Some(AsideLine { number, path, in_trash, known: r.all(Reader::was)? })
                })?;
                Line::Opening(owed, asides)
            }
            2 => Line::Entry(EntryLine {
                at: self.u64()?,
                note: self.many()?,
                answers: self.all(|r| Some(Answer { sender: r.number()?, number: r.u64()?, bytes: r.many()? }))?,
                seen: self.all(|r| {
                    let path = r.path()?;
                    Some(SeenLine { holds: r.held(&path)?, path, out_by: r.all(Reader::number)?.pop() })
                })?,
                errands: self.all(|r| {
                    let (number, path) = (r.number()?, r.path()?);
                    Some(ErrandLine { number, from: r.held(&path)?, to: r.held(&path)?, path })
                })?,
                // older logs end here: all their errands were one act
                apart: if self.bytes.is_empty() { 0 } else { self.u32()? as usize },
            }),
            3 => Line::Tried(self.number()?),
            4 => Line::Finished(self.path()?, self.number()?),
            5 => Line::Void(self.all(Reader::number)?),
            6 => Line::Loose(self.path()?, self.number()?),
            7 => {
                let (at, path, ours) = (self.u64()?, self.path()?, self.u8()? != 0);
                Line::Stood(StoodLine { at, holds: self.held(&path)?, path, ours })
            }
            8 => Line::Moved(self.path()?, self.path()?, true),
            9 => Line::Moved(self.path()?, self.path()?, false),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_and_a_change_costs_little() {
        let path = |p| FilePath::new(p).unwrap();
        let n = |count| Number { log: 7, count };
        let page = "- a line of some length\n".repeat(100);
        let held = |s: &str| -> Held { Some(s.as_bytes().into()) };
        let errand = |count, from: Held, to: Held| ErrandLine { number: n(count), path: path("pages/a.md"), from, to };
        let entry = |errands, seen| {
            let answers = vec![Answer { sender: n(1), number: 9, bytes: [1, 2].into() }];
            Line::Entry(EntryLine { at: 1, note: [3].into(), answers, seen, errands, apart: 1 })
        };
        let owed = OwedLine {
            number: n(2),
            act: n(1),
            path: path("ž.md"),
            from: None,
            to: held("x"),
            note: [].into(),
            tried: true,
            since: 5,
        };
        let seen = SeenLine { path: path("pages/a.md"), holds: None, out_by: Some(n(3)) };
        let known = vec![Was::of(&held("- a")), Was::of(&None)];
        let aside = AsideLine { number: n(1), path: path("b"), in_trash: true, known };
        let lines = [
            Line::Opening(vec![owed], vec![aside]),
            entry(vec![errand(3, held(&page), held(&format!("{page}- b")))], vec![]),
            entry(vec![errand(4, held(&format!("{page}- b")), held(&format!("{page}- bc")))], vec![seen]),
            Line::Tried(n(4)),
            Line::Finished(path("pages/a.md"), n(4)),
            Line::Void(vec![n(5), n(6)]),
            Line::Loose(path("pages/a.md"), n(7)),
            Line::Stood(StoodLine { at: 3, path: path("pages/a.md"), ours: true, holds: held("- c") }),
            Line::Moved(path("pages/a.md"), path("pages/b.md"), true),
            Line::Moved(path("pages/a.md"), path("pages/b.md"), false),
        ];
        let (mut said, mut heard) = (Said::new(), Said::new());
        for (i, line) in lines.iter().enumerate() {
            let mut new = Said::new();
            let mut writer = Writer::new(&said, &mut new);
            writer.line(line);
            let bytes = writer.bytes;
            assert!(i != 2 || bytes.len() < 300, "{} bytes for one letter", bytes.len());
            said.extend(new);
            let mut reader = Reader { bytes: &bytes, said: &mut heard };
            assert_eq!(reader.line().as_ref(), Some(line));
            assert!(reader.bytes.is_empty());
        }
    }
}

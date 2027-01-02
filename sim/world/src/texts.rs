//! Who wrote which text, and who removed it on purpose; and afterwards the question whether every text that somebody
//! wrote and nobody removed still stands somewhere. Texts should be unlike each other: one is found by its bytes.

use crate::disk::{Disk, Node};
use crate::run::{Env, Sim, World};
use std::collections::HashSet;
use std::time::Duration;

pub(crate) struct Text {
    text: String,
    by: usize,
    at: Duration,
    /// By somebody on purpose; or it was never sure to outlive the loss of power that took it.
    over: bool,
    /// Who last destroyed a content in which it stood.
    erased_by: Option<usize>,
    /// Then it stood on the medium.
    was_safe: bool,
}

/// What a task found when it last looked at a path.
pub(crate) struct Look {
    path: String,
    held: Vec<u8>,
}

/// What an actor meant by one change, to take it back if the change fails.
#[derive(Default)]
pub struct Meant(Vec<usize>);

/// Where a text may stand.
pub struct Place {
    pub below: String,
    /// Gives the plain text of a file, where a program keeps texts in a form of its own.
    pub read: fn(&[u8]) -> Vec<u8>,
}

impl Place {
    pub fn plain(below: &str) -> Place {
        Place { below: below.into(), read: <[u8]>::to_vec }
    }
}

#[derive(Debug, PartialEq)]
pub struct Missing {
    pub text: String,
    pub written_by: String,
    pub written_at: Duration,
    /// Who last destroyed a content that held it. `None`: it never stood in a file that had a name, for instance
    /// because it was written into a file that another program had just replaced.
    pub erased_by: Option<String>,
    /// What `Sim::check` thinks of it.
    pub excused: bool,
}

impl Env {
    /// From now on this text must stand somewhere. For the program under test: call it when the user has typed it (and
    /// give `check` the grace the program promises), or when the program says that it is saved.
    pub fn wrote(&self, text: &str) {
        self.with(|w| w.wrote(self.program, text));
    }

    /// This text may go: the user or the program removed it on purpose.
    pub fn removed(&self, text: &str) {
        self.with(|w| w.texts.iter_mut().filter(|t| t.text == text).for_each(|t| t.over = true));
    }

    /// Somebody else has removed it on purpose; the program, however slow the system, may log what it had read before.
    pub fn removed_for_good(&self, text: &str) {
        self.removed(text);
        self.with(|w| w.gone.push(text.into()));
    }

    /// Somebody read `old` and will write `new`: the lines that are only in `new` are written, the texts that stand
    /// only in `old` are removed on purpose. What the file holds besides, unread, is in neither.
    pub fn meant(&self, old: &str, new: &str) -> Meant {
        self.with(|w| w.meant(self.program, old, new))
    }

    /// The change was not made.
    pub fn take_back(&self, meant: Meant) {
        self.with(|w| meant.0.iter().for_each(|i| w.texts[*i].over ^= true));
    }
}

impl World {
    fn wrote(&mut self, by: usize, text: &str) {
        self.news = true;
        self.texts.push(Text {
            text: text.into(),
            by,
            at: self.elapsed,
            over: self.gone.iter().any(|gone| gone == text),
            erased_by: None,
            was_safe: false,
        });
    }

    pub(crate) fn meant(&mut self, by: usize, old: &str, new: &str) -> Meant {
        let (before, after) = (Lines::of(old.as_bytes()), Lines::of(new.as_bytes()));
        let mut meant = Vec::new();
        for (i, t) in self.texts.iter_mut().enumerate() {
            if !t.over && !after.hold(&t.text) && before.hold(&t.text) {
                t.over = true;
                meant.push(i);
            }
        }
        for line in new.lines().filter(|l| !l.trim().is_empty() && !before.lines.contains(l.as_bytes())) {
            meant.push(self.texts.len());
            self.wrote(by, line);
        }
        Meant(meant)
    }

    pub(crate) fn note_destroyed(&mut self, by: usize) {
        let destroyed = std::mem::take(&mut self.disk.destroyed);
        if self.texts.is_empty() {
            return;
        }
        for (content, kept) in &destroyed {
            let (content, kept) = (Lines::of(content), Lines::of(kept));
            for t in self.texts.iter_mut().filter(|t| !t.over && content.hold(&t.text)) {
                t.was_safe = kept.hold(&t.text) || t.was_safe && t.erased_by == Some(by);
                t.erased_by = Some(by);
            }
        }
    }

    pub(crate) fn looks_at(&mut self, task: usize, path: &str) {
        let held = self.disk.node_at(path, true).ok().and_then(|node| self.disk.content(node));
        let look = Look { path: path.into(), held: held.unwrap_or_default().to_vec() };
        self.looks.insert(task, look);
    }

    /// What it reads of the file it looked at, it has seen, also if that was written since.
    pub(crate) fn reads_on(&mut self, task: usize, node: Node) {
        if let Some(path) = self.looks.get(&task).map(|look| look.path.clone())
            && self.disk.node_at(&path, true).is_ok_and(|n| n == node)
        {
            self.looks_at(task, &path);
        }
    }

    /// Where a drive can't swap, nothing closes the gap between the last look at a path and the rename over it: what
    /// another program writes just then is lost with every program. Only then, and only if nothing but reading lay between.
    pub(crate) fn excuse_what_came_late(&mut self, by: usize, task: usize, path: &str) {
        let Some(look) = self.looks.get(&task).filter(|look| look.path == path) else { return };
        let there = self.disk.node_at(path, true).ok().and_then(|node| self.disk.content(node));
        let Some(there) = there.filter(|_| !self.disk.settings(self.disk.volume_at(path)).rename_swap) else { return };
        let (seen, there) = (Lines::of(&look.held), Lines::of(there));
        for t in self.texts.iter_mut().filter(|t| t.by != by && there.hold(&t.text) && !seen.hold(&t.text)) {
            t.over = true;
        }
    }

    /// Before a loss of power: another program that did not flush has itself to blame, unless a program under test
    /// has destroyed the text where it was safe.
    pub(crate) fn forgive_unflushed(&mut self) {
        let kept = self.disk.files_below("/", true);
        let kept: Vec<Lines> = kept.iter().map(|(_, content)| Lines::of(content)).collect();
        for t in self.texts.iter_mut().filter(|t| !t.over && !self.programs[t.by].tested) {
            let taken = t.was_safe && t.erased_by.is_some_and(|p| self.programs[p].tested);
            t.over = !taken && !kept.iter().any(|content| content.hold(&t.text));
        }
    }

    fn missing(&self, places: &[Place], grace: Duration) -> Vec<Missing> {
        let contents = contents(&self.disk, places);
        let contents: Vec<Lines> = contents.iter().map(|(_, content)| Lines::of(content)).collect();
        let gone = self.texts.iter().filter(|t| !t.over && !contents.iter().any(|c| c.hold(&t.text)));
        gone.map(|t| Missing {
            text: t.text.clone(),
            written_by: self.programs[t.by].name.clone(),
            written_at: t.at,
            erased_by: t.erased_by.map(|p| self.programs[p].name.clone()),
            excused: if self.programs[t.by].tested {
                self.programs[t.by].deaths.iter().any(|d| *d >= t.at && *d - t.at < grace)
            } else {
                t.erased_by.is_none_or(|p| !self.programs[p].tested)
            },
        })
        .collect()
    }
}

impl Sim {
    /// Every text that was written, was not removed on purpose, and stands in none of these places.
    pub fn missing(&self, places: &[Place], grace: Duration) -> Vec<Missing> {
        self.world().missing(places, grace)
    }

    /// Fails if a program under test lost a text. It answers for what its own user wrote, unless it died less than
    /// `grace` later; and for what others wrote, if it was the last to destroy a content that held it. What others do
    /// to each other, and what they write into a file that has just lost its name, is excused.
    pub fn check(&self, places: &[Place], grace: Duration) -> Result<(), String> {
        match self.missing(places, grace).into_iter().find(|m| !m.excused) {
            None => Ok(()),
            Some(m) => Err(format!(
                "lost: {:?}, written by {}, last erased by {}",
                m.text,
                m.written_by,
                m.erased_by.as_deref().unwrap_or("nobody")
            )),
        }
    }

    /// How often a text stands in these places, to find doubled ones.
    pub fn count(&self, text: &str, places: &[Place]) -> usize {
        let contents = contents(&self.world().disk, places);
        contents.iter().map(|(_, c)| memchr::memmem::find_iter(c, text).count()).sum()
    }
}

/// A file below two of the places counts once.
fn contents(disk: &Disk, places: &[Place]) -> Vec<(String, Vec<u8>)> {
    let mut all: Vec<(String, Vec<u8>)> = Vec::new();
    for place in places {
        for (path, content) in disk.files_below(&place.below, false) {
            if !all.iter().any(|(p, _)| *p == path) {
                all.push((path, (place.read)(content)));
            }
        }
    }
    all
}

/// A content in which many texts are looked for. Most are whole lines, and those are found at once.
struct Lines<'a> {
    content: &'a [u8],
    lines: HashSet<&'a [u8]>,
}

impl<'a> Lines<'a> {
    fn of(content: &'a [u8]) -> Lines<'a> {
        Lines { content, lines: content.split(|b| *b == b'\n').collect() }
    }

    fn hold(&self, text: &str) -> bool {
        self.lines.contains(text.as_bytes()) || memchr::memmem::find(self.content, text.as_bytes()).is_some()
    }
}

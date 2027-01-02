//! The lines of a block that nobody sees (P9): hidden in their place, so that no act on words has to know of them, and shown
//! again for whoever means them, the file first of all. Where they then stand is said here alone: under the line under which they
//! stood, or where they are read as the block's own. A page has them hidden; what `read` gives, the versions of a file and all that
//! `foreign` compares have them standing. Whether a word is in a block *at all* asks `whole_text`.
use crate::meaning::print;
use crate::own_lines::{own_in_file, own_said, way_back};
use crate::{Clock, Kind, Meaning, OwnLine, Print, Property, PropertyName, Quiet, meaning, visible};
use rules::{Block, Change, Edit, Fate, Letters, Page, PageId, Run, Spot, Stamp, Stamps, TYPED_BEFORE};
use std::ops::Range;
use std::sync::Arc;

pub(crate) fn closed(block: Block, kind: Kind, quiet: &Quiet) -> Block {
    let parts = meaning(&block, kind).hidden_with(block.text(), |p| quiet.holds(&p.name));
    if parts.is_empty() { block } else { block.hiding(&parts) }
}

/// What a file says, as it is on its page; and a page as its file says it, with all its lines. Blocks that hide nothing are the same
/// in both.
pub fn on_page(row: &[Arc<Block>], kind: Kind, quiet: &Quiet) -> Vec<Arc<Block>> {
    // without the parser where nothing can be hidden: no property, drawer or front matter
    let may_hide = |text: &str| ["::", "\n:", "#+", "---\n"].iter().any(|sign| text.contains(sign));
    let one =
        |b: &Arc<Block>| if may_hide(b.text()) { Arc::new(closed(Block::clone(b), kind, quiet)) } else { b.clone() };
    row.iter().map(one).collect()
}
pub fn in_file(page: &Page) -> Vec<Arc<Block>> {
    let mut unused = Stamps::of(TYPED_BEFORE); // for signs around a line that stood elsewhere: these letters stand on no page
    page.with_head().map(|b| opened(b, page.kind(), &mut unused)).collect()
}

/// What is to be hidden of a block once an act has done with it. `writes`: where the cursor is; the line there is still being written.
pub fn closing(page: PageId, block: &Block, kind: Kind, quiet: &Quiet, writes: Option<usize>) -> Option<Change> {
    let is_written = |line: &Range<usize>| writes.is_some_and(|at| line.start <= at && at <= line.end);
    let said = meaning(block, kind);
    let parts = said.hidden_with(block.text(), |p| quiet.holds(&p.name) && !is_written(&p.line));
    let runs: Vec<Run> = parts.into_iter().flat_map(|p| block.letters(p)).collect();
    (!runs.is_empty()).then_some(Change::Hide { letters: Letters { page, block: block.id, runs } })
}

/// The same of a whole page that nobody writes in.
pub fn closing_all(page: &Page, quiet: &Quiet) -> Edit {
    let here = page.row().iter().filter(|b| b.is_here());
    Edit(here.filter_map(|b| closing(page.id, b, page.kind(), quiet, None)).collect())
}

/// What makes a page on which other properties were hidden so far as it is now that these are.
pub fn hiding_anew(page: &Page, quiet: &Quiet, stamps: &mut Stamps) -> Edit {
    let kind = page.kind();
    let mut all = Edit::default();
    for block in page.row().iter().filter(|b| b.is_here()) {
        let hides = |now: &Block| closing(page.id, now, kind, quiet, None);
        if !block.hides_any() {
            all.0.extend(hides(block));
        } else if said_apart(block).iter().any(|line| says_what_is_seen(line, kind, quiet)) {
            let (shows, now) = opening(page.id, block, kind, stamps);
            all.0.extend(shows.0.into_iter().chain(hides(&now)));
        } else {
            all.0.extend(hides(block));
        }
    }
    all
}
fn says_what_is_seen(line: &Block, kind: Kind, quiet: &Quiet) -> bool {
    meaning(line, kind).properties.iter().any(|p| !quiet.holds(&p.name))
}

/// The block as its file says it: with all its lines in the text.
pub fn opened(block: &Arc<Block>, kind: Kind, stamps: &mut Stamps) -> Arc<Block> {
    if block.hides_any() { opening(PageId(Stamp::new(0, 0)), block, kind, stamps).1 } else { block.clone() }
}

/// That text, for whoever only reads it.
pub fn text_in_file(block: &Arc<Block>, kind: Kind) -> String {
    opened(block, kind, &mut Stamps::of(TYPED_BEFORE)).text().to_owned() // these letters stand on no page
}

/// What makes the block say all its lines, and the block then. A hidden line stands under the line of words under which it was, or
/// over those over which it was; where no words are left of these, it gets the line above it. If it would not be the block's own
/// there any more, as a quote was begun above it, it goes where it is.
pub fn opening(page: PageId, block: &Arc<Block>, kind: Kind, stamps: &mut Stamps) -> (Edit, Arc<Block>) {
    let mut open = Open { page, now: block.clone(), edit: Edit::default() };
    let pieces = open.show(stamps);
    // the place of one may hang on another: until none goes
    for _ in 0..=pieces.len() {
        if !open.put_right(&pieces, kind, stamps) {
            break;
        }
    }
    (open.edit, open.now)
}

/// A block, and what was done to it.
struct Open {
    page: PageId,
    now: Arc<Block>,
    edit: Edit,
}

impl Open {
    fn does(&mut self, change: Change) {
        self.now = self.now.changed(self.page, change.clone());
        self.edit.0.push(change);
    }
    fn letters(&self, runs: Vec<Run>) -> Letters {
        Letters { page: self.page, block: self.now.id, runs }
    }
    fn types(&mut self, behind: Option<Stamp>, text: &str, stamps: &mut Stamps) {
        if !text.is_empty() {
            let spot = Spot { page: self.page, block: self.now.id, behind };
            self.does(Change::Type { spot, first: stamps.take(text.len()).first, text: text.to_owned() });
        }
    }

    /// All lines stand in the text, each on a line of its own; returns their letters, without line ends: a record as one, any other
    /// line by itself.
    fn show(&mut self, stamps: &mut Stamps) -> Vec<Vec<Run>> {
        let block = self.now.clone();
        let text = block.text();
        let found = hidden_of(&block);
        self.does(Change::Show { letters: self.letters(found.iter().flat_map(|h| h.runs.clone()).collect()) });
        let begin_of = |at: usize| text[..at].rfind('\n').map_or(0, |end| end + 1);
        // words were written between them and the line at which they stand; the last first, as each goes before those that went
        for (i, h) in found.iter().enumerate().rev() {
            let line_end = h.runs.last().map(|r| r.last()).filter(|_| h.said.ends_with('\n'));
            if !h.is_below() && h.at > begin_of(h.at) && at_end_of_line(text, h.at) == h.at {
                // what was under it is gone: its line end, or a new one, stands before it now
                let behind = block.behind(h.at);
                let to = Spot { page: self.page, block: self.now.id, behind };
                match line_end {
                    Some(sign) => {
                        let letters =
                            self.letters([&[Run::new(sign, 1)][..], &part_of(&h.runs, 0..h.said.len() - 1)].concat());
                        self.does(Change::Take { letters, to });
                    }
                    None => self.types(behind, "\n", stamps),
                }
                continue;
            }
            let to = if h.is_below() { at_end_of_line(text, h.at) } else { begin_of(h.at) };
            let goes_along = |o: &Hidden| !o.is_below() && begin_of(o.at) == to && o.at > to;
            if to != h.at || !h.is_below() && found[i..].iter().any(goes_along) {
                let to = Spot { page: self.page, block: self.now.id, behind: block.behind(to) };
                self.does(Change::Take { letters: self.letters(h.runs.clone()), to });
            }
            if !h.is_below() && !h.said.ends_with('\n') && !text.is_empty() {
                self.types(h.runs.last().map(|r| r.last()), "\n", stamps);
            }
        }
        found.iter().flat_map(Hidden::pieces).collect()
    }

    /// Those that the file would not give to the block here go where it does. Whether any went.
    fn put_right(&mut self, pieces: &[Vec<Run>], kind: Kind, stamps: &mut Stamps) -> bool {
        let now = self.now.clone();
        let read = if now.is_head() { own_said(&now, kind) } else { own_in_file(&now, kind) };
        let place = |piece: &&Vec<Run>| crate::place_of(&now, piece).expect("nobody has erased it");
        let is_own = |at: &Range<usize>| read.iter().any(|(_, own)| own.start <= at.start && at.end <= own.end);
        let astray: Vec<Range<usize>> = pieces.iter().map(|p| place(&p)).filter(|at| !is_own(at)).collect();
        // out of each other's way, each with a line end
        let text = now.text();
        let all: Vec<_> = astray
            .into_iter()
            .map(|at| {
                let line_end = if at.start > 0 { at.start - 1..at.start } else { at.end..(at.end + 1).min(text.len()) };
                (now.letters(at.clone()), now.letters(line_end), &text[at])
            })
            .collect();
        for (piece, line_end, _) in &all {
            self.does(Change::Hide { letters: self.letters([&piece[..], line_end].concat()) });
        }
        for (piece, line_end, said) in &all {
            let left = self.now.clone();
            let to = if left.is_head() && is_front(said) { None } else { way_back(&left, kind, what_of(said), said) };
            let (at, before, after) = match to {
                Some(room) => (room.at, room.before, room.after),
                None if left.is_head() && is_front(said) => front_again(left.text(), said),
                None => (left.text().len(), if left.text().is_empty() { "" } else { "\n" }, ""),
            };
            let behind = left.behind(at);
            self.does(Change::Show { letters: self.letters([&piece[..], line_end].concat()) });
            self.does(Change::Erase { letters: self.letters(line_end.clone()) });
            let to = Spot { page: self.page, block: self.now.id, behind };
            self.does(Change::Take { letters: self.letters(piece.clone()), to });
            self.types(behind, before, stamps);
            self.types(piece.last().map(|r| r.last()), after, stamps);
        }
        !all.is_empty()
    }
}

fn at_end_of_line(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |end| at + end)
}

/// Hidden lines with nothing between them.
struct Hidden {
    /// Where they stand between the letters that one sees.
    at: usize,
    said: String,
    runs: Vec<Run>,
}

fn hidden_of(block: &Block) -> Vec<Hidden> {
    let mut found: Vec<Hidden> = vec![];
    let (mut at, mut goes_on) = (0, false);
    for s in block.stretches() {
        match &s.fate {
            Fate::Stands => (at, goes_on) = (at + s.run.len as usize, false),
            Fate::Hidden(said) => {
                if !goes_on {
                    found.push(Hidden { at, said: String::new(), runs: vec![] });
                    goes_on = true;
                }
                let last = found.last_mut().expect("there is one");
                last.said.push_str(said);
                last.runs.push(s.run);
            }
            Fate::Erased(_) | Fate::Taken(_) => {}
        }
    }
    found
}

impl Hidden {
    /// They stand under a line, and not over the first.
    fn is_below(&self) -> bool {
        self.said.starts_with('\n')
    }
    fn pieces(&self) -> Vec<Vec<Run>> {
        let all = pieces_of(&self.said).into_iter();
        all.map(|part| part_of(&self.runs, part)).collect()
    }
}

/// The stamps of this part of the letters that have these.
fn part_of(runs: &[Run], part: Range<usize>) -> Vec<Run> {
    let mut at = 0;
    let cut = runs.iter().filter_map(|run| {
        let from = at;
        at += run.len as usize;
        let (start, end) = (part.start.max(from), part.end.min(at));
        (start < end).then(|| Run::new(run.first.plus((start - from) as u32), (end - start) as u32))
    });
    cut.collect()
}

/// What stands in hidden lines under each other: a record up to its end and front matter that is hidden as a whole, any other line
/// by itself.
fn pieces_of(said: &str) -> Vec<Range<usize>> {
    let mut all: Vec<Range<usize>> = vec![];
    let (mut at, mut ends): (usize, Option<&str>) = (0, None);
    for line in said.split('\n') {
        let part = at..at + line.len();
        at = part.end + 1;
        let bare = line.trim();
        if let Some(end) = ends {
            all.last_mut().expect("it was begun").end = part.end;
            ends = Some(end).filter(|end| !bare.eq_ignore_ascii_case(end));
        } else if !bare.is_empty() {
            let is_record = bare.len() > 2 && bare.starts_with(':') && bare.ends_with(':') && !bare.contains(' ');
            ends = if bare == FENCE { Some(FENCE) } else { is_record.then_some(":end:") };
            all.push(part);
        }
    }
    all
}

const FENCE: &str = "---";

/// Whether this stands between the two lines `---` with which a page begins, or is all of it.
fn is_front(piece: &str) -> bool {
    let sign = piece.find(':').filter(|at| *at > 0);
    piece.starts_with(FENCE) || sign.is_some_and(|at| !piece.starts_with("#+") && !piece[at..].starts_with("::"))
}

/// Where such a line goes that stands there no more, and what before and behind it: at the top, where there is none with lines
/// `---` of its own.
fn front_again(text: &str, piece: &str) -> (usize, &'static str, &'static str) {
    match crate::head::end_of_front(text) {
        _ if piece.starts_with(FENCE) => (0, "", if text.is_empty() { "" } else { "\n" }),
        Some(_) => (at_end_of_line(text, 0), "\n", ""),
        None if text.is_empty() => (0, "---\n", "\n---"),
        None => (0, "---\n", "\n---\n"),
    }
}

fn what_of(piece: &str) -> OwnLine {
    match piece.trim_start().starts_with(':') {
        true if piece.contains('\n') => OwnLine::Record,
        true => OwnLine::InDrawer,
        false => OwnLine::Property,
    }
}

/// Each hidden line of the block by itself, as the own line of a block of which it is.
pub(crate) fn said_apart(block: &Block) -> Vec<Block> {
    let mut all = vec![];
    for hidden in hidden_of(block) {
        for piece in pieces_of(&hidden.said).into_iter().map(|part| &hidden.said[part]) {
            all.push(block.saying(match what_of(piece) {
                OwnLine::InDrawer => format!("x\n:PROPERTIES:\n{piece}\n:END:"),
                _ if block.is_head() && is_front(piece) && !piece.starts_with(FENCE) => format!("---\n{piece}\n---"),
                _ if block.is_head() => piece.to_owned(),
                _ => format!("x\n{piece}"),
            }));
        }
    }
    all
}

/// A fingerprint of all that goes when the block goes: its words with each blank, and its hidden lines. Only whether it is folded
/// and its `id::` don't count, which come and go without anybody having written.
pub fn print_of_all(block: &Block, kind: Kind) -> Print {
    let (words, apart) = (visible(block, kind), said_apart(block));
    let may_go = |p: &Property| p.name == PropertyName::ID || p.name == PropertyName::COLLAPSED;
    let counts = |line: &&Block| !meaning(line, kind).properties.iter().any(may_go);
    let hidden = apart.iter().filter(counts).flat_map(|line| [line.text().as_bytes(), b"\0"]);
    print([words.as_bytes(), b"\0"].into_iter().chain(hidden))
}

/// What they say. They have no place in the text.
pub(crate) fn say(block: &Block, kind: Kind, found: &mut Meaning) {
    let line = || block.text().len()..block.text().len();
    for said in said_apart(block).iter().map(|line| meaning(line, kind)) {
        found.properties.extend(said.properties.into_iter().map(|p| Property { line: line(), ..p }));
        found.clocks.extend(said.clocks.into_iter().map(|c| Clock { line: line(), ..c }));
    }
}

use crate::looked::counts;
use crate::seek::{Seek, in_order};
use crate::{BlockId, PageId, Run, Stamp};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::ops::Range;
use ts_rs::TS;

/// A block with its text (all lines but the hidden ones, without bullet and indentation) and the stamps of its letters.
/// Letters are bytes; a character is only ever put, erased or taken whole.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Block {
    pub id: BlockId,
    pub depth: u16,
    pub standing: Standing,
    is_head: bool,
    text: String,
    stretches: Vec<Stretch>,
}

/// Blocks that are taken away are remembered in their place (R3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Standing {
    Here,
    Removed,
    /// Only the place where it stood; the block is on that page, or was and has gone on from there.
    Moved(PageId),
    /// Here stand blocks that whoever holds this page doesn't hold, at least one; the first is at most as deep as this says it
    /// is. What is held has all that it stands under held too, so none of these is over any block that is held.
    Beyond,
}

/// Letters that stand together and have stamps in a row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Stretch {
    pub run: Run,
    pub fate: Fate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Fate {
    Stands,
    /// Remembered in its place, with its text (R3).
    Erased(String),
    /// Lines of the block's own that nobody sees, each with one line end: in their place, and not in the block's text. So no act on
    /// words has to know of them: `Erase`, `Take` and `Wake` pass them by, what is put inside one stands behind it, and only `Show`
    /// brings them back. Which they are, and why, is not known here.
    Hidden(String),
    /// Only the place where they stood; they are in that block, or were and have gone on from there.
    Taken(Seat),
}

impl Fate {
    /// It is the block's: to be seen, or hidden.
    pub fn is_here(&self) -> bool {
        matches!(self, Fate::Stands | Fate::Hidden(_))
    }
}

/// A block and the page it was on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Seat {
    pub page: PageId,
    pub block: BlockId,
}

/// Where a letter is found from a block in which it was seen.
pub(crate) enum Found {
    /// The point of the text behind it.
    Here(usize),
    Taken(Seat),
}

/// Where in a block letters are put.
#[derive(Clone, Copy)]
pub(crate) enum Anchor {
    Start,
    Behind(Stamp),
    End,
}

/// A point between two letters: before the letter `within` of stretch `stretch`.
#[derive(Clone, Copy)]
struct Point {
    stretch: usize,
    within: u32,
}

/// Letters on their way from one spot to another.
pub(crate) struct Loose {
    run: Run,
    text: String,
    stands: bool,
}

impl Block {
    /// A block as it is read or put: its letters are one run.
    pub fn new(id: BlockId, depth: u16, text: String, first: Stamp) -> Self {
        let run = Run::new(first, u32::try_from(text.len()).expect("a block is shorter than 4 GB"));
        let stretches = if run.len == 0 { vec![] } else { vec![Stretch { run, fate: Fate::Stands }] };
        Block { id, depth, standing: Standing::Here, is_head: false, text, stretches }
    }

    /// A block of letters that have their stamps already; the runs are as long as the text.
    pub fn of(id: BlockId, depth: u16, text: String, runs: Vec<Run>) -> Self {
        assert_eq!(runs.iter().map(|r| r.len as usize).sum::<usize>(), text.len(), "each letter has a stamp");
        let stretches = runs.into_iter().map(|run| Stretch { run, fate: Fate::Stands }).collect();
        let mut block = Block { id, depth, standing: Standing::Here, is_head: false, text, stretches };
        block.join_stretches();
        block
    }

    /// A block as it is read, with these parts hidden.
    pub fn hiding(mut self, parts: &[Range<usize>]) -> Self {
        let runs: Vec<Run> = parts.iter().flat_map(|p| self.letters(p.clone())).collect();
        self.hide(&runs);
        self
    }

    /// The same as what stands before the first block of a page. `Page::of` and who reads a file say so.
    pub fn as_head(self) -> Self {
        Block { is_head: true, ..self }
    }

    /// The block as it would be with this text, its letters new: to see what that would say.
    pub fn saying(&self, text: String) -> Self {
        Block { is_head: self.is_head, ..Block::new(self.id, self.depth, text, self.id.0) }
    }

    /// What is left on a page of a block that went to another.
    pub(crate) fn moved(&self, to: PageId) -> Self {
        let standing = Standing::Moved(to);
        Block { id: self.id, depth: self.depth, standing, is_head: false, text: String::new(), stretches: vec![] }
    }

    pub fn is_here(&self) -> bool {
        counts(|l| l.blocks += 1); // whoever goes along a row asks each block
        if self.is_gap() {
            crate::beyond::reaches();
        }
        self.stands()
    }
    /// The same for whoever knows what to do where the page isn't held.
    pub(crate) fn stands(&self) -> bool {
        self.standing == Standing::Here
    }
    pub fn is_gap(&self) -> bool {
        self.standing == Standing::Beyond
    }
    pub(crate) fn beyond(depth: u16) -> Self {
        let nobody = BlockId(Stamp::new(0, 0));
        Block { standing: Standing::Beyond, ..Block::new(nobody, depth, String::new(), nobody.0) }
    }
    /// It stands before the first block of its page. What its text says is another matter there, and `page::meaning` knows it.
    pub fn is_head(&self) -> bool {
        self.is_head
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    /// All stretches in their order, also of letters that are gone.
    pub fn stretches(&self) -> &[Stretch] {
        &self.stretches
    }

    /// The standing letters of a part of the text.
    pub fn letters(&self, part: Range<usize>) -> Vec<Run> {
        let mut runs = Vec::new();
        let mut at = 0;
        for s in self.stretches.iter().filter(|s| s.fate == Fate::Stands) {
            let end = at + s.run.len as usize;
            let (from, to) = (part.start.max(at), part.end.min(end));
            if from < to {
                runs.push(Run::new(s.run.first.plus((from - at) as u32), (to - from) as u32));
            }
            at = end;
        }
        runs
    }

    /// Those of the letters that are here and in this state, as they stand together, and where in the text each part begins.
    pub fn those(&self, runs: &[Run], are: impl Fn(&Fate) -> bool) -> Vec<(usize, Run)> {
        let seek = Seek::of(self, runs.len());
        let starts = self.starts();
        let place = |(i, part): (usize, Run)| {
            let s = &self.stretches[i];
            let inside = if s.fate == Fate::Stands { part.first.since(s.run.first) as usize } else { 0 };
            are(&s.fate).then(|| (starts[i] + inside, part))
        };
        runs.iter().flat_map(|run| seek.parts(*run)).filter_map(place).collect()
    }

    pub fn hides_any(&self) -> bool {
        self.stretches.iter().any(|s| matches!(s.fate, Fate::Hidden(_)))
    }
    /// Its text with what is hidden, where it stands: for whoever asks whether something is there at all.
    pub fn whole_text(&self) -> Cow<'_, str> {
        if !self.hides_any() {
            return Cow::Borrowed(&self.text);
        }
        let (mut whole, mut at) = (String::new(), 0);
        for s in &self.stretches {
            match &s.fate {
                Fate::Stands => {
                    let end = at + s.run.len as usize;
                    whole.push_str(&self.text[at..end]);
                    at = end;
                }
                Fate::Hidden(text) => whole.push_str(text),
                Fate::Erased(_) | Fate::Taken(_) => {}
            }
        }
        Cow::Owned(whole)
    }
    /// The block with all of it in its text.
    pub fn showing(&self) -> Self {
        let mut all = self.clone();
        all.show(&self.hidden_letters());
        all
    }
    /// The letters of that text; and those that are hidden.
    pub fn whole_letters(&self) -> Vec<Run> {
        self.stretches.iter().filter(|s| s.fate.is_here()).map(|s| s.run).collect()
    }
    pub fn hidden_letters(&self) -> Vec<Run> {
        self.stretches.iter().filter(|s| matches!(s.fate, Fate::Hidden(_))).map(|s| s.run).collect()
    }
    /// Its file would be empty: it has no words, and hides nothing.
    pub fn says_nothing(&self) -> bool {
        self.text.is_empty() && !self.hides_any()
    }

    /// The letter in front of a point of the text; `None` at its start.
    pub fn behind(&self, at: usize) -> Option<Stamp> {
        let before = at.checked_sub(1)?;
        self.letters(before..at).first().map(|r| r.first)
    }

    /// The same, but behind the letters that were erased at this point.
    pub fn behind_erased(&self, at: usize) -> Option<Stamp> {
        let mut last = self.behind(at);
        let mut seen = 0;
        for s in &self.stretches {
            match s.fate {
                Fate::Stands if seen >= at => break,
                Fate::Stands => seen += s.run.len as usize,
                Fate::Erased(_) if seen == at => last = Some(s.run.last()),
                Fate::Erased(_) | Fate::Hidden(_) | Fate::Taken(_) => {}
            }
        }
        last
    }

    /// Where a letter stands in the text, or stood, if it is remembered here.
    pub fn place_of(&self, letter: Stamp) -> Option<usize> {
        match self.find(letter)? {
            Found::Here(at) => Some(at),
            Found::Taken(_) => None,
        }
    }

    /// All letters from the point behind `letter` on (from the start without one), also erased ones: what Enter takes along.
    /// Hidden ones stay.
    pub fn all_behind(&self, letter: Option<Stamp>) -> Vec<Run> {
        let from = letter.map_or(Point { stretch: 0, within: 0 }, |letter| self.point(Anchor::Behind(letter)));
        let mut runs = Vec::new();
        for (i, s) in self.stretches.iter().enumerate().skip(from.stretch) {
            let cut = if i == from.stretch { from.within } else { 0 };
            if matches!(s.fate, Fate::Stands | Fate::Erased(_)) && cut < s.run.len {
                runs.push(Run::new(s.run.first.plus(cut), s.run.len - cut));
            }
        }
        runs
    }

    pub(crate) fn find(&self, letter: Stamp) -> Option<Found> {
        let i = self.stretches.iter().position(|s| s.run.holds(letter))?;
        if let Fate::Taken(to) = self.stretches[i].fate {
            return Some(Found::Taken(to));
        }
        let Point { stretch, within } = self.point(Anchor::Behind(letter));
        let inside = if self.stretches[i].fate == Fate::Stands { within as usize } else { 0 };
        Some(Found::Here(self.offset(stretch) + inside))
    }

    /// An unknown letter counts as the last one.
    fn point(&self, anchor: Anchor) -> Point {
        let end = Point { stretch: self.stretches.len(), within: 0 };
        match anchor {
            Anchor::Start => Point { stretch: self.start(), within: 0 },
            Anchor::End => end,
            Anchor::Behind(letter) => self.stretches.iter().position(|s| s.run.holds(letter)).map_or(end, |stretch| {
                if let Some(behind) = self.past_hidden(stretch) {
                    return Point { stretch: behind, within: 0 };
                }
                let within = letter.since(self.stretches[stretch].run.first) + 1;
                Point { stretch, within: self.whole_characters(stretch, within) }
            }),
        }
    }

    /// If the letters of this stretch are hidden, or were erased within a hidden line: the stretch behind that line, for nothing
    /// gets into what nobody sees. Another hidden line begins with its line end, or after one where letters are gone.
    fn past_hidden(&self, stretch: usize) -> Option<usize> {
        let from = self.stretches[..=stretch].iter().rposition(|s| s.fate.is_here())?;
        let Fate::Hidden(line) = &self.stretches[from].fate else { return None };
        let (mut line, mut last) = (line, from);
        for (i, s) in self.stretches.iter().enumerate().skip(from + 1) {
            match &s.fate {
                Fate::Stands => break,
                Fate::Hidden(text) if text.starts_with('\n') || last + 1 < i && line.ends_with('\n') => break,
                Fate::Hidden(text) => (line, last) = (text, i),
                Fate::Erased(_) | Fate::Taken(_) => {}
            }
        }
        (stretch <= last).then_some(last + 1)
    }

    /// Behind the hidden lines that stand over the first one that is seen.
    fn start(&self) -> usize {
        let is_over = |s: &Stretch| matches!(&s.fate, Fate::Hidden(text) if text.ends_with('\n'));
        let behind = self.stretches.first().and_then(|_| self.past_hidden(0));
        behind.filter(|end| is_over(&self.stretches[end - 1])).unwrap_or(0)
    }

    /// Splits the stretch at the point; returns the number of the stretch that begins there.
    fn cut(&mut self, point: Point) -> usize {
        let Point { stretch: i, within } = point;
        if within == 0 || i == self.stretches.len() {
            return i;
        }
        let s = &mut self.stretches[i];
        if within == s.run.len {
            return i + 1;
        }
        let rest = Run::new(s.run.first.plus(within), s.run.len - within);
        s.run.len = within;
        let fate = match &mut s.fate {
            Fate::Erased(text) => Fate::Erased(text.split_off(within as usize)),
            Fate::Hidden(text) => Fate::Hidden(text.split_off(within as usize)),
            other => other.clone(),
        };
        self.stretches.insert(i + 1, Stretch { run: rest, fate });
        i + 1
    }

    fn offset(&self, stretch: usize) -> usize {
        self.stretches[..stretch].iter().filter(|s| s.fate == Fate::Stands).map(|s| s.run.len as usize).sum()
    }

    /// Where in the text each stretch begins; one that doesn't stand there has no length.
    fn starts(&self) -> Vec<usize> {
        let long = |s: &Stretch| if s.fate == Fate::Stands { s.run.len as usize } else { 0 };
        self.stretches.iter().scan(0, |at, s| Some(std::mem::replace(at, *at + long(s)))).collect()
    }

    pub(crate) fn put(&mut self, anchor: Anchor, letters: Vec<Loose>) {
        self.forget_marks(&letters);
        let from = self.cut(self.point(anchor));
        let mut at = self.offset(from);
        for (i, l) in (from..).zip(letters) {
            let fate = if l.stands {
                self.text.insert_str(at, &l.text);
                at += l.text.len();
                Fate::Stands
            } else {
                Fate::Erased(l.text)
            };
            self.stretches.insert(i, Stretch { run: l.run, fate });
        }
        self.join_stretches();
    }

    /// Letters that come back need no mark any more that says where they went.
    fn forget_marks(&mut self, letters: &[Loose]) {
        for l in letters {
            for i in self.cut_out(l.run, |f| matches!(f, Fate::Taken(_))) {
                self.stretches[i].run.len = 0;
            }
        }
        self.join_stretches();
    }

    /// Cuts so that the letters of `run` that are in this state are stretches of their own; returns their numbers.
    fn cut_out(&mut self, run: Run, are: fn(&Fate) -> bool) -> Vec<usize> {
        let mut found = Vec::new();
        let mut i = 0;
        while i < self.stretches.len() {
            let own = self.stretches[i].run;
            let from = run.first.max(own.first);
            let to = run.first.plus(run.len).min(own.first.plus(own.len));
            if own.len > 0 && from < to && are(&self.stretches[i].fate) {
                let (from, to) = (from.since(own.first), to.since(own.first));
                let (from, to) = (self.whole_characters(i, from), self.whole_characters(i, to));
                if from < to {
                    self.cut(Point { stretch: i, within: to });
                    i = self.cut(Point { stretch: i, within: from });
                    found.push(i);
                }
            }
            i += 1;
        }
        found
    }

    /// The next number of letters of a stretch, `within` or more, that ends with a whole character.
    fn whole_characters(&self, stretch: usize, within: u32) -> u32 {
        let s = &self.stretches[stretch];
        let text = match &s.fate {
            Fate::Stands => &self.text[self.offset(stretch)..][..s.run.len as usize],
            Fate::Erased(text) | Fate::Hidden(text) => text,
            Fate::Taken(_) => return within,
        };
        end_of_character(text, within as usize) as u32
    }

    pub(crate) fn erase(&mut self, runs: &[Run]) {
        self.turn(runs, |f| *f == Fate::Stands, Fate::Erased);
    }
    pub(crate) fn wake(&mut self, runs: &[Run]) {
        self.turn(runs, |f| matches!(f, Fate::Erased(_)), stands);
    }
    /// These lines are no words any more, or are again.
    pub(crate) fn hide(&mut self, runs: &[Run]) {
        self.turn(runs, |f| *f == Fate::Stands, Fate::Hidden);
    }
    pub(crate) fn show(&mut self, runs: &[Run]) {
        self.turn(runs, |f| matches!(f, Fate::Hidden(_)), stands);
    }

    /// Those of these letters that are in the one state are in the other from now on. Goes through the block once, however many.
    fn turn(&mut self, runs: &[Run], are: fn(&Fate) -> bool, to: fn(String) -> Fate) {
        let runs = in_order(runs);
        self.anew(|_, s, said, new| {
            let from = if are(&s.fate) { runs.partition_point(|r| r.end() <= s.run.first) } else { runs.len() };
            let mut done = 0;
            for part in runs[from..].iter().map_while(|r| r.common(s.run)) {
                let end_of = |letter: Stamp| end_of_character(said, letter.since(s.run.first) as usize);
                let (from, end) = (end_of(part.first), end_of(part.end()));
                if from < end {
                    new.add(s.run, said, done..from, as_it_is(&s.fate));
                    new.add(s.run, said, from..end, to);
                    done = end;
                }
            }
            done
        });
    }

    /// New letters, each text behind a letter that stands or is remembered here, or at the start: as if they were put one after
    /// the other, but the block is gone through once. Returns how many of them were put; the next is no such one.
    pub(crate) fn put_all(&mut self, texts: &[(Option<Stamp>, Stamp, &str)]) -> usize {
        let seek = Seek::of(self, texts.len());
        let starts = self.starts();
        // what is put in front of a stretch is put at the end of the one before
        let end_of = |stretch: usize| (stretch, self.stretches[stretch].run.len as usize);
        let start = self.start().checked_sub(1).map_or((0, 0), end_of);
        let point = |behind: Option<Stamp>| {
            let Some(letter) = behind else { return Some(start) };
            let (i, _) = *seek.parts(Run::new(letter, 1)).first()?;
            let s = &self.stretches[i];
            let said = match &s.fate {
                Fate::Stands => &self.text[starts[i]..][..s.run.len as usize],
                Fate::Erased(text) | Fate::Hidden(text) => text,
                Fate::Taken(_) => return None,
            };
            let inside = || (i, end_of_character(said, letter.since(s.run.first) as usize + 1));
            Some(self.past_hidden(i).map_or_else(inside, |behind| end_of(behind - 1)))
        };
        let mut texts_at = Vec::new();
        for &(behind, first, text) in texts {
            let run = Run::new(first, text.len() as u32);
            let Some(point) = point(behind).filter(|_| seek.parts(run).is_empty()) else { break };
            texts_at.push((point, run, text));
        }
        let count = texts_at.len();
        texts_at.reverse(); // what is put later at the same point stands before it
        texts_at.sort_by_key(|n| n.0);
        let mut left = texts_at.into_iter().peekable();
        if self.stretches.is_empty() {
            self.stretches.push(Stretch { run: Run::new(Stamp::new(0, 0), 0), fate: Fate::Stands }); // to put them in front of
        }
        self.anew(|i, s, said, new| {
            let mut done = 0;
            while let Some(((_, at), run, text)) = left.next_if(|n| n.0.0 == i) {
                new.add(s.run, said, done..at, as_it_is(&s.fate));
                new.add(run, text, 0..text.len(), stands);
                done = at;
            }
            done
        });
        count
    }

    /// Goes through the block once and puts it together anew. `what` is asked of each stretch, by its number and
    /// with what it says: it adds what stands there now, and answers how far it came; the rest stays as it was.
    fn anew(&mut self, mut what: impl FnMut(usize, &Stretch, &str, &mut Anew) -> usize) {
        let old = std::mem::take(&mut self.text);
        let mut new = Anew { text: String::with_capacity(old.len()), stretches: Vec::new() };
        let mut at = 0;
        for (i, s) in std::mem::take(&mut self.stretches).into_iter().enumerate() {
            let said = match &s.fate {
                Fate::Stands => {
                    at += s.run.len as usize;
                    &old[at - s.run.len as usize..at]
                }
                Fate::Erased(text) | Fate::Hidden(text) => text.as_str(),
                Fate::Taken(_) => "", // others may still come in front of it
            };
            match what(i, &s, said, &mut new) {
                0 => {
                    new.text.push_str(if s.fate == Fate::Stands { said } else { "" });
                    new.stretches.push(s);
                }
                done => new.add(s.run, said, done..said.len(), as_it_is(&s.fate)),
            }
        }
        (self.text, self.stretches) = (new.text, new.stretches);
        self.join_stretches();
    }

    /// Takes the letters out, in the order given; where they stood stays marked, unless they stay in this block.
    pub(crate) fn take(&mut self, runs: &[Run], to: Seat) -> Vec<Loose> {
        let mut out = Vec::new();
        for run in runs {
            for i in self.cut_out(*run, |f| matches!(f, Fate::Stands | Fate::Erased(_))) {
                let at = self.offset(i);
                let s = &mut self.stretches[i];
                let (text, stands) = match &mut s.fate {
                    Fate::Stands => (self.text.drain(at..at + s.run.len as usize).collect(), true),
                    Fate::Erased(text) => (std::mem::take(text), false),
                    Fate::Hidden(_) | Fate::Taken(_) => continue,
                };
                out.push(Loose { run: s.run, text, stands });
                s.fate = Fate::Taken(to);
            }
        }
        if to.block != self.id {
            self.join_stretches(); // else the marks go when the letters are put
        }
        out
    }

    /// Notes that letters typed behind `behind`, which was looked for here, stand in the block where that letter is now.
    pub(crate) fn mark(&mut self, behind: Stamp, run: Run, to: Seat) {
        let i = self.cut(self.point(Anchor::Behind(behind)));
        self.stretches.insert(i, Stretch { run, fate: Fate::Taken(to) });
        self.join_stretches();
    }

    fn join_stretches(&mut self) {
        self.stretches.retain(|s| s.run.len > 0);
        self.stretches.dedup_by(|b, a| {
            let in_a_row = a.run.first.plus(a.run.len) == b.run.first;
            let joined = in_a_row
                && match (&mut a.fate, &b.fate) {
                    (Fate::Stands, Fate::Stands) => true,
                    (Fate::Erased(x), Fate::Erased(y)) | (Fate::Hidden(x), Fate::Hidden(y)) => {
                        x.push_str(y);
                        true
                    }
                    (Fate::Taken(x), Fate::Taken(y)) => x == y,
                    _ => false,
                };
            if joined {
                a.run.len += b.run.len;
            }
            joined
        });
    }
}

/// A block on its way to be put together from its parts, the first one first.
struct Anew {
    text: String,
    stretches: Vec<Stretch>,
}

impl Anew {
    /// Behind all that is there: this part of a run that says `said`.
    fn add(&mut self, run: Run, said: &str, part: Range<usize>, to: fn(String) -> Fate) {
        if part.is_empty() {
            return;
        }
        let run = Run::new(run.first.plus(part.start as u32), part.len() as u32);
        let fate = to(said[part.clone()].to_owned());
        if fate == Fate::Stands {
            self.text.push_str(&said[part]);
        }
        self.stretches.push(Stretch { run, fate });
    }
}

fn stands(_: String) -> Fate {
    Fate::Stands
}
/// Of letters that are here or were erased: the same state, for a part of them.
fn as_it_is(fate: &Fate) -> fn(String) -> Fate {
    match fate {
        Fate::Erased(_) => Fate::Erased,
        Fate::Hidden(_) => Fate::Hidden,
        Fate::Stands | Fate::Taken(_) => stands,
    }
}

/// The next place from `at` on that is not inside of a character. A stretch ends with a whole one.
fn end_of_character(text: &str, at: usize) -> usize {
    (at..).find(|&n| text.is_char_boundary(n)).expect("a stretch ends with a whole character")
}

impl Loose {
    pub(crate) fn new(first: Stamp, text: &str) -> Self {
        Loose { run: Run::new(first, text.len() as u32), text: text.to_owned(), stands: true }
    }
}

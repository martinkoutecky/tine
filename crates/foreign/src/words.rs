//! Each word is decided once, whole (T7): what only one of the two has changed is as he has it; what both have, as we have it,
//! and beside it the other wording. Letters say where a word stands and whose it is, never what it is.
use crate::adopt::{Adopted, Exchanged};
use crate::line::{Letter, Line, text_of, words_of};
use page::{is_word, parts};
use rules::{BlockId, Stamp, Stamps};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// A block of the page as it is now.
pub(crate) struct Now {
    pub(crate) line: Line,
    pub(crate) is_here: bool,
    pub(crate) words: Vec<Word>,
}

/// A word of the page, a blank or a sign; or letters that are only remembered.
#[derive(Clone, Default)]
pub(crate) struct Word {
    pub(crate) letters: Vec<Letter>,
    /// The words he had read of which it has letters, or in whose place it was typed.
    of: Vec<usize>,
}

impl Word {
    pub(crate) fn text(&self) -> String {
        text_of(&self.letters)
    }
    pub(crate) fn stands(&self) -> bool {
        self.letters.iter().any(|l| l.stands)
    }
    /// He had not seen it.
    pub(crate) fn is_new(&self) -> bool {
        self.of.is_empty()
    }
}

/// Which word of which block of the page.
pub(crate) type At = (usize, usize);

/// What he had read.
pub(crate) struct Read {
    words: Vec<ReadWord>,
    of: HashMap<Stamp, usize>,
}

struct ReadWord {
    block: BlockId,
    text: String,
}

impl Read {
    pub(crate) fn of(row: &[Line]) -> Self {
        let mut read = Read { words: vec![], of: HashMap::new() };
        for line in row {
            words_of(&line.letters).iter().for_each(|w| read.add(line.id, w));
        }
        read
    }

    fn add(&mut self, block: BlockId, word: &[Letter]) {
        self.of.extend(word.iter().map(|l| (l.stamp, self.words.len())));
        self.words.push(ReadWord { block, text: text_of(word) });
    }

    pub(crate) fn holds(&self, letter: Stamp) -> bool {
        self.of.contains_key(&letter)
    }

    /// Had he seen it in this block?
    pub(crate) fn is_of(&self, word: &Word, block: BlockId) -> bool {
        word.of.iter().any(|i| self.words[*i].block == block)
    }

    /// The words of a block of the page. A word that was typed in the place of one he had read is that word, changed.
    pub(crate) fn words_of(&self, line: &Line) -> Vec<Word> {
        let words = self.with_what_went(line);
        let stands: HashSet<usize> = words.iter().filter(|w| w.stands()).flat_map(|w| &w.of).copied().collect();
        let is_exchanged = |w: &Word| {
            let is_whole = |i: &usize| is_word(&self.words[*i].text) && !stands.contains(i);
            !w.stands() && w.of.iter().any(is_whole)
        };
        // is the first of the two a part of the second, or changed into it?
        let belongs = |went: &Word, to: &Word| {
            !went.stands()
                && to.stands()
                && (went.of.iter().any(|i| to.of.contains(i))
                    || to.is_new() && is_exchanged(went) && is_word(&to.text()))
        };
        let mut together: Vec<Word> = Vec::with_capacity(words.len());
        for word in words {
            match together.last_mut() {
                Some(last) if belongs(&word, last) || belongs(last, &word) => {
                    last.letters.extend(word.letters);
                    last.of.extend(word.of);
                    last.of.sort_unstable();
                    last.of.dedup();
                }
                _ => together.push(word),
            }
        }
        together
    }

    /// Letters that went, and stand within no word, are apart: each word he had read by itself.
    fn with_what_went(&self, line: &Line) -> Vec<Word> {
        let parts = parts(&line.text());
        let mut parts = parts.iter().peekable();
        let mut words: Vec<Word> = Vec::new();
        let mut at = 0;
        for letter in &line.letters {
            let of = self.of.get(&letter.stamp).copied();
            while parts.next_if(|p| p.end <= at).is_some() {}
            let is_within = parts.peek().is_some_and(|p| p.start < at);
            // what was typed and taken away without his seeing it parts nothing, but a line of ours that may come again
            let goes_on = |w: &Word| of.is_none() && letter.byte != b'\n' || !w.stands() && w.of.first() == of.as_ref();
            let is_new = if letter.stands { !is_within } else { !is_within && !words.last().is_some_and(goes_on) };
            if is_new {
                words.push(Word::default());
            }
            let word = words.last_mut().expect("just made");
            word.letters.push(*letter);
            if let Some(of) = of.filter(|of| !word.of.contains(of)) {
                word.of.push(of);
            }
            at += usize::from(letter.stands);
        }
        words
    }
}

/// A line of his file.
pub(crate) struct His {
    pub(crate) items: Vec<Item>,
    /// Its letters, with the stamps they have on the page.
    pub(crate) line: Line,
}

#[derive(Clone)]
pub(crate) enum Item {
    /// This word of the page.
    At(At),
    /// Words he has written.
    New(Vec<Letter>),
    /// He had read it, and the page knows nothing of it any more.
    Forgotten(Vec<Letter>),
}

/// A word he had read, on the page.
#[derive(PartialEq, Eq)]
enum Fate {
    Same,
    Changed,
    /// We have taken it away.
    Gone,
    /// Nothing is remembered of it.
    Unknown,
}

/// Decides each word, and leaves in `now` what the page is to have.
pub(crate) struct Deciding<'a> {
    pub(crate) now: &'a mut Vec<Now>,
    pub(crate) at: &'a HashMap<BlockId, usize>,
    pub(crate) read: &'a Read,
    /// The words of the page that have letters of a word he had read.
    places: Vec<Vec<At>>,
}

pub(crate) type Clashes = BTreeMap<BlockId, BlockId>;

/// Words of his line that stand together for words he had read; or new ones.
struct Group {
    of: Vec<usize>,
    letters: Vec<Letter>,
    /// He has put them in the place of others.
    is_exchanged: bool,
}

impl<'a> Deciding<'a> {
    pub(crate) fn of(now: &'a mut Vec<Now>, at: &'a HashMap<BlockId, usize>, read: &'a Read) -> Self {
        let mut places = vec![vec![]; read.words.len()];
        for (b, block) in now.iter().enumerate() {
            for (w, word) in block.words.iter().enumerate() {
                word.of.iter().for_each(|i| places[*i].push((b, w)));
            }
        }
        Deciding { now, at, read, places }
    }

    fn word(&self, at: At) -> &Word {
        &self.now[at.0].words[at.1]
    }

    fn fate(&self, read: usize) -> Fate {
        let stand: Vec<&Word> = self.places[read].iter().map(|at| self.word(*at)).filter(|w| w.stands()).collect();
        match stand[..] {
            [word] if word.of == [read] && word.text() == self.read.words[read].text => Fate::Same,
            [] if self.places[read].is_empty() => Fate::Unknown,
            [] => Fate::Gone,
            _ => Fate::Changed,
        }
    }

    /// `stay`: blocks whose words stay though he has none of them. Gives his lines, and which of them are a second wording, each
    /// with the block of ours that is the first.
    pub(crate) fn decide(
        mut self,
        adopted: Adopted,
        stay: &BTreeSet<BlockId>,
        stamps: &mut Stamps,
    ) -> (Vec<His>, Clashes) {
        let Adopted { row, exchanged } = adopted;
        let twins = self.twins(&row);
        let mut groups: Vec<Vec<Group>> = row
            .iter()
            .enumerate()
            .map(|(i, line)| self.groups(line, &exchanged.iter().filter(|e| e.line == i).collect::<Vec<_>>()))
            .collect();
        let of_twins: HashSet<usize> = twins.iter().flatten().copied().collect();
        let there = self.leave_to_twins(&of_twins);
        let others = groups.iter_mut().zip(&twins).filter(|(_, twin)| twin.is_none()).flat_map(|(g, _)| g);
        for group in others.filter(|g| !g.of.is_empty() && g.of.iter().all(|i| there.contains(i))) {
            group.of.clear();
            if !group.is_exchanged {
                let first = stamps.take(group.letters.len()).first;
                (0..).zip(&mut group.letters).for_each(|(i, l)| l.stamp = first.plus(i));
            }
        }
        let of_groups = || groups.iter().zip(&twins).filter(|(_, twin)| twin.is_none()).map(|(g, _)| g);
        let clashes: Clashes = row
            .iter()
            .zip(&groups)
            .zip(&twins)
            .filter(|(_, twin)| twin.is_none())
            .filter_map(|((line, groups), _)| Some((line.id, groups.iter().find_map(|g| self.clashes(line.id, g))?)))
            .collect();
        let shown: HashSet<usize> = of_groups().flatten().flat_map(|g| &g.of).copied().collect();
        self.take_away(&shown, |block, b| {
            stay.contains(&block) || clashes.contains_key(&block) || of_twins.contains(&b)
        });
        let mut his = Vec::with_capacity(row.len());
        for ((line, groups), twin) in row.into_iter().zip(groups).zip(twins) {
            his.push(if let Some(b) = twin {
                let words = 0..self.now[b].words.len();
                let ours = &self.now[b].line;
                let letters = ours.letters.iter().filter(|l| l.stands).copied().collect();
                let items = words.map(|w| Item::At((b, w))).collect();
                His { items, line: Line { id: ours.id, depth: line.depth, letters } }
            } else if clashes.contains_key(&line.id) {
                His { items: vec![], line }
            } else {
                self.settle(line, groups)
            });
        }
        (his, clashes)
    }

    /// The block of the page that has the same text as a line of his, if that is its block, or one he had not seen there, or
    /// had seen empty.
    fn twins(&self, row: &[Line]) -> Vec<Option<usize>> {
        let with_ink = || self.read.words.iter().filter(|w| !w.text.trim().is_empty());
        let of_block: HashSet<BlockId> = with_ink().map(|w| w.block).collect();
        let is_blank = |read: &usize| self.read.words[*read].text.trim().is_empty();
        let is_new = |b: &usize| {
            let block = &self.now[*b];
            let has_nothing_read = |w: &Word| w.of.iter().all(is_blank);
            block.is_here && !of_block.contains(&block.line.id) && block.words.iter().all(has_nothing_read)
        };
        // a line that is gone here parts nothing
        let here = |l: &Line| self.at.get(&l.id).copied().filter(|b| self.now[*b].is_here);
        let his: HashSet<usize> = row.iter().filter_map(here).collect();
        let mut used = HashSet::new();
        let mut behind = 0;
        let mut twins = Vec::with_capacity(row.len());
        for line in row {
            let text = line.text();
            let is_twin = |b: &usize| self.now[*b].is_here && self.now[*b].line.text() == text;
            let twin = match self.at.get(&line.id) {
                Some(b) => Some(*b).filter(is_twin),
                None if text.trim().is_empty() => None,
                None => {
                    let between = (behind + 1..self.now.len()).take_while(|b| !his.contains(b));
                    between.filter(is_new).filter(|b| !used.contains(b)).find(is_twin)
                }
            };
            used.extend(twin);
            behind = twin.or(here(line)).unwrap_or(behind);
            twins.push(twin);
        }
        twins
    }

    /// What stands in a block that he has whole is there; in another line of his it is a word he has written, and so is one that
    /// we have changed there since he read it. Answers with the words he had read that stand only there.
    fn leave_to_twins(&mut self, of_twins: &HashSet<usize>) -> HashSet<usize> {
        let mut there = HashSet::new();
        for (i, places) in self.places.iter_mut().enumerate().filter(|(_, places)| !places.is_empty()) {
            places.retain(|(b, w)| !of_twins.contains(b) || !self.now[*b].words[*w].stands());
            there.extend(places.is_empty().then_some(i));
        }
        there
    }

    /// His line, word by word.
    fn groups(&self, line: &Line, exchanged: &[&Exchanged]) -> Vec<Group> {
        let mut groups = Vec::new();
        let mut rest = &line.letters[..];
        while let Some(first) = rest.first() {
            let begins = |e: &&Exchanged| e.new.first().map(|l| l.stamp) == Some(first.stamp);
            if let Some(e) = exchanged.iter().copied().find(begins) {
                let mut of: Vec<usize> = e.old.iter().filter_map(|l| self.read.of.get(&l.stamp).copied()).collect();
                of.dedup();
                groups.push(Group { of, letters: e.new.clone(), is_exchanged: true });
                rest = &rest[e.new.len()..];
                continue;
            }
            let to =
                rest.iter().position(|l| exchanged.iter().any(|e| e.new[0].stamp == l.stamp)).unwrap_or(rest.len());
            for word in words_of(&rest[..to]) {
                let of = self.read.of.get(&word[0].stamp).copied();
                groups.push(Group { of: of.into_iter().collect(), letters: word, is_exchanged: false });
            }
            rest = &rest[to..];
        }
        groups
    }

    fn fates(&self, group: &Group) -> Vec<Fate> {
        let is_ink = |i: &&usize| !self.read.words[**i].text.trim().is_empty();
        let ink = group.of.iter().filter(is_ink);
        ink.map(|i| self.fate(*i)).collect()
    }

    /// The block with our wording, if both have changed it, and not alike: his line, or the one we have joined it to.
    fn clashes(&self, line: BlockId, group: &Group) -> Option<BlockId> {
        let is_changed = group.is_exchanged && self.fates(group).contains(&Fate::Changed);
        if !is_changed || self.alike(group).is_some() {
            return None;
        }
        let ours = &self.now[self.first_place(group)?.0];
        let is_joined = || self.at.get(&line).is_some_and(|b| !self.now[*b].is_here);
        (ours.is_here && (ours.line.id == line || is_joined())).then_some(ours.line.id)
    }

    /// Where the first of its words stands, or is remembered.
    fn first_place(&self, group: &Group) -> Option<At> {
        let places = || group.of.iter().flat_map(|i| &self.places[*i]).copied();
        places().find(|at| self.word(*at).stands()).or_else(|| places().next())
    }

    /// The words of ours in this place, if they say the same as his.
    fn alike(&self, group: &Group) -> Option<Vec<At>> {
        let places = || group.of.iter().flat_map(|i| &self.places[*i]).filter(|at| self.word(**at).stands());
        let (first, last) = (*places().min()?, *places().max()?);
        let all: Vec<At> = (first.1..=last.1).map(|w| (first.0, w)).collect();
        let text = |all: &[At]| all.iter().map(|at| self.word(*at).text()).collect::<String>();
        (first.0 == last.0 && text(&all) == text_of(&group.letters)).then_some(all)
    }

    /// What he has removed goes, if we have not changed it.
    fn take_away(&mut self, shown: &HashSet<usize>, stays: impl Fn(BlockId, usize) -> bool) {
        for (i, word) in self.read.words.iter().enumerate().filter(|(i, _)| !shown.contains(i)) {
            if self.fate(i) == Fate::Same {
                for (b, w) in self.places[i].clone() {
                    if !stays(word.block, b) {
                        self.now[b].words[w].letters.iter_mut().for_each(|l| l.stands = false);
                    }
                }
            }
        }
    }

    fn settle(&mut self, line: Line, groups: Vec<Group>) -> His {
        let mut items: Vec<Item> = Vec::new();
        let mut letters: Vec<Letter> = Vec::new();
        for group in groups {
            let Some(at) = self.first_place(&group) else {
                letters.extend(&group.letters);
                // had he read it, then we have taken it away, and it is forgotten
                let is_gone = !group.is_exchanged && !group.of.is_empty() && self.at.contains_key(&line.id);
                let of_page = |l: &Letter| Letter { stands: !is_gone, ..*l };
                let word = group.letters.iter().map(of_page).collect();
                items.push(if group.of.is_empty() { Item::New(word) } else { Item::Forgotten(word) });
                continue;
            };
            let fates = self.fates(&group);
            if !group.is_exchanged {
                letters.extend(&group.letters);
                items.push(Item::At(at));
                continue;
            }
            if let Some(ours) = self.alike(&group) {
                letters.extend(ours.iter().flat_map(|at| &self.word(*at).letters).filter(|l| l.stands));
                items.extend(ours.into_iter().map(Item::At));
            } else if fates.contains(&Fate::Changed) {
                // ours stands in another block now, or is gone with its block: his is a word of its own
                letters.extend(&group.letters);
                items.push(Item::New(group.letters));
            } else {
                letters.extend(&group.letters);
                self.put(at, &group);
                items.push(Item::At(at));
            }
        }
        His { items, line: Line { letters, ..line } }
    }

    /// His word stands in the place of ours.
    fn put(&mut self, at: At, group: &Group) {
        let new: HashSet<Stamp> = group.letters.iter().map(|l| l.stamp).collect();
        let mut letters = group.letters.clone();
        let places: BTreeSet<At> = group.of.iter().flat_map(|i| &self.places[*i]).copied().collect();
        for (b, w) in places {
            let went = std::mem::take(&mut self.now[b].words[w].letters);
            letters.extend(went.into_iter().filter(|l| !new.contains(&l.stamp)).map(|l| Letter { stands: false, ..l }));
        }
        self.now[at.0].words[at.1].letters = letters;
    }
}

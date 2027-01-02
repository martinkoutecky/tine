//! His blocks and letters under the stamps they had in the version he had read (R1, T7).
use crate::line::{Letter, Line, Piece, pieces};
use crate::matching::{Difference, common_by, common_from_the_end, differences};
use page::State;
use rules::{Block, BlockId, Stamp};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::sync::Arc;

/// The row of a later version, with the stamps its letters had in the version before it (R1).
pub fn adopt(before: &[Arc<Block>], row: &[Arc<Block>]) -> Vec<Arc<Block>> {
    adopted(before, row).row.iter().map(Line::block).collect()
}

pub(crate) struct Adopted {
    pub(crate) row: Vec<Line>,
    pub(crate) exchanged: Vec<Exchanged>,
}

/// A piece of a line that stands in place of another one. It has none of its letters, however much alike the two are: whoever
/// still names a letter of the old word, in a wish that is on its way, would else erase a part of the new one, or write into it.
pub(crate) struct Exchanged {
    /// The number of the line it stands in now.
    pub(crate) line: usize,
    pub(crate) old: Vec<Letter>,
    pub(crate) new: Vec<Letter>,
}

/// Two texts laid side by side: whole blocks first, then the words of blocks that differ.
struct Compared<'a> {
    old: Vec<&'a str>,
    new: Vec<&'a str>,
    /// Blocks with the same text, in their order.
    same: Vec<(usize, usize)>,
    /// Others with the same text.
    moved: Vec<(usize, usize)>,
    /// The words of blocks that differ: of those between two that are the same, and of each that he has moved and changed.
    changed: Vec<Changed>,
    moved_and_changed: Vec<(usize, usize)>,
}

struct Changed {
    old: Vec<Piece>,
    new: Vec<Piece>,
    differences: Vec<Difference>,
}

/// So that equal texts have equal numbers.
#[derive(Default)]
struct Numbers<'a>(HashMap<&'a str, u32>);

impl<'a> Numbers<'a> {
    fn of(&mut self, texts: impl Iterator<Item = &'a str>) -> Vec<u32> {
        let mut number = |text| {
            let next = self.0.len() as u32;
            *self.0.entry(text).or_insert(next)
        };
        texts.map(&mut number).collect()
    }
}

fn compare<'a>(old: &'a [Arc<Block>], new: &'a [Arc<Block>]) -> Compared<'a> {
    let texts = |row: &'a [Arc<Block>]| row.iter().map(|b| b.text()).collect::<Vec<&str>>();
    let (old, new) = (texts(old), texts(new));
    let mut numbers = Numbers::default();
    let (a, b) = (numbers.of(old.iter().copied()), numbers.of(new.iter().copied()));
    // the head stays the head, whatever stands in it
    let blocks = common_from_the_end(&a[1..], &b[1..], |i| !old[i + 1].trim().is_empty());
    let mut same: Vec<_> = blocks.iter().flat_map(|c| (1..=c.len).map(|i| (c.old + i, c.new + i))).collect();
    let lines = |part: Range<usize>| (part.start + 1..part.end + 1).collect::<Vec<usize>>();
    let between = differences(&blocks, a.len() - 1, b.len() - 1).into_iter();
    let mut groups: Vec<_> = between.map(|d| (lines(d.old), lines(d.new))).collect();
    let all_went = new[0].trim().is_empty();
    if a[0] == b[0] {
        same.insert(0, (0, 0))
    } else if let Some((gone, come)) = groups.first_mut().filter(|(_, come)| all_went && come.first() == Some(&1)) {
        // he has put a bullet above it: then it is a part of that block
        gone.insert(0, 0);
        come.insert(0, 0);
    } else {
        groups.insert(0, (vec![0], vec![0]))
    }
    let moved = moved(&old, &new, &groups);
    without(&mut groups, &moved);
    let moved_and_changed = moved_and_changed(&old, &new, &groups);
    without(&mut groups, &moved_and_changed);
    groups.extend(moved_and_changed.iter().map(|(i, j)| (vec![*i], vec![*j])));
    let changed = groups.iter().map(|(x, y)| changed(&old, &new, x, y)).collect();
    Compared { old, new, same, moved, changed, moved_and_changed }
}

/// Lines that stand between two that are the same, in the old text and in the new one.
type Group = (Vec<usize>, Vec<usize>);

fn without(groups: &mut [Group], pairs: &[(usize, usize)]) {
    let (gone, come): (HashSet<usize>, HashSet<usize>) = pairs.iter().copied().unzip();
    for (old, new) in groups {
        old.retain(|l| !gone.contains(l));
        new.retain(|l| !come.contains(l));
    }
}

fn changed(old: &[&str], new: &[&str], a: &[usize], b: &[usize]) -> Changed {
    let (a, b) = (pieces(old, a), pieces(new, b));
    let mut numbers = Numbers::default();
    let x = numbers.of(a.iter().map(|p| &old[p.line][p.part.clone()]));
    let y = numbers.of(b.iter().map(|p| &new[p.line][p.part.clone()]));
    let differences =
        differences(&common_by(&x, &y, |i| !old[a[i].line][a[i].part.clone()].trim().is_empty()), a.len(), b.len());
    Changed { old: a, new: b, differences }
}

/// How far two texts are apart: the letters one has to take away and put in to make one of the other, without blanks; and if
/// that is equal, the beginnings of blocks, and the blocks that stand deeper or less deep; then the blanks. A block that was
/// moved has only its beginning away and in.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Distance {
    letters: usize,
    blocks: usize,
    blanks: usize,
}

/// `stands`: the blocks of the last version. One that we have taken away since is not moved but written anew, and all of it
/// counts: whoever writes it at another place wants it there. So does one that is changed as well: it may be another. And one
/// that we have taken away is not reworded by a line with none of its words, however alike they are: that is a new one.
pub(crate) fn distance(old: &[Arc<Block>], new: &[Arc<Block>], stands: &HashSet<BlockId>) -> Distance {
    let compared = compare(old, new);
    let ink = |texts: &[&str], pieces: &[Piece]| -> Vec<char> {
        let text = pieces.iter().flat_map(|p| texts[p.line][p.part.clone()].chars());
        text.filter(|c| !c.is_whitespace()).collect()
    };
    let blanks = |texts: &[&str], pieces: &[Piece]| -> usize {
        pieces.iter().filter(|p| !p.is_beginning() && texts[p.line][p.part.clone()].trim().is_empty()).count()
    };
    let mut distance = Distance { letters: 0, blocks: 0, blanks: 0 };
    for changed in &compared.changed {
        let has_word = |p: &&Piece| compared.old[p.line][p.part.clone()].contains(char::is_alphanumeric);
        let mut kept: Vec<&Piece> = Vec::new();
        let mut from = 0;
        for d in &changed.differences {
            kept.extend(&changed.old[from..d.old.start]);
            from = d.old.end;
        }
        kept.extend(&changed.old[from..]);
        let with_a_word: HashSet<usize> = kept.into_iter().filter(has_word).map(|p| p.line).collect();
        let is_gone = |p: &Piece| !stands.contains(&old[p.line].id) && !with_a_word.contains(&p.line);
        for d in &changed.differences {
            let (went, came) = (&changed.old[d.old.clone()], &changed.new[d.new.clone()]);
            let (x, y) = (ink(&compared.old, went), ink(&compared.new, came));
            let (start, end) = if went.iter().filter(has_word).all(is_gone) { (0, 0) } else { common_ends(&x, &y) };
            distance.letters += x.len() + y.len() - 2 * (start + end);
            distance.blocks += went.iter().chain(came).filter(|p| p.is_beginning()).count();
            distance.blanks += blanks(&compared.old, went) + blanks(&compared.new, came);
        }
    }
    let moved = compared.moved.iter().map(|(i, _)| (i, false));
    for (i, is_changed) in moved.chain(compared.moved_and_changed.iter().map(|(i, _)| (i, true))) {
        distance.blocks += 2;
        if is_changed || !stands.contains(&old[*i].id) {
            distance.letters += 2 * compared.old[*i].chars().filter(|c| !c.is_whitespace()).count();
        }
    }
    distance.blocks += compared.same.iter().filter(|(i, j)| old[*i].depth != new[*j].depth).count();
    distance
}

/// How many characters two words begin with alike, and end with alike.
fn common_ends(a: &[char], b: &[char]) -> (usize, usize) {
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let rest = a.len().min(b.len()) - start;
    let end = a.iter().rev().zip(b.iter().rev()).take(rest).take_while(|(x, y)| x == y).count();
    (start, end)
}

/// Where the letters of the new pieces of one group come from.
enum From {
    Same(usize),
    /// The beginning of a piece put in place of these.
    Exchanged(Range<usize>, Range<usize>),
    /// The piece of this group with this number, that has gone there.
    Moved(usize, usize),
    New,
}

pub(crate) fn adopted(old: &[Arc<Block>], new: &[Arc<Block>]) -> Adopted {
    let compared = compare(old, new);
    let (was, read): (Vec<Line>, Vec<Line>) =
        (old.iter().map(|b| Line::seen(b)).collect(), new.iter().map(|b| Line::seen(b)).collect());
    let mut row = read.clone();
    let mut exchanged = Vec::new();
    for (i, j) in compared.same.iter().chain(&compared.moved) {
        (row[*j].id, row[*j].letters) = (was[*i].id, was[*i].letters.clone());
    }
    let mut from: Vec<Vec<From>> = compared.changed.iter().map(|c| origins(c, &compared.new)).collect();
    find_moved_lines(&compared, &mut from);
    for (changed, from) in compared.changed.iter().zip(&from) {
        for (piece, _) in changed.new.iter().zip(from).filter(|(p, _)| p.is_beginning()) {
            row[piece.line].letters.clear();
        }
        let old_letters = |i: usize| &was[changed.old[i].line].letters[changed.old[i].part.clone()];
        let new_letters = |j: usize| &read[changed.new[j].line].letters[changed.new[j].part.clone()];
        for (j, (piece, from)) in changed.new.iter().zip(from).enumerate() {
            let line = &mut row[piece.line];
            match from {
                From::Same(i) if piece.is_beginning() => line.id = was[changed.old[*i].line].id,
                From::Same(i) => line.letters.extend(old_letters(*i)),
                From::Moved(group, i) => {
                    let piece = &compared.changed[*group].old[*i];
                    line.letters.extend(&was[piece.line].letters[piece.part.clone()]);
                }
                From::New => line.letters.extend(new_letters(j)),
                From::Exchanged(olds, news) => {
                    let before: Vec<Letter> = olds.clone().flat_map(old_letters).copied().collect();
                    let now: Vec<Letter> = news.clone().flat_map(new_letters).copied().collect();
                    line.letters.extend(&now);
                    exchanged.push(Exchanged { line: piece.line, old: before, new: now });
                }
            }
        }
    }
    exchanged.retain(|e| !e.old.is_empty());
    let mut adopted = Adopted { row, exchanged };
    adopted.leave_empty_ones(&was, &read);
    adopted
}

impl Adopted {
    /// An empty block is nobody's: what stands in its place is new, and so are the blanks that stood in it.
    fn leave_empty_ones(&mut self, was: &[Line], read: &[Line]) {
        let empty = || was.iter().filter(|l| !l.has_ink());
        let blocks: HashSet<BlockId> = empty().map(|l| l.id).collect();
        let blanks: HashSet<Stamp> = empty().flat_map(|l| &l.letters).map(|l| l.stamp).collect();
        let is_of_empty = |l: &Letter| blanks.contains(&l.stamp);
        for (i, (line, read)) in self.row.iter_mut().zip(read).enumerate().skip(1) {
            if line.has_ink() && blocks.contains(&line.id) {
                line.id = read.id;
                let both = line.letters.iter_mut().zip(&read.letters);
                both.filter(|(l, _)| is_of_empty(l)).for_each(|(l, read)| *l = *read);
                self.exchanged.retain(|e| e.line != i || !e.old.iter().all(is_of_empty));
            }
        }
    }
}

fn origins(changed: &Changed, texts: &[&str]) -> Vec<From> {
    let mut from: Vec<From> = Vec::with_capacity(changed.new.len());
    let mut at = 0;
    let end = Difference { old: changed.old.len()..changed.old.len(), new: changed.new.len()..changed.new.len() };
    for d in changed.differences.iter().chain([&end]) {
        while from.len() < d.new.start {
            from.push(From::Same(at));
            at += 1;
        }
        at = d.old.end;
        // only up to the end of the line
        let up_to = |pieces: &[Piece], part: &Range<usize>| {
            part.clone().find(|i| pieces[*i].is_beginning()).unwrap_or(part.end)
        };
        let (olds, mut news) = (d.old.start..up_to(&changed.old, &d.old), d.new.start..up_to(&changed.new, &d.new));
        // the blank where he has joined the next block to this one is none of the word he has changed before it
        let is_blank = |p: &Piece| !p.is_beginning() && texts[p.line][p.part.clone()].trim().is_empty();
        while olds.end < d.old.end && !news.is_empty() && is_blank(&changed.new[news.end - 1]) {
            news.end -= 1;
        }
        if olds.is_empty() || news.is_empty() {
            from.extend(d.new.clone().map(|_| From::New));
        } else {
            // the pieces behind the first come with it
            from.push(From::Exchanged(olds, news.clone()));
            from.extend(news.clone().skip(1).map(|j| From::Exchanged(0..0, j..j)));
            from.extend((news.end..d.new.end).map(|_| From::New));
        }
    }
    from
}

/// A line of a block, as a property is one, that has gone and stands word for word in another block, or elsewhere in this one,
/// if he had read both blocks and left them: a line that comes with a new block is new.
fn find_moved_lines(compared: &Compared, from: &mut [Vec<From>]) {
    let text = |texts: &[&str], pieces: &[Piece]| -> String {
        pieces.iter().map(|p| &texts[p.line][p.part.clone()]).collect()
    };
    let mut gone: HashMap<String, VecDeque<(usize, usize)>> = HashMap::new();
    for (group, (changed, from)) in compared.changed.iter().zip(&*from).enumerate() {
        let stays = from.iter().flat_map(|f| match f {
            From::Same(i) => *i..*i + 1,
            From::Exchanged(olds, _) => olds.clone(),
            From::Moved(..) | From::New => 0..0,
        });
        let stays: HashSet<usize> = stays.collect();
        let blocks = lines_with_a_beginning(&changed.old, |i| stays.contains(&i));
        let is_free = |i: usize| !stays.contains(&i) && blocks.contains(&changed.old[i].line);
        for line in lines_behind_a_break(&compared.old, &changed.old, is_free) {
            let words = text(&compared.old, &changed.old[line.clone()]);
            gone.entry(words).or_default().push_back((group, line.start));
        }
    }
    for (changed, from) in compared.changed.iter().zip(from) {
        let blocks = lines_with_a_beginning(&changed.new, |j| matches!(from[j], From::Same(_)));
        let is_new = |j: usize| matches!(from[j], From::New) && blocks.contains(&changed.new[j].line);
        for line in lines_behind_a_break(&compared.new, &changed.new, is_new) {
            let words = text(&compared.new, &changed.new[line.clone()]);
            let Some((group, first)) = gone.get_mut(&words).and_then(VecDeque::pop_front) else { continue };
            for (n, j) in line.enumerate() {
                from[j] = From::Moved(group, first + n);
            }
        }
    }
}

fn lines_with_a_beginning(pieces: &[Piece], is_one: impl Fn(usize) -> bool) -> HashSet<usize> {
    pieces.iter().enumerate().filter(|(i, p)| p.is_beginning() && is_one(*i)).map(|(_, p)| p.line).collect()
}

/// The lines of blocks but the first, each with the break before it, that have words and consist of such pieces only.
fn lines_behind_a_break(texts: &[&str], pieces: &[Piece], is_one: impl Fn(usize) -> bool) -> Vec<Range<usize>> {
    let is_break = |p: &Piece| &texts[p.line][p.part.clone()] == "\n";
    let mut lines = Vec::new();
    let mut start = 0;
    for part in pieces.chunk_by(|_, b| !is_break(b) && !b.is_beginning()) {
        let line = start..start + part.len();
        start = line.end;
        let has_words = part.iter().any(|p| !texts[p.line][p.part.clone()].trim().is_empty());
        if is_break(&part[0]) && has_words && line.clone().all(&is_one) {
            lines.push(line);
        }
    }
    lines
}

/// Blocks gone from one place and standing at another, word for word.
fn moved(old: &[&str], new: &[&str], groups: &[Group]) -> Vec<(usize, usize)> {
    let mut gone: HashMap<&str, VecDeque<usize>> = HashMap::new();
    for line in groups.iter().flat_map(|(gone, _)| gone).filter(|l| **l > 0 && !old[**l].trim().is_empty()) {
        gone.entry(old[*line]).or_default().push_back(*line);
    }
    let come = groups.iter().flat_map(|(_, come)| come).filter(|l| **l > 0);
    come.filter_map(|line| Some((gone.get_mut(new[*line])?.pop_front()?, *line))).collect()
}

/// Blocks gone from one place and standing at another with other words beside theirs: more than half of the words of either
/// stand in the other, and nowhere else; and none in its old place. A state is no word: it would make one task of two.
fn moved_and_changed(old: &[&str], new: &[&str], groups: &[Group]) -> Vec<(usize, usize)> {
    let words = |text: &str| -> Vec<String> {
        let is_one = |w: &str| !w.trim().is_empty() && State::of_word(w).is_none();
        page::words(text).into_iter().map(|w| &text[w]).filter(|w| is_one(w)).map(str::to_owned).collect()
    };
    // the group and the line in which a word stands, if that is one only
    let places = |texts: &[&str], lines: &mut dyn Iterator<Item = (usize, usize)>| {
        let mut places: BTreeMap<String, Option<(usize, usize)>> = BTreeMap::new();
        for (group, line) in lines.filter(|(_, line)| *line > 0) {
            for word in words(texts[line]) {
                places.entry(word).and_modify(|p| *p = None).or_insert(Some((group, line)));
            }
        }
        places
    };
    let gone = places(old, &mut groups.iter().enumerate().flat_map(|(g, (gone, _))| gone.iter().map(move |l| (g, *l))));
    let come = places(new, &mut groups.iter().enumerate().flat_map(|(g, (_, come))| come.iter().map(move |l| (g, *l))));
    let mut shared: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut stays: (HashSet<usize>, HashSet<usize>) = Default::default();
    for (word, place) in &gone {
        let (Some((from, i)), Some(Some((to, j)))) = (place, come.get(word)) else { continue };
        if from == to {
            stays.0.insert(*i);
            stays.1.insert(*j);
        } else {
            *shared.entry((*i, *j)).or_default() += 1;
        }
    }
    let is_most = |((i, j), n): &((usize, usize), usize)| 2 * n > words(old[*i]).len().max(words(new[*j]).len());
    let (mut gone, mut come) = stays;
    let pairs = shared.into_iter().filter(is_most).map(|(pair, _)| pair);
    pairs.filter(|(i, j)| gone.insert(*i) && come.insert(*j)).collect()
}

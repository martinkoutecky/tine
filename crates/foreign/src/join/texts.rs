//! What each block says.
use super::Joining;
use crate::line::{Letter, text_of};
use crate::words::{At, Clashes, His, Item};
use page::parts;
use rules::{BlockId, Stamp, Stamps};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

impl Joining {
    /// The words of each block: in the file's order, and each word of the page that the file lacks, or that we have taken
    /// elsewhere, behind the one it stands behind; ours in front of his (R2).
    pub(super) fn texts(
        &self,
        his: &[His],
        stayed: &BTreeSet<BlockId>,
        clashes: &Clashes,
        stamps: &mut Stamps,
    ) -> HashMap<BlockId, Vec<Letter>> {
        let File { mut lines, settled, mut before, mut behind } = self.file(his, clashes);
        let mut loose: HashMap<Beside, Vec<Vec<Letter>>> = HashMap::new();
        for (b, block) in self.now.iter().enumerate() {
            let id = block.line.id;
            let has_place = lines.contains_key(&id) || stayed.contains(&id);
            let first = (0..block.words.len()).map(|w| (b, w)).find(|at| settled.contains(at));
            let mut place = first.filter(|_| !has_place).map_or(Beside::Start(id), Beside::Before);
            let mut his: Vec<Vec<Letter>> = vec![];
            let (mut ours_from, mut begins) = (0, true);
            for (w, word) in block.words.iter().enumerate() {
                if settled.contains(&(b, w)) {
                    put_his(loose.entry(place).or_default(), ours_from, begins, std::mem::take(&mut his));
                    let mut there =
                        |at, words: Option<Vec<_>>| loose.entry(at).or_default().extend(words.unwrap_or_default());
                    there(Beside::Before((b, w)), before.remove(&(b, w)));
                    there(Beside::Behind((b, w)), behind.remove(&(b, w)));
                    place = Beside::Behind((b, w));
                    (ours_from, begins) = (0, ends_line(&word.letters));
                    continue;
                }
                let there = loose.entry(place).or_default();
                if !word.is_new() {
                    put_his(there, ours_from, begins, std::mem::take(&mut his));
                }
                there.append(&mut before.remove(&(b, w)).unwrap_or_default());
                there.push(word.letters.clone());
                if !word.is_new() {
                    (ours_from, begins) = (there.len(), ends_line(&word.letters));
                }
                his.append(&mut behind.remove(&(b, w)).unwrap_or_default());
            }
            put_his(loose.entry(place).or_default(), ours_from, begins, his);
        }
        for block in &self.now {
            lines.entry(block.line.id).or_default();
        }
        let blanks = self.rows_of_blanks(his);
        let mut text = |(id, items): (BlockId, Vec<Item>)| {
            let mut words = loose.remove(&Beside::Start(id)).unwrap_or_default();
            let (mut ours_from, mut begins) = (0, true);
            let mut his = vec![];
            for item in items {
                match item {
                    Item::New(letters) | Item::Forgotten(letters) => his.push(letters),
                    Item::At(at) => {
                        put_his(&mut words, ours_from, begins, std::mem::take(&mut his));
                        words.append(&mut loose.remove(&Beside::Before(at)).unwrap_or_default());
                        words.push(self.now[at.0].words[at.1].letters.clone());
                        (ours_from, begins) = (words.len(), words.last().is_some_and(|w| ends_line(w)));
                        words.append(&mut loose.remove(&Beside::Behind(at)).unwrap_or_default());
                    }
                }
            }
            put_his(&mut words, ours_from, begins, his);
            (id, one_text(words, &blanks, stamps))
        };
        let mut texts = HashMap::new();
        for line in lines {
            texts.extend([text(line)]);
        }
        texts
    }

    fn rows_of_blanks(&self, his: &[His]) -> RowsOfBlanks {
        let mut rows = HashSet::new();
        for line in self.now.iter().map(|b| &b.line).chain(his.iter().map(|h| &h.line)) {
            let mut last: Option<&Letter> = None;
            for letter in line.letters.iter().filter(|l| l.stands) {
                if letter.is_blank() && last.is_none_or(Letter::is_blank) {
                    rows.insert((last.map(|l| l.stamp), Some(letter.stamp)));
                }
                last = Some(letter);
            }
            rows.extend(last.filter(|l| l.is_blank()).map(|l| (Some(l.stamp), None)));
        }
        rows
    }

    /// Where his text says that words are to stand.
    fn file(&self, his: &[His], clashes: &Clashes) -> File {
        let mut file = File::default();
        for His { items, line } in his {
            let words = file.lines.entry(line.id).or_default();
            if clashes.contains_key(&line.id) {
                continue; // ours stays as it is
            }
            // his new words go with the one they stand behind, or before, if all of the line has gone elsewhere
            let is_gone = self.is_gone_by_us_whole(line.id);
            let mut anchor = None;
            let mut waiting: Vec<Vec<Letter>> = vec![];
            for item in items {
                match (item, anchor) {
                    (Item::At(at), _) if self.is_moved_by_us(*at, line.id) => {
                        file.before.entry(*at).or_default().append(&mut waiting);
                        anchor = Some(*at);
                    }
                    (Item::New(letters), Some(anchor)) => file.behind.entry(anchor).or_default().push(letters.clone()),
                    (Item::New(letters), None) if is_gone && words.is_empty() => waiting.push(letters.clone()),
                    _ => {
                        words.extend(waiting.drain(..).map(Item::New));
                        anchor = None;
                        // If we erased the blank in "blue bird", all three parts of his line point to
                        // the same word on the page. Put it in the file's order only once.
                        if let Item::At(at) = item
                            && !file.settled.insert(*at)
                        {
                            continue;
                        }
                        words.push(item.clone());
                    }
                }
            }
            words.extend(waiting.into_iter().map(Item::New));
        }
        file
    }

    /// We have taken this word to another block since he saw it here. A line that never was a block of ours is his: words he
    /// adds to it stay there, if what he had put there is gone.
    fn is_moved_by_us(&self, word: At, line: BlockId) -> bool {
        let block = &self.now[word.0];
        let was_ours = block.words[word.1].stands() || self.block(line).is_some();
        block.line.id != line && was_ours && self.read.is_of(&block.words[word.1], line)
    }
}

/// Blanks that stand beside each other, or at the beginning or the end of a line, on the page or in his text.
type RowsOfBlanks = HashSet<(Option<Stamp>, Option<Stamp>)>;

/// His words behind ours, which begin at `ours_from`. But what he wrote in the line goes before a line break that we put in
/// there: a property of ours would else get his words, and hide them. Also if that is gone: Redo may bring it again. `begins`: the
/// place is where a line begins; then the whole lines of each go before what either has put in front of the next word.
fn put_his(words: &mut Vec<Vec<Letter>>, ours_from: usize, begins: bool, mut his: Vec<Vec<Letter>>) {
    let breaks = |word: &Vec<Letter>| text_of(word).contains('\n');
    if begins {
        let lines = |words: &[Vec<Letter>]| words.iter().rposition(breaks).map_or(0, |last| last + 1);
        let mut ours = words.split_off(ours_from);
        let (ours_rest, his_rest) = (ours.split_off(lines(&ours)), his.split_off(lines(&his)));
        words.extend([ours, his, ours_rest, his_rest].into_iter().flatten());
        return;
    }
    let ours = &words[ours_from..];
    let line = &ours[..ours.iter().position(breaks).unwrap_or(ours.len())];
    let said = line.iter().rposition(|w| w.iter().any(|l| l.stands)).map_or(0, |i| i + 1);
    let went = line[said..].iter().position(|w| w.iter().any(|l| l.byte == b'\n'));
    let at = ours_from + went.map_or(line.len(), |i| said + i);
    if at < words.len() {
        let below = his.split_off(his.iter().position(breaks).unwrap_or(his.len()));
        words.splice(at..at, his);
        his = below;
    }
    words.append(&mut his);
}

fn ends_line(word: &[Letter]) -> bool {
    word.last().is_some_and(|l| l.byte == b'\n')
}

/// The words one behind the other. Two that would run together get a blank between them, or the line end that stood there; of blanks that come together only
/// here, where something went, one stays. `rows`: those that stood together before.
fn one_text(words: Vec<Vec<Letter>>, rows: &RowsOfBlanks, stamps: &mut Stamps) -> Vec<Letter> {
    let mut all: Vec<Letter> = Vec::new();
    let mut last = String::new();
    for mut word in words {
        if let Some(blank) = word.iter().find(|l| l.stands).filter(|l| l.is_blank()) {
            let before = all.iter().rfind(|l| l.stands);
            if before.is_none_or(Letter::is_blank) && !rows.contains(&(before.map(|l| l.stamp), Some(blank.stamp))) {
                // his words may stand behind it
                word.iter_mut().filter(|l| l.stands).take_while(|l| l.is_blank()).for_each(|l| l.stands = false);
            }
        }
        let text = text_of(&word);
        if !text.is_empty() {
            let end = last.len();
            if end > 0 && parts(&format!("{last}{text}")).iter().any(|p| p.start < end && p.end > end) {
                let between = all.iter().rev().take_while(|l| !l.stands);
                let byte = if between.into_iter().any(|l| l.byte == b'\n') { b'\n' } else { b' ' };
                all.push(Letter { stamp: stamps.take(1).first, byte, stands: true });
            }
            last = text;
        }
        all.extend(word);
    }
    let at_the_end = |l: &&mut Letter| l.is_blank() && !rows.contains(&(Some(l.stamp), None));
    while let Some(blank) = all.iter_mut().rfind(|l| l.stands).filter(at_the_end) {
        blank.stands = false;
    }
    all
}

/// His text as it is to stand on the page.
#[derive(Default)]
struct File {
    lines: BTreeMap<BlockId, Vec<Item>>,
    settled: HashSet<At>,
    /// What he wrote beside words that we have taken elsewhere.
    before: HashMap<At, Vec<Vec<Letter>>>,
    behind: HashMap<At, Vec<Vec<Letter>>>,
}

/// Where a word goes that has no place in his text.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Beside {
    Start(BlockId),
    Before(At),
    Behind(At),
}

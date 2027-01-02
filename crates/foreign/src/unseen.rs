//! Words typed here that went, though the other program has not shown that it knew them (chapter 12). Asked of what stands in
//! the texts and in which order it came, never of a clock.
use crate::runs::RunSet;
use page::in_file;
use rules::{Block, Page, Run};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// What came new with each text of a file, in the order in which they stood there.
#[derive(Clone, Debug, Default)]
pub struct Arrived {
    steps: Vec<RunSet>,
    all: RunSet,
}

impl Arrived {
    pub fn add(&mut self, row: &[Arc<Block>]) {
        let row = RunSet::seen_in(row);
        let new = row.without(&self.all);
        if new.is_empty() {
            return;
        }
        self.all = self.all.with(&new);
        self.steps.push(new);
    }

    /// `his`: his text, with the letters he left. He had read up to the newest step of which it shows a word. Has a word gone
    /// that was typed here after that, and is not among the `kept`? If its words stand elsewhere on the page, none has. Gives
    /// those, and how often each has to stand on the page for all of them to be back.
    pub fn lost_unseen(
        &self,
        before: &Page,
        after: &Page,
        his: &[Arc<Block>],
        kept: &[String],
    ) -> BTreeMap<String, u32> {
        let files = before.id.0.writer();
        let (before, after) = (in_file(before), in_file(after));
        let his = RunSet::of(his.iter().filter(|b| b.is_here()).flat_map(|b| letters_of_words(b)).flat_map(|w| w.1));
        let shown = self.steps.iter().rposition(|step| step.meets_any(&his));
        let unseen = RunSet::all(&self.steps[shown.map_or(0, |i| i + 1)..]).filter(|l| l.writer() != files);
        let gone = unseen.without(&RunSet::seen_in(&after));
        if gone.is_empty() {
            return BTreeMap::new();
        }
        let letters = before.iter().flat_map(|block| letters_of_words(block));
        let gone = letters.filter(|(_, letters)| letters.iter().any(|run| gone.meets(*run)));
        fewer(&before, &after, kept, gone.map(|(word, _)| word))
    }
}

/// All words that went, whoever wrote them, and how often each has to stand on the page for all of them to be back.
pub fn went(before: &Page, after: &Page, kept: &[String]) -> BTreeMap<String, u32> {
    let (before, after) = (in_file(before), in_file(after));
    let stays: HashSet<_> = after.iter().map(Arc::as_ptr).collect();
    let changed = before.iter().filter(|b| !stays.contains(&Arc::as_ptr(b)));
    let mut words = changed.flat_map(|b| words_of(b.text())).peekable();
    if words.peek().is_none() {
        return BTreeMap::new();
    }
    fewer(&before, &after, kept, words)
}

/// Those of these words that stand less often on the page than before, and are not among the `kept`.
fn fewer<'a>(
    before: &[Arc<Block>],
    after: &[Arc<Block>],
    kept: &[String],
    words: impl Iterator<Item = &'a str>,
) -> BTreeMap<String, u32> {
    let (stood, stands) = (how_often(texts(before)), how_often(texts(after)));
    let is_kept = how_often(kept.iter().map(String::as_str));
    let of = |words: &HashMap<&str, u32>, word: &str| words.get(word).copied().unwrap_or_default();
    let needs = words.map(|word| (word, of(&stood, word).saturating_sub(of(&is_kept, word))));
    needs.filter(|(word, needs)| of(&stands, word) < *needs).map(|(word, n)| (word.to_owned(), n)).collect()
}

fn texts(row: &[Arc<Block>]) -> impl Iterator<Item = &str> {
    row.iter().map(|block| block.text())
}

/// Each but the blanks.
fn words_of(text: &str) -> impl Iterator<Item = &str> {
    page::words(text).into_iter().map(|w| &text[w]).filter(|word| !word.trim().is_empty())
}

/// How often each word stands in all of these.
pub fn how_often<'a>(texts: impl Iterator<Item = &'a str>) -> HashMap<&'a str, u32> {
    let mut all = HashMap::new();
    for text in texts {
        words_of(text).for_each(|word| *all.entry(word).or_default() += 1);
    }
    all
}

/// Each word but the blanks, with its letters.
fn letters_of_words(block: &Block) -> impl Iterator<Item = (&str, Vec<Run>)> {
    let words = page::words(block.text()).into_iter();
    words.map(|w| (&block.text()[w.clone()], block.letters(w))).filter(|(word, _)| !word.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rules::{BlockId, PageId, Stamp};

    /// Each letter by its writer, `0` the files.
    fn row(blocks: &[(u32, u32, &str)]) -> Vec<Arc<Block>> {
        let block = |(i, (writer, first, text)): (usize, &(u32, u32, &str))| {
            Arc::new(Block::new(BlockId(Stamp::new(9, i as u32)), 0, (*text).into(), Stamp::new(*writer, *first)))
        };
        blocks.iter().enumerate().map(block).collect()
    }
    fn is_lost(
        texts: &[&[(u32, u32, &str)]],
        his: &[(u32, u32, &str)],
        after: &[(u32, u32, &str)],
        kept: &[&str],
    ) -> bool {
        let page = |blocks| Page::of(PageId(Stamp::new(0, 0)), "a".into(), rules::Kind::Markdown, row(blocks));
        let mut arrived = Arrived::default();
        texts.iter().for_each(|text| arrived.add(&row(text)));
        let kept: Vec<String> = kept.iter().map(|k| (*k).to_owned()).collect();
        !arrived.lost_unseen(&page(texts.last().unwrap()), &page(after), &row(his), &kept).is_empty()
    }

    const OLD: (u32, u32, &str) = (0, 0, "old");
    const FIRST: (u32, u32, &str) = (2, 0, "first");
    const SECOND: (u32, u32, &str) = (2, 100, "second");
    const HIS: (u32, u32, &str) = (0, 100, "his");

    #[test]
    fn only_what_he_has_not_shown_to_know() {
        let texts: &[&[_]] = &[&[OLD], &[OLD, FIRST], &[OLD, FIRST, SECOND]];
        assert!(is_lost(texts, &[OLD], &[OLD], &[]), "a copy from before both");
        assert!(is_lost(texts, &[OLD, FIRST], &[OLD, FIRST], &[]), "from before the second");
        assert!(!is_lost(texts, &[OLD, SECOND], &[OLD, SECOND], &[]), "he knew both, and took one away");
        assert!(!is_lost(texts, &[OLD], &[OLD, FIRST, SECOND], &[]), "they were put back");
        assert!(!is_lost(texts, &[OLD], &[OLD], &["first", "second"]), "they are in the list of kept texts");
        assert!(is_lost(texts, &[OLD], &[OLD, SECOND], &[]), "only one was put back");
        assert!(
            !is_lost(texts, &[OLD, (0, 200, "first second")], &[OLD, (0, 200, "first second")], &[]),
            "he has them, too"
        );
    }

    /// What others wrote after it says that he knew it.
    #[test]
    fn a_later_word_of_another_program() {
        let texts: &[&[_]] = &[&[OLD], &[OLD, FIRST], &[OLD, FIRST, HIS]];
        assert!(!is_lost(texts, &[OLD, HIS], &[OLD, HIS], &[]));
        assert!(is_lost(texts, &[OLD], &[OLD], &[]));
        assert!(!is_lost(&[&[OLD], &[OLD, HIS]], &[OLD], &[OLD], &[]), "words of others are not his");
    }

    #[test]
    fn however_many_steps_ago() {
        let later: Vec<_> = (0..3000).map(|i| [OLD, FIRST, (2, 100 + 10 * i, "word")]).collect();
        let mut texts: Vec<&[_]> = vec![&[OLD], &[OLD, FIRST]];
        texts.extend(later.iter().map(|text| &text[..]));
        assert!(is_lost(&texts, &[OLD], &[OLD, later[2999][2]], &[]));
    }
}

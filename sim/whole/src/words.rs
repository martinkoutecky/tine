//! What has become of each word that was typed. Words look like `p379éz`: a writer, a number, a sample, `z`. A quarter of
//! those from windows have the same in signs that are neither letter nor digit, as such a text counts, too.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;

use acts::{Clip, Sender};
use calls::{Files, Rename};
use sim_world::Env;

use crate::GRAPH;

/// Shared by all windows of a run, and by all lives of the program.
#[derive(Clone, Default)]
pub struct Words(Rc<RefCell<Inside>>);

#[derive(Default)]
struct Inside {
    /// Those that somebody has written, or meant to. What reads like another one is made of pieces.
    all: Vec<String>,
    /// In this life, to its last letter.
    typed: BTreeSet<String>,
    /// It was in an entry of the log that is flushed, or in a file.
    safe: BTreeSet<String>,
    /// Somebody who saw it has taken it away, or its wish was refused.
    gone: BTreeSet<String>,
    /// Another program has written into their line.
    changed: BTreeSet<String>,
    /// And such a line has stood on both pages: it is two blocks now, which may come together on one page later (T7).
    apart: BTreeSet<String>,
    /// Files of pages that somebody has deleted.
    deleted: BTreeSet<String>,
    /// Another program has written into such a file: then everything in it comes back, beside what was written on the page
    /// meanwhile (S099). And what he has put on a page once more himself. How often.
    come_back: BTreeMap<String, usize>,
    /// A backup came back: what had gone from its page by then stands where it was, and once more where somebody still
    /// types on it, be it on another page or in the row that was deleted.
    restored: bool,
    /// One page has gone into the other.
    merged: bool,
    /// Files whose page may have got another name.
    left: BTreeSet<String>,
    /// Another program has made such a file again, with this word in it: it is a page of the old name, beside the renamed
    /// one (S099), and each of the two may go on to a third.
    again: BTreeSet<(String, String)>,
    /// He wrote into it while it was still there; if Tine has died in between, that is the same.
    before_it_went: BTreeSet<(String, String)>,
    lives: usize,
    /// Then a second version of another program may be heard of only after an act that was done on the first.
    log_refuses: bool,
    /// Beginnings of words: the row went away under the hand, or an Undo took the rest.
    begun: BTreeSet<String>,
    /// Single letters were refused, or taken back: what stands of their words can't be told from torn ones.
    is_loose: bool,
    /// The pieces of words that have stood on a page at some moment, while the rest was still to come.
    shown: BTreeSet<String>,
    /// Those of them that were put on a page once more, by a paste or as a kept text, and how often: who cut, or the page
    /// that went, had no more of the word then.
    copied: BTreeMap<String, usize>,
    /// What was cut last, and who has cut it.
    clipboard: Option<(String, Clip, Sender)>,
}

impl Words {
    /// The pages as they are at the beginning.
    pub(crate) fn stand_there(&self, env: &Env, path: &str, text: &str) {
        env.put(path, text);
        text.lines().for_each(|line| env.removed(line)); // not the lines count, but the words in them
        self.0.borrow_mut().all.extend(words_of(text));
        self.is_safe(env, text);
    }

    pub fn new_one(&self, sign: char) -> String {
        let mut inside = self.0.borrow_mut();
        // No two alike but for one letter: else one word made into another looks like a small change. And none ends like
        // the first ones, `s1z` to `s4z`: else a new line looks like a changed one (B23).
        static NUMBERS: std::sync::LazyLock<Vec<usize>> = std::sync::LazyLock::new(|| {
            (1..=1000).map(|n| n * 379 % 1000).filter(|n| !(1..=4).contains(&(n % 10))).collect()
        });
        // Whole samples (`sample`, q895zebraz) show within 120 runs of `a_cut_is_taken_back_though_it_was_pasted` that one Undo
        // can take half a word: when the steps of Undo are in order (the builder `rows`), they can stand here, too.
        let n = inside.all.len();
        let number = n / NUMBERS.len() * 1000 + NUMBERS[n % NUMBERS.len()];
        let word = if n % 4 == 3 && !['c', 'e'].contains(&sign) {
            in_signs(sign, number)
        } else {
            format!("{sign}{number:03}{}z", sample_of(sign, number))
        };
        inside.all.push(word.clone());
        word
    }

    /// From now on it must stand somewhere.
    pub fn is_safe(&self, env: &Env, text: &str) {
        let Inside { all, safe, gone, .. } = &mut *self.0.borrow_mut();
        for word in words_of(text) {
            if all.contains(&word) && !gone.contains(&word) && safe.insert(word.clone()) {
                env.wrote(&word);
            }
        }
    }

    /// It may go.
    pub fn is_gone(&self, env: &Env, text: &str) {
        for word in words_of(text) {
            env.removed(&word);
            self.0.borrow_mut().gone.insert(word);
        }
    }

    pub(crate) fn has_gone(&self, word: &str) -> bool {
        self.0.borrow().gone.contains(word)
    }

    /// The clipboard has them now.
    pub(crate) fn are_cut(&self, text: String, clip: Clip, by: Sender) {
        self.have_stood(&words_and_rests(&text).1); // in his window, if the page never had it between two messages
        self.0.borrow_mut().clipboard = Some((text, clip, by));
    }
    pub(crate) fn pasted(&self) -> Option<(String, Clip, Sender)> {
        self.0.borrow_mut().clipboard.take()
    }
    /// The pages before each message.
    pub(crate) fn have_stood(&self, rests: &str) {
        self.0.borrow_mut().shown.extend(pieces_of(rests));
    }
    /// Blocks come onto a page once more. A piece that never stood anywhere was torn on the way.
    pub(crate) fn are_put(&self, text: &str) {
        let Inside { shown, copied, .. } = &mut *self.0.borrow_mut();
        let (_, rests) = words_and_rests(text);
        let pieces = pieces_of(&rests).filter(|piece| shown.contains(piece));
        pieces.for_each(|piece| *copied.entry(piece).or_default() += 1);
    }
    /// They stood on a page when they were put there once more: a copy.
    pub(crate) fn stand_twice(&self, words: impl IntoIterator<Item = String>) {
        let come_back = &mut self.0.borrow_mut().come_back;
        words.into_iter().for_each(|word| *come_back.entry(word).or_default() += 1);
    }

    /// Letters that nobody took: what stands of their word is no word.
    pub fn is_refused(&self) {
        self.0.borrow_mut().is_loose = true;
    }

    /// The last letter of it was sent.
    pub(crate) fn is_typed(&self, word: &str) {
        self.0.borrow_mut().typed.insert(word.into());
    }

    /// The program before this one died; it may have taken only the beginning of a word.
    pub(crate) fn begins_a_life(&self) {
        let Inside { begun, all, safe, typed, lives, .. } = &mut *self.0.borrow_mut();
        for word in all.iter().filter(|w| !safe.contains(*w)) {
            begun.extend(prefixes(word));
        }
        typed.clear();
        *lives += 1;
    }

    /// Another program changes a file; it too writes only words, and no line counts as such.
    pub fn edit(&self, env: &Env, path: &str, edit: impl FnOnce(&str) -> String) {
        // Without a swap, what comes between Tine's last look and its rename is lost ("Where protection ends", 01).
        let mut swaps = true;
        env.set(GRAPH, |drive| swaps = drive.rename_swap);
        let is_in_the_gap = !swaps && !env.files(&format!("{GRAPH}/logseq/.tine-tmp")).is_empty();
        let is_there = env.text(path).is_some();
        env.edit_for_good(path, |old| {
            let new = edit(old);

            let lines = new.lines().filter(|line| !old.lines().any(|l| l == *line));
            self.0.borrow_mut().changed.extend(lines.flat_map(words_of));
            // What looks like a word and was there before may be pieces of two, side by side for a moment.
            let there = words_of(old);
            self.0.borrow_mut().all.extend(words_of(&new).into_iter().filter(|w| !there.contains(w)));
            new
        });
        let text = env.text(path).unwrap_or_default();
        self.is_written(path, is_there, &text);
        text.lines().for_each(|line| env.removed(line));
        if !is_in_the_gap {
            self.is_safe(env, &text);
        }
    }

    /// Another program deletes a file: that takes away none of its words.
    pub fn deletes(&self, env: &Env, path: &str) {
        drop(env.remove(Path::new(path)));
    }

    /// Another program saves a whole file, as most do: a new one renamed over the old. What it does not hold any more is
    /// not taken away by that.
    pub fn saves(&self, env: &Env, path: &str, text: &str) {
        self.is_written(path, env.text(path).is_some(), text);
        if self.0.borrow().log_refuses {
            let old = env.text(path).unwrap_or_default();
            let lines = text.lines().filter(|line| !old.lines().any(|l| l == *line));
            self.0.borrow_mut().changed.extend(lines.flat_map(words_of));
        }
        let new = format!("{path}.new");
        env.put(&new, text);
        text.lines().for_each(|line| env.removed(line));
        if env.rename(Path::new(&new), Path::new(path), Rename::Over).is_ok() {
            self.is_safe(env, text);
        }
    }

    pub(crate) fn is_deleted(&self, path: String) {
        self.0.borrow_mut().deleted.insert(path);
    }

    /// At some time.
    pub fn log_refuses(&self) {
        self.0.borrow_mut().log_refuses = true;
    }

    pub(crate) fn is_merged(&self) {
        self.0.borrow_mut().merged = true;
    }
    pub(crate) fn is_restored(&self) {
        self.0.borrow_mut().restored = true;
    }

    pub(crate) fn gets_another_name(&self, path: String) {
        self.0.borrow_mut().left.insert(path);
    }

    fn is_written(&self, path: &str, is_there: bool, text: &str) {
        let inside = &mut *self.0.borrow_mut();
        if inside.deleted.contains(path) || inside.left.contains(path) {
            // a word of which only the beginning was in the file is typed to its end elsewhere, or nowhere
            let (_, rests) = words_and_rests(text);
            inside.begun.extend(pieces_of(&rests));
        }
        if inside.deleted.contains(path) {
            words_of(text).into_iter().for_each(|word| _ = inside.come_back.entry(word).or_insert(1));
        }
        if inside.left.contains(path) {
            let to = if is_there { &mut inside.before_it_went } else { &mut inside.again };
            to.extend(words_of(text).into_iter().map(|word| (path.to_owned(), word)));
        }
    }

    /// Typed, neither refused nor taken away, and not safe.
    pub(crate) fn forgotten(&self) -> Vec<String> {
        let inside = self.0.borrow();
        inside.typed.iter().filter(|w| !inside.safe.contains(*w) && !inside.gone.contains(*w)).cloned().collect()
    }

    pub fn was_begun(&self, letters: &str) {
        self.0.borrow_mut().begun.insert(letters.trim_matches(' ').into());
    }

    /// The pages at some moment.
    pub(crate) fn are_seen(&self, pages: impl FnOnce() -> Vec<String>) {
        let Inside { changed, apart, .. } = &mut *self.0.borrow_mut();
        if changed.is_empty() {
            return;
        }
        let mut before = BTreeSet::new();
        for page in pages() {
            let here: BTreeSet<String> = words_of(&page).into_iter().collect();
            apart.extend(here.iter().filter(|w| before.contains(*w) && changed.contains(*w)).cloned());
            before.extend(here);
        }
    }

    /// The first that is on a page twice, or on both. What another program writes into a line that we have changed or moved
    /// may become a block of its own (T7). Then such a word may stand once on each page, or in two wordings on one: each
    /// says something that the other does not. What would stand on two pages stands on one if they were merged.
    pub(crate) fn doubled(&self, pages: &[(&str, String)]) -> Option<String> {
        let is_doubled = |word: &String| {
            let on = |text: &str| words_of(text).iter().filter(|w| *w == word).count();
            let on_each: Vec<usize> = pages.iter().map(|(_, text)| on(text)).collect();
            let is_once_on_each = on_each.iter().all(|n| *n < 2);
            let Inside { changed, apart, come_back, again, before_it_went, lives, restored, merged, .. } =
                &*self.0.borrow();
            let is_again = |path: &str| {
                let it = (path.to_owned(), word.clone());
                again.contains(&it) || *lives > 1 && before_it_went.contains(&it)
            };
            // such a page may have gone into the other one after that, with all it says
            let came_again = *merged && again.iter().chain(before_it_went).any(|(_, had)| had == word);
            let is_beside = came_again || is_once_on_each && pages.iter().any(|(path, _)| is_again(path));
            let may_be = changed.contains(word) && (is_once_on_each || *merged || are_wordings(word, pages));
            match on_each.iter().sum::<usize>() {
                // what a backup brought may stand beside what has come since
                n if n <= 1 + usize::from(*restored) + come_back.get(word).unwrap_or(&0) => false,
                2 => !may_be && !apart.contains(word) && !is_beside,
                _ => !may_be,
            }
        };
        self.standing().into_iter().find(is_doubled)
    }

    /// Those that must stand somewhere.
    pub fn standing(&self) -> Vec<String> {
        let inside = self.0.borrow();
        inside.safe.difference(&inside.gone).cloned().collect()
    }

    /// A piece that can only come from a torn word, or from two that were typed into each other. The beginning of a word may
    /// stand as often as it was copied before the rest came, if the whole word is safe, too.
    pub fn torn(&self, text: &str) -> Option<String> {
        let inside = self.0.borrow();
        let mut copied = inside.copied.clone();
        let mut is_known = |piece: &str| {
            let rest = without_marks(&words_and_rests(piece).1);
            if inside.is_loose || is_of(&rest, &inside.begun) || KEYS.contains(&piece) {
                return true;
            }
            let Some(times) = copied.get_mut(&rest).filter(|times| **times > 0) else { return false };
            *times -= 1;
            let whole = inside.safe.union(&inside.gone).flat_map(|w| prefixes(w));
            is_of(&rest, &whole.filter(|begins| rest.contains(begins)).chain(inside.begun.iter().cloned()).collect())
        };
        text.split(|c| !is_of_a_word(c)).find(|piece| !is_known(piece)).map(String::from)
    }
}

fn prefixes(word: &str) -> impl Iterator<Item = String> + '_ {
    word.char_indices().skip(1).map(|(i, _)| word[..i].to_owned())
}

/// Of another program and of a command: one word for Tine too, else the words of a window may come to stand within it.
fn sample_of(sign: char, number: usize) -> &'static str {
    if ['c', 'e'].contains(&sign) { sim_signs::token(number) } else { sim_signs::brief(number) }
}

/// The same word without a letter or digit.
fn in_signs(sign: char, mut number: usize) -> String {
    let owner = (sign as u8 - b'p') as usize;
    let mut digits = vec![];
    while digits.len() < 5 || number > 0 {
        digits.push(DIGITS[number % DIGITS.len()]);
        number /= DIGITS.len();
    }
    [OWNERS[owner]].into_iter().chain(digits).chain([END]).collect()
}
const OWNERS: [char; 4] = ['!', '?', '/', '@'];
const DIGITS: [char; 5] = ['.', ',', '%', '\'', '"'];
const END: char = ';';

/// A text falls into pieces at all else.
fn is_of_a_word(c: char) -> bool {
    !c.is_ascii() || c.is_ascii_alphanumeric() || DIGITS.contains(&c) || OWNERS.contains(&c) || c == END
}

/// The whole words in a text, also where two were joined side by side; and what is left between them.
pub(crate) fn words_and_rests(text: &str) -> (Vec<String>, String) {
    let (mut words, mut rests) = (vec![], String::new());
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let after = &rest[first.len_utf8()..];
        let (number, end) = if OWNERS.contains(&first) {
            (after.trim_start_matches(|c| DIGITS.contains(&c)), END)
        } else {
            (after.trim_start_matches(|c: char| c.is_ascii_digit()), 'z')
        };
        let is_first = first.is_ascii_lowercase() || OWNERS.contains(&first);
        let digits = &after[..after.len() - number.len()];
        // Only the initial one-digit words have no sample.
        let suffix = if end == 'z' && digits.len() > 1 {
            digits.parse().ok().and_then(|n| number.strip_prefix(sample_of(first, n)))
        } else {
            Some(number)
        };
        if is_first
            && !digits.is_empty()
            && let Some(next) = suffix.and_then(|s| s.strip_prefix(end))
        {
            rest = next;
            words.push(text[text.len() - after.len() - first.len_utf8()..text.len() - rest.len()].into());
        } else {
            rests.push(first);
            rest = after;
        }
    }
    (words, rests)
}

/// The second of these, piece by piece.
fn pieces_of(rests: &str) -> impl Iterator<Item = String> {
    rests.split(|c| !is_of_a_word(c)).filter(|r| !r.is_empty()).map(without_marks)
}
fn without_marks(piece: &str) -> String {
    MARKS.iter().fold(piece.into(), |rest: String, mark| rest.replace(mark, ""))
}

/// Does each line with this word hold something that no other line with it holds?
fn are_wordings(word: &str, pages: &[(&str, String)]) -> bool {
    let lines = pages.iter().flat_map(|(_, text)| text.lines());
    let said: Vec<BTreeSet<String>> = lines
        .map(words_and_rests)
        .filter(|(words, _)| words.iter().any(|w| w == word))
        .map(|(words, rests)| {
            let rests = rests.split(|c| !is_of_a_word(c)).filter(|r| !r.is_empty()).map(String::from);
            words.into_iter().chain(rests).collect()
        })
        .collect();
    let is_own = |(i, one): (usize, &BTreeSet<String>)| {
        said.iter().enumerate().all(|(k, other)| i == k || !one.is_subset(other))
    };
    said.iter().enumerate().all(is_own)
}

/// Nothing but such pieces, one behind the other.
fn is_of(text: &str, pieces: &BTreeSet<String>) -> bool {
    let is_rest = |n: usize| pieces.contains(&text[..n]) && is_of(&text[n..], pieces);
    text.is_empty() || text.char_indices().any(|(i, c)| is_rest(i + c.len_utf8()))
}

/// No piece of a word is in it.
pub(crate) fn is_whole(text: &str) -> bool {
    let mut pieces = text.split(|c| !is_of_a_word(c));
    pieces.all(|p| KEYS.contains(&p) || MARKS.contains(&p) || words_and_rests(p).1.is_empty())
}

pub fn words_of(text: &str) -> Vec<String> {
    words_and_rests(text).0
}

/// What the pages hold besides words; the letters are names of pages. Before a mark a word may stand of which a kill has left only the beginning.
const KEYS: [&str; 7] = ["collapsed", "true", "id", "a", "b", "c", "d"];
const MARKS: [&str; 4] = ["TODO", "DOING", "DONE", "LATER"];

#[test]
fn each_word_stays_distinct_and_its_beginnings_are_known() {
    let words = Words::default();
    let all: Vec<_> = (0..1300).map(|_| words.new_one('p')).collect();
    assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), all.len());
    assert_eq!(words_of(&all.concat()), all);
    words.begins_a_life();
    for word in &all {
        for prefix in prefixes(word) {
            assert_eq!(words.torn(&prefix), None);
        }
    }
}

#[test]
fn a_word_of_signs_is_a_word() {
    let word = in_signs('p', 379);
    assert!(!word.chars().any(char::is_alphanumeric));
    assert_eq!(words_of(&format!("- s1z{word}{word} e2z")), ["s1z", &word, &word, "e2z"]);
    assert!(is_whole(&format!("- {word}")) && !is_whole(&word[..word.len() - 1]));
}

#[test]
fn what_counts_as_doubled_and_as_torn() {
    let words = Words::default();
    let set = |all: &[&str]| all.iter().map(|w| w.to_string()).collect::<BTreeSet<_>>();
    *words.0.borrow_mut() = Inside { safe: set(&["s1z"]), changed: set(&["s1z"]), ..Inside::default() };
    let is_doubled = |a: &str, b: &str| words.doubled(&[("a", a.into()), ("b", b.into())]).is_some();
    assert!(is_doubled("- s1z\n- s1z e2z\n", ""), "a copy, and he wrote into one of them");
    assert!(is_doubled("- s1z e2z\n- s1z e2z\n", ""));
    assert!(!is_doubled("- s1z p3z\n- s1z e2z\n", ""), "two wordings");
    assert!(!is_doubled("- ps1z\n- s1z e2z\n", ""), "ours was not finished");
    assert!(!is_doubled("- s1z\n", "- s1z e2z\n"), "moved by us, changed by him");
    words.are_seen(|| vec!["- s1z\n".into(), "- s1z e2z\n".into()]);
    assert!(!is_doubled("- s1z\n- s3z s1z e2z\n", ""), "and joined to a row of the same page");
    assert!(is_doubled("- s1z\n- s1z e2z\n", "- s1z\n"));
    words.0.borrow_mut().apart.clear();
    words.0.borrow_mut().changed.clear();
    assert!(is_doubled("- s1z\n", "- s1z e2z\n"));
    words.0.borrow_mut().before_it_went.insert(("a".into(), "s1z".into()));
    assert!(is_doubled("- s1z\n", "- s1z e2z\n"), "Tine knew where its blocks had gone");
    words.0.borrow_mut().again.insert(("a".into(), "s1z".into()));
    assert!(!is_doubled("- s1z\n", "- s1z e2z\n"), "a page of the old name");
    assert!(!is_doubled("", "- s1z\n") && is_doubled("- s1z\n- s1z\n", ""));
    let went_on = [("a", String::new()), ("b", "- s1z\n".into()), ("c", "- s1z\n".into())];
    assert!(words.doubled(&went_on).is_none(), "and moved from there to a third page");

    words.0.borrow_mut().begun = set(&["p8", "q2"]);
    assert_eq!(words.torn("- q2p8 s1z\n"), None);
    assert_eq!(words.torn("- s1z\n- 8z\n"), Some("8z".into()));

    words.0.borrow_mut().begun.clear();
    let is_torn = |text: &str| words.torn(text).is_some();
    let word = format!("p895{}z", sample_of('p', 895));
    let copied = format!("- {word}\n- p89s1z\n");
    words.have_stood("- p89");
    assert!(is_torn(&copied), "nobody has copied it");
    words.are_put("- p89s1z\n- s\n");
    assert!(is_torn(&copied), "the whole word is not safe");
    words.0.borrow_mut().safe.insert(word);
    assert!(!is_torn(&copied));
    assert!(is_torn(&format!("{copied}- p89\n")), "twice, and copied once");
    assert!(is_torn("- s1z\n- s\n"), "torn on the way: it has never stood like that");
    assert!(is_torn("- p8\n") && is_torn("- 95z\n"));
}

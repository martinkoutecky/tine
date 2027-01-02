//! Texts of files as bytes: which are the same, where two differ, when one looks half delivered.

use crate::Held;
pub(crate) use xxhash_rust::xxh3::Xxh3 as Printer;
use xxhash_rust::xxh3::xxh3_128;

/// Two texts with the same fingerprint are taken for the same. Nobody makes them alike on purpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Print(pub(crate) u128);

pub(crate) fn print_of(bytes: &[u8]) -> Print {
    Print(xxh3_128(bytes))
}

/// What is remembered of a file's content without keeping it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Was {
    /// `None`: there was no file.
    pub(crate) print: Option<Print>,
    pub(crate) len: u64,
    pub(crate) last_line: Box<[u8]>,
    /// Zero bytes stand in it: what has its length already, and is still being filled in blocks.
    pub(crate) has_gaps: bool,
}

impl Was {
    pub(crate) fn of(held: &Held) -> Was {
        let bytes = held.as_deref().unwrap_or_default();
        Was {
            print: held.as_deref().map(print_of),
            len: bytes.len() as u64,
            last_line: last_line(bytes).into(),
            has_gaps: has_gaps(bytes),
        }
    }

    pub(crate) fn is(&self, held: &Held) -> bool {
        self.print == held.as_deref().map(print_of)
    }

    /// D9: empty, gone, shorter than it was and without its last line, or with gaps that it did not have.
    pub(crate) fn is_more_than(&self, now: &Held) -> bool {
        match now.as_deref() {
            None => self.print.is_some(),
            Some([]) => self.len > 0,
            Some(now) => {
                let is_cut = (now.len() as u64) < self.len && !lines(now).any(|line| line == &*self.last_line);
                is_cut || !self.has_gaps && has_gaps(now)
            }
        }
    }

    /// What arrives in pieces goes on from this to that: it grows at its end, or its gaps are filled.
    pub(crate) fn may_go_on_as(&self, now: &Held) -> bool {
        let begin = now.as_deref().and_then(|now| now.get(..self.len as usize));
        self.len == 0 || self.has_gaps || begin.map(print_of) == self.print
    }
}

fn has_gaps(bytes: &[u8]) -> bool {
    bytes.contains(&0)
}

fn lines(bytes: &[u8]) -> impl DoubleEndedIterator<Item = &[u8]> {
    bytes.split(|b| *b == b'\n').map(<[u8]>::trim_ascii_end).filter(|line| !line.is_empty())
}

fn last_line(bytes: &[u8]) -> &[u8] {
    lines(bytes).next_back().unwrap_or_default()
}

/// The one stretch in which two texts differ: from `at`, `cut` bytes of the old one stand for `put` bytes of the new.
pub(crate) struct Stretch {
    pub(crate) at: usize,
    pub(crate) cut: usize,
    pub(crate) put: usize,
}

pub(crate) fn difference(old: &[u8], new: &[u8]) -> Stretch {
    let at = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let same_end = old[at..].iter().rev().zip(new[at..].iter().rev()).take_while(|(a, b)| a == b).count();
    Stretch { at, cut: old.len() - at - same_end, put: new.len() - at - same_end }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(text: &str) -> Held {
        Some(text.as_bytes().into())
    }

    #[test]
    fn less_is_empty_gone_or_shorter_without_the_last_line() {
        let was = Was::of(&held("- a\n- b\n- c\n"));
        assert!(was.is_more_than(&None));
        assert!(was.is_more_than(&held("")));
        assert!(was.is_more_than(&held("- a\n- b")));
        assert!(!was.is_more_than(&held("- a\r\n- c")), "somebody took out a line in the middle");
        assert!(!was.is_more_than(&held("- a\n- b\n- something longer")));
        assert!(!Was::of(&None).is_more_than(&held("")));
        assert!(!Was::of(&held("")).is_more_than(&held("")));
    }

    #[test]
    fn pieces() {
        let piece = Was::of(&held("- a\n- b"));
        assert!(piece.may_go_on_as(&held("- a\n- bc\n")));
        assert!(!piece.may_go_on_as(&held("- x a\n- b\n")));
        assert!(!piece.may_go_on_as(&held("- a\n")));
        assert!(Was::of(&None).may_go_on_as(&held("- a\n")));
        assert!(Was::of(&held("")).may_go_on_as(&None));
        // the length comes first, then the blocks in any order
        let blocks = ["- a\0\0\0", "\0\0\0\n- b", "- a\n- b"].map(held);
        assert!(piece.is_more_than(&blocks[0]) && piece.is_more_than(&blocks[1]) && !piece.is_more_than(&blocks[2]));
        assert!(Was::of(&blocks[0]).may_go_on_as(&blocks[1]));
        assert!(!Was::of(&blocks[0]).is_more_than(&blocks[1]), "it always had some");
    }

    #[test]
    fn the_difference_is_one_stretch() {
        for (old, new) in [("abcd", "abXcd"), ("aaa", "aa"), ("", "x"), ("x", ""), ("same", "same"), ("abab", "ababab")]
        {
            let Stretch { at, cut, put } = difference(old.as_bytes(), new.as_bytes());
            assert_eq!([&old[..at], &new[at..at + put], &old[at + cut..]].concat(), new);
        }
    }
}

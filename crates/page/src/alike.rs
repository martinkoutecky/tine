//! A text without regard to letter case, accents on Latin letters and width: how a search reads it (chapter 07).
use crate::Sought;
use std::ops::Range;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::{compose, decompose_canonical};

const TABLE: usize = 0x2000;

/// What each character below 0x2000 becomes: its small letter without accents; 0: more than one character.
static SMALL: LazyLock<Vec<u32>> =
    LazyLock::new(|| (0..TABLE as u32).map(|c| char::from_u32(c).map_or(0, single)).collect());

fn single(c: char) -> u32 {
    let mut all = small(c, false);
    match (all.next(), all.next()) {
        (Some(one), None) => one as u32,
        _ => 0,
    }
}

fn small(c: char, accents_count: bool) -> impl Iterator<Item = char> {
    c.to_lowercase().map(move |small| {
        let mut base = None;
        decompose_canonical(small, |part| _ = base.get_or_insert(part));
        match base.unwrap_or(small) {
            _ if small == 'ς' => 'σ',
            _ if accents_count => small,
            base if base.is_ascii_alphabetic() => base,
            'ł' => 'l',
            'đ' => 'd',
            'ø' => 'o',
            'ħ' => 'h',
            'ŧ' => 't',
            _ => small,
        }
    })
}

pub(crate) fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{3099}' | '\u{309a}')
}

fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, '\u{c0}'..='\u{24f}' | '\u{1e00}'..='\u{1eff}')
}

/// Puts it behind what stands in `out`; that is UTF-8 again. `accents_count`: who searches wants `léto` told from `leto`.
pub fn fold_into(text: &str, accents_count: bool, out: &mut Vec<u8>) {
    let mut last = ' '; // the character before, for marks that stand by themselves
    let mut rest = text;
    while !rest.is_empty() {
        let plain = rest.bytes().take_while(u8::is_ascii).count();
        if plain > 0 {
            let from = out.len();
            out.extend_from_slice(&rest.as_bytes()[..plain]);
            out[from..].make_ascii_lowercase();
            last = char::from(rest.as_bytes()[plain - 1]);
            rest = &rest[plain..];
            continue;
        }
        let c = rest.chars().next().expect("not at the end");
        rest = &rest[c.len_utf8()..];
        if is_mark(c) {
            if is_latin(last) && !accents_count {
                continue;
            }
            if let Some(whole) = compose(last, c) {
                let before: usize = small(last, accents_count).map(char::len_utf8).sum();
                out.truncate(out.len() - before);
                small(whole, accents_count).for_each(|c| put(c, out));
                last = whole;
                continue;
            }
        }
        last = c;
        match c {
            '\u{ff01}'..='\u{ff5e}' => {
                last = char::from_u32(c as u32 - 0xfee0).expect("ASCII");
                put(last.to_ascii_lowercase(), out);
            }
            '\u{3000}' => out.push(b' '),
            _ if (c as usize) < TABLE && !accents_count && SMALL[c as usize] != 0 => {
                put(char::from_u32(SMALL[c as usize]).expect("a character"), out);
            }
            _ if (c as usize) < TABLE || accents_count => small(c, accents_count).for_each(|c| put(c, out)),
            _ => c.to_lowercase().for_each(|c| put(c, out)),
        }
    }
}

fn put(c: char, out: &mut Vec<u8>) {
    out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
}

pub fn fold(text: &str, accents_count: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    fold_into(text, accents_count, &mut out);
    out
}

/// How well a name fits what was typed, the best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    Is,
    Begins,
    /// One of its parts after a slash begins with it (Q44).
    PartBegins,
    /// One of its words begins with it.
    WordBegins,
    Holds,
}

/// Both are folded.
pub fn fit(name: &[u8], typed: &[u8]) -> Option<Fit> {
    if name.starts_with(typed) {
        return Some(if name.len() == typed.len() { Fit::Is } else { Fit::Begins });
    }
    let (name, typed) = (str::from_utf8(name).ok()?, str::from_utf8(typed).ok()?);
    let fit = |at: usize| {
        if name[..at].trim_end().ends_with('/') {
            Fit::PartBegins
        } else if name[..at].ends_with(char::is_alphanumeric) {
            Fit::Holds
        } else {
            Fit::WordBegins
        }
    };
    name.match_indices(typed).map(|(at, _)| fit(at)).min()
}

/// A text folded, and the way back.
pub(crate) struct Folded {
    text: String,
    /// Of each character with its marks: in `text`, in what was folded.
    starts: Vec<(usize, usize)>,
}

impl Folded {
    pub(crate) fn of(text: &str, accents_count: bool) -> Self {
        let mut folded = Vec::new();
        let mut starts: Vec<(usize, usize)> = Vec::new();
        let mut rest = text.char_indices().filter(|(_, c)| !is_mark(*c)).map(|(at, _)| at).peekable();
        while let Some(at) = rest.next() {
            starts.push((folded.len(), at));
            fold_into(&text[at..rest.peek().copied().unwrap_or(text.len())], accents_count, &mut folded);
        }
        starts.push((folded.len(), text.len()));
        Folded { text: String::from_utf8(folded).expect("folding gives UTF-8"), starts }
    }
    /// Where this folded word stands in the text that was folded.
    pub(crate) fn places<'a>(&'a self, word: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
        self.text.match_indices(word).map(|(at, _)| {
            let from = self.starts.partition_point(|(f, _)| *f <= at) - 1;
            let to = self.starts.partition_point(|(f, _)| *f < at + word.len());
            self.starts[from].1..self.starts[to].1
        })
    }
}

/// Where in the text these folded words stand, in order; what overlaps is one.
pub fn places(text: &str, accents_count: bool, words: &[&[u8]]) -> Vec<Range<usize>> {
    let folded = Folded::of(text, accents_count);
    let words = words.iter().filter_map(|w| str::from_utf8(w).ok()).filter(|w| !w.is_empty());
    let mut found: Vec<Range<usize>> = words.flat_map(|word| folded.places(word)).collect();
    found.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = Vec::new();
    for one in found {
        match merged.last_mut() {
            Some(last) if one.start <= last.end => last.end = last.end.max(one.end),
            _ => merged.push(one),
        }
    }
    merged
}

/// Where one piece of text stands, each time by itself; what would share a letter with the one before is none.
pub(crate) fn places_of(text: &str, sought: &Sought, accents_count: bool) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = if sought.exactly {
        // accents are written as one letter or as two
        let (one, two): (String, String) = (sought.text.nfc().collect(), sought.text.nfd().collect());
        let is_whole = |r: &Range<usize>| !text[r.end..].starts_with(is_mark);
        let of =
            |word: &str| text.match_indices(word).map(|(at, w)| at..at + w.len()).filter(is_whole).collect::<Vec<_>>();
        if one == two { of(&one) } else { [of(&one), of(&two)].concat() }
    } else {
        let word = String::from_utf8(fold(&sought.text, accents_count)).expect("folding gives UTF-8");
        Folded::of(text, accents_count).places(&word).collect()
    };
    found.sort_by_key(|r| (r.start, r.end));
    let mut last = 0;
    found.retain(|r| {
        let is_one = r.start >= last && !r.is_empty();
        last = if is_one { r.end } else { last };
        is_one
    });
    found
}

#[cfg(test)]
mod tests {
    use super::fold;

    fn folded(text: &str, accents_count: bool) -> String {
        String::from_utf8(fold(text, accents_count)).unwrap()
    }

    #[test]
    fn as_chapter_07_says() {
        for (a, b) in [
            ("Łódź", "lodz"),
            ("LE\u{301}TO", "léto"),
            ("léto", "leto"),
            ("Ｗｉｄｅ　１", "wide 1"),
            ("и\u{306}", "й"),
            ("Й", "й"),
            ("Ὀδυσσεύς", "ὀδυσσεύσ"),
            ("か\u{3099}", "が"),
            ("Ệ", "e"),
        ] {
            assert_eq!(folded(a, false), folded(b, false));
        }
        for (a, b) in [("й", "и"), ("が", "か")] {
            assert_ne!(folded(a, false), folded(b, false));
        }
    }

    #[test]
    fn accents_count_if_somebody_says_so() {
        assert_eq!(folded("LE\u{301}TO Łódź", true), "léto łódź");
        assert_eq!(folded("Ｗide", true), "wide");
        assert_ne!(folded("léto", true), folded("leto", true));
    }
}

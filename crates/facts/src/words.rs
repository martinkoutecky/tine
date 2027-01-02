//! Words in the texts of blocks (chapter 07): all of them in one block, in any order, also as parts of words.
use crate::lens::Lens;
use crate::pinyin::Sound;
use memchr::memmem::Finder;
use page::{fold, search_pieces};
use std::borrow::Cow;
use std::ops::Range;

/// `soil "dry year" -north OR compost`: one of these must fit.
pub(crate) struct Words {
    any: Vec<Together>,
    accents_count: bool,
}

struct Together {
    all: Vec<Term>,
    none: Vec<Term>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum By {
    Letters,
    Sound,
}

pub(crate) struct Term {
    pub(crate) letters: Finder<'static>,
    pub(crate) sound: Option<Box<Sound>>,
}

impl Term {
    pub(crate) fn new(text: &str, accents_count: bool, by_sound: bool) -> Self {
        let letters = Finder::new(&fold(text, accents_count)).into_owned();
        let sound = if by_sound { Sound::typed(text).map(Box::new) } else { None };
        Self { letters, sound }
    }
}

impl Words {
    pub(crate) fn new(typed: &str, accents_count: bool) -> Self {
        Self::with_sound(typed, accents_count, false)
    }

    pub(crate) fn with_sound(typed: &str, accents_count: bool, by_sound: bool) -> Self {
        let mut any = Vec::new();
        let mut together = Together { all: vec![], none: vec![] };
        for (piece, is_plain) in search_pieces(typed) {
            if piece == "OR" && is_plain {
                any.push(std::mem::replace(&mut together, Together { all: vec![], none: vec![] }));
                continue;
            }
            let (list, piece) = match piece.strip_prefix('-').filter(|rest| is_plain && !rest.is_empty()) {
                Some(rest) => (&mut together.none, rest),
                None => (&mut together.all, piece),
            };
            let piece = piece.strip_prefix('"').map_or(piece, |p| p.strip_suffix('"').unwrap_or(p));
            if !piece.trim().is_empty() {
                list.push(Term::new(piece, accents_count, by_sound));
            }
        }
        any.push(together);
        any.retain(|t| !t.all.is_empty() || !t.none.is_empty());
        for together in &mut any {
            together.all.sort_by_key(|w| std::cmp::Reverse(w.letters.needle().len())); // the longest is the rarest
        }
        Words { any, accents_count }
    }

    /// Where in a text the sought words stand.
    pub(crate) fn places(&self, text: &str) -> Vec<Range<usize>> {
        let sought: Vec<&[u8]> = self.any.iter().flat_map(|t| &t.all).map(|w| w.letters.needle()).collect();
        page::places(text, self.accents_count, &sought)
    }

    pub(crate) fn are_none(&self) -> bool {
        self.any.is_empty()
    }

    /// Do they stand in these texts, taken together?
    pub(crate) fn fit(&self, texts: &[Cow<[u8]>]) -> bool {
        self.matches(|word| texts.iter().any(|text| word.letters.find(text).is_some()).then_some(By::Letters)).is_some()
    }

    /// Does a match need sound? Among alternatives prefer one found entirely by letters.
    pub(crate) fn matches(&self, found: impl Fn(&Term) -> Option<By>) -> Option<By> {
        let mut best = None;
        for together in &self.any {
            if let Some(how) = together.matches(&found) {
                if how == By::Letters {
                    return Some(how);
                }
                best = Some(how);
            }
        }
        best
    }

    /// So quickly that all pages can be asked: may they stand in it, if some of this text can't be seen?
    pub(crate) fn may_fit(&self, text: &[u8]) -> bool {
        self.any.iter().any(|t| t.all.iter().all(|word| word.letters.find(text).is_some()))
    }

    /// Positions in the row of the page.
    pub(crate) fn on_page(&self, lens: &Lens) -> Vec<usize> {
        let mut rows: Vec<usize> = Vec::new();
        for together in &self.any {
            let may = match together.all.first() {
                Some(word) => lens.holding(&word.letters, |_, _| true),
                None => lens.all(),
            };
            rows.extend(may.into_iter().filter(|row| {
                let text = lens.seen(*row);
                together.matches(|word| word.letters.find(&text).map(|_| By::Letters)).is_some()
            }));
        }
        rows.sort_unstable();
        rows.dedup();
        rows
    }
}

impl Together {
    fn matches(&self, found: impl Fn(&Term) -> Option<By>) -> Option<By> {
        let mut how = By::Letters;
        for word in &self.all {
            how = how.max(found(word)?);
        }
        (!self.none.iter().any(|word| found(word).is_some())).then_some(how)
    }
}

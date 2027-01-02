//! Chinese names found by how they sound: `zgls` or `zhongguo` finds 中国历史 (chapter 07).
//!
//! What was typed is a row of units, the characters that must be met, and a set of places in it is the bits of a `u128`.
//! So the work for a name grows with its length, however many ways there are to read it.
use page::{fold, fold_into};
use std::ops::Range;
use std::sync::LazyLock;

/// Of what was typed, in characters.
const MOST_TYPED: usize = 100;
/// Of a name, in characters; a longer one isn't looked into.
const MOST_NAME: usize = 1000;
/// Folding can make more characters than were typed; they and the end must have a bit each.
const MOST_UNITS: usize = 127;
/// The letters that syllables are written with: a to z, and ü.
const LETTERS: usize = 27;

/// What somebody typed, ready to be compared with many names.
pub struct Sound {
    /// Without the blanks, `'` and `-`, which only close a syllable.
    units: Vec<char>,
    /// For each letter, the units it may be typed as: bit `j` for unit `j`.
    letters: [u128; LETTERS],
    /// The units after which no syllable is closed.
    open: u128,
}

impl Sound {
    /// `None` if nothing can be found by it: no letter a to z in it, or longer than 100 characters.
    pub fn typed(text: &str) -> Option<Sound> {
        let text = text.trim();
        if text.chars().nth(MOST_TYPED).is_some() {
            return None;
        }
        let mut sound = Sound { units: Vec::new(), letters: [0; LETTERS], open: 0 };
        for c in String::from_utf8(fold(text, false)).ok()?.chars() {
            // ’ is what many phones put for '
            if c.is_whitespace() || matches!(c, '\'' | '-' | '’') {
                if let Some(last) = sound.units.len().checked_sub(1) {
                    sound.open &= !(1 << last);
                }
                continue;
            }
            if sound.units.len() == MOST_UNITS {
                return None;
            }
            let (bit, as_typed): (u128, _) = (1 << sound.units.len(), [c]);
            // v stands for ü only; u, which ü folds to, for both
            let meant: &[char] = match c {
                'v' => &['v', 'ü'],
                'u' => &['u', 'ü'],
                _ => &as_typed,
            };
            meant.iter().filter_map(|c| letter(*c)).for_each(|l| sound.letters[l] |= bit);
            sound.open |= bit;
            sound.units.push(c);
        }
        sound.units.iter().any(char::is_ascii_lowercase).then_some(sound)
    }

    /// The first place in the name that fits by its sound, and there the shortest: bytes of `name`.
    pub fn place_in(&self, name: &str) -> Option<Range<usize>> {
        if name.chars().nth(MOST_NAME).is_some() || !name.chars().any(|c| readings(c).is_some()) {
            return None;
        }
        let atoms = atoms(name);
        let atoms = atoms.get(self.first_start(&atoms)?..)?;
        Some(atoms.first()?.from..self.shortest_end(atoms)?)
    }

    /// From the end of the name backwards: from which units can the rest of what was typed be met, beginning at
    /// this atom? `met`: with a sign already met by its sound; `unmet`: one still has to be.
    fn first_start(&self, atoms: &[Atom]) -> Option<usize> {
        let done: u128 = 1 << self.units.len();
        let (mut met, mut unmet) = (done, 0);
        let mut first = None;
        for (i, atom) in atoms.iter().enumerate().rev() {
            let itself = self.itself(atom.c);
            let (mut now_met, mut now_unmet) = ((met >> 1) & itself, (unmet >> 1) & itself);
            for syllable in atom.syllables() {
                let by_sound = self.forms(syllable).starts(met, done);
                now_met |= by_sound;
                now_unmet |= by_sound;
            }
            if atom.may_be_passed_over() {
                now_met |= met;
                now_unmet |= unmet;
            }
            (met, unmet) = (now_met | done, now_unmet);
            if atom.begins && unmet & 1 != 0 {
                first = Some(i);
            }
        }
        first
    }

    /// Forwards from the first atom: which units are next? Ends where all are met, one sign at least by its sound.
    fn shortest_end(&self, atoms: &[Atom]) -> Option<usize> {
        let done: u128 = 1 << self.units.len();
        let (mut met, mut unmet) = (0, 1);
        for atom in atoms {
            let itself = self.itself(atom.c);
            let (mut now_met, mut now_unmet) = ((met & itself) << 1, (unmet & itself) << 1);
            for syllable in atom.syllables() {
                now_met |= self.forms(syllable).ends(met | unmet, done);
            }
            if atom.may_be_passed_over() {
                now_met |= met;
                now_unmet |= unmet;
            }
            (met, unmet) = (now_met, now_unmet);
            if met & done != 0 {
                return Some(atom.to);
            }
        }
        None
    }

    /// The units that are this character as it stands.
    fn itself(&self, c: char) -> u128 {
        self.units.iter().rev().fold(0, |all, unit| (all << 1) | u128::from(*unit == c))
    }

    /// Where in what was typed this syllable stands, whole or in one of its short forms.
    fn forms(&self, syllable: &str) -> Forms {
        let typed = self.units.len();
        let two_letters = syllable.starts_with("zh") || syllable.starts_with("ch") || syllable.starts_with("sh");
        let mut forms = Forms::default();
        // where the letters before the one looked at stand, in one piece
        let mut run = 0;
        for (k, c) in syllable.chars().enumerate() {
            let here = letter(c).map_or(0, |l| self.letters[l]) >> k;
            if k == 0 {
                (run, forms.first) = (here, here);
            } else {
                if k <= typed {
                    forms.unfinished |= run & (1 << (typed - k));
                }
                run &= here & (self.open >> (k - 1));
            }
            if k == 1 && two_letters {
                forms.two = run;
            }
            forms.length = k + 1;
        }
        forms.whole = run;
        // a syllable that was closed has to be whole
        if typed == 0 || self.open >> (typed - 1) & 1 == 0 {
            forms.unfinished = 0;
        }
        forms
    }
}

/// Bit `j`: the form stands in what was typed from unit `j` on.
#[derive(Default)]
struct Forms {
    first: u128,
    /// `zh`, `ch`, `sh`.
    two: u128,
    whole: u128,
    /// Of the whole syllable, in letters.
    length: usize,
    /// A beginning of the syllable that goes to the end of what was typed.
    unfinished: u128,
}

impl Forms {
    /// The units from which one of the forms leads to a unit of `next`.
    fn starts(&self, next: u128, done: u128) -> u128 {
        let unfinished = if next & done != 0 { self.unfinished } else { 0 };
        (self.first & (next >> 1)) | (self.two & (next >> 2)) | (self.whole & (next >> self.length)) | unfinished
    }

    /// The units to which one of the forms leads from a unit of `now`.
    fn ends(&self, now: u128, done: u128) -> u128 {
        let unfinished = if now & self.unfinished != 0 { done } else { 0 };
        ((now & self.first) << 1) | ((now & self.two) << 2) | ((now & self.whole) << self.length) | unfinished
    }
}

fn letter(c: char) -> Option<usize> {
    match c {
        'a'..='z' => Some(c as usize - 'a' as usize),
        'ü' => Some(LETTERS - 1),
        _ => None,
    }
}

/// A character of a name as a search reads it.
struct Atom {
    c: char,
    /// Of a Chinese sign that the table knows.
    readings: Option<&'static Readings>,
    /// The bytes of the name it comes from, with the marks that stand on it.
    from: usize,
    to: usize,
    /// A place may begin here: at a Chinese sign, or at the first letter of another word.
    begins: bool,
}

impl Atom {
    fn syllables(&self) -> impl Iterator<Item = &'static str> {
        let table = self.readings.and_then(|readings| Some((readings, TABLE.as_ref()?)));
        table
            .into_iter()
            .flat_map(|(r, table)| r.iter().filter_map(move |s| table.syllables.get(usize::from(*s)).copied()))
    }

    fn may_be_passed_over(&self) -> bool {
        !self.c.is_alphanumeric()
    }
}

/// The marks that `fold` reads together with the character before them.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{3099}' | '\u{309a}')
}

fn atoms(name: &str) -> Vec<Atom> {
    let mut atoms = Vec::with_capacity(name.len());
    let mut folded = Vec::new();
    let mut before: Option<char> = None;
    let mut starts = name.char_indices().filter(|(at, c)| *at == 0 || !is_mark(*c)).peekable();
    while let Some((from, base)) = starts.next() {
        let to = starts.peek().map_or(name.len(), |next| next.0);
        let new_word = before.is_none_or(|b| !b.is_alphanumeric() || is_han(b));
        let mut begins = is_han(base) || (base.is_alphanumeric() && new_word);
        before = Some(base);
        let readings = readings(base);
        let mut rest = name.get(from..to).unwrap_or_default();
        if readings.is_some() {
            atoms.push(Atom { c: base, readings, from, to, begins });
            rest = rest.get(base.len_utf8()..).unwrap_or_default();
            begins = false;
        }
        if rest.is_empty() {
            continue;
        }
        folded.clear();
        fold_into(rest, false, &mut folded);
        for c in str::from_utf8(&folded).unwrap_or_default().chars() {
            atoms.push(Atom { c, readings: None, from, to, begins });
            begins = false;
        }
    }
    atoms
}

fn is_han(c: char) -> bool {
    matches!(c, '〇' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// Indices of syllables; `NO_READING` fills up.
type Readings = [u16; 4];
const NO_READING: u16 = u16::MAX;
/// The basic block of Chinese signs, which the table has almost whole.
const BASIC: Range<usize> = 0x4e00..0xa000;

struct Table {
    syllables: Vec<&'static str>,
    /// Of each sign of the basic block, at its place there: most names are asked about these.
    basic: Vec<Readings>,
    /// The few others, in their order.
    others: Vec<(char, Readings)>,
}

/// Made when the first name with a Chinese character is asked about. A line that can't be read would leave none, and so
/// nothing found by sound; the tests read every line.
static TABLE: LazyLock<Option<Table>> = LazyLock::new(|| table(include_str!("pinyin.txt")));

fn table(text: &'static str) -> Option<Table> {
    let basic = vec![[NO_READING; 4]; BASIC.len()];
    let mut table = Table { syllables: Vec::new(), basic, others: Vec::new() };
    for line in text.lines() {
        let (syllable, signs) = line.split_once(' ')?;
        let index = u16::try_from(table.syllables.len()).ok()?;
        table.syllables.push(syllable);
        for sign in signs.chars() {
            let readings = match table.basic.get_mut(in_basic(sign)) {
                Some(readings) => readings,
                None => {
                    let at = table.others.binary_search_by_key(&sign, |other| other.0).unwrap_or_else(|at| {
                        table.others.insert(at, (sign, [NO_READING; 4]));
                        at
                    });
                    &mut table.others.get_mut(at)?.1
                }
            };
            *readings.iter_mut().find(|r| **r == NO_READING)? = index;
        }
    }
    Some(table)
}

/// Where the sign stands in the basic block; beyond it for any other character.
fn in_basic(c: char) -> usize {
    (c as usize).wrapping_sub(BASIC.start)
}

/// Asks for the table only for a Chinese character.
fn readings(c: char) -> Option<&'static Readings> {
    if !is_han(c) {
        return None;
    }
    let table = TABLE.as_ref()?;
    let readings = match table.basic.get(in_basic(c)) {
        Some(readings) => readings,
        None => &table.others.get(table.others.binary_search_by_key(&c, |other| other.0).ok()?)?.1,
    };
    readings.first().is_some_and(|first| *first != NO_READING).then_some(readings)
}

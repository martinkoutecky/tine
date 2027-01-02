//! Names of pages and of their files (P6).
use crate::{Day, Kind, Mark, MarkKind, Settings, is_address, paint};
use rules::{Block, BlockId, Stamp};
use std::fmt::Write;
use ts_rs::TS;
use unicode_normalization::UnicodeNormalization;

/// How a page is called, as TypeScript has it: closed, so that no letter in it is compared or changed there. `near` makes one
/// of what was typed, says whether two are one, and `said` turns it into words. Rust has it as a `String` still.
#[derive(TS)]
#[ts(type = "{ readonly \"the name of a page\": never }")]
pub struct PageName;

/// Two spellings are one name if this is the same: letter case, blanks around it, composed or decomposed accents.
pub fn name_key(name: &str) -> String {
    let name = name.trim();
    if name.is_ascii() { name.to_ascii_lowercase() } else { name.nfc().collect::<String>().to_lowercase() }
}

/// What every spelling of a name has in common, whether it stands in a link, as a property or as the address of a file: its
/// longest row of plain letters and digits, in either case. So most texts need no reading to see that the name isn't there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trace(String);

impl Trace {
    /// Few: one for all names that have a part in common.
    pub fn of<'n>(names: impl Iterator<Item = &'n str>) -> Vec<Trace> {
        let mut traces: Vec<Trace> = Vec::new();
        for name in names {
            let name: String = from_url(name).nfc().collect();
            if traces.iter().any(|t| t.is_in(&name)) {
                continue;
            }
            let longest = name.split(|c: char| !c.is_ascii_alphanumeric()).max_by_key(|row| row.len());
            traces.push(Trace(longest.unwrap_or_default().to_owned()));
        }
        traces
    }

    /// `false`: the name doesn't stand there. A letter may be written as `%41`, and as `&#65;`; and
    /// two signs become plain letters in `name_key`: that of Kelvin, and the capital `İ`.
    pub fn may_be_in(&self, text: &str) -> bool {
        self.is_in(text) || text.contains(['%', '&', '\u{212a}', '\u{130}'])
    }

    fn is_in(&self, text: &str) -> bool {
        let Some(first) = self.0.as_bytes().first() else { return true };
        let (text, size) = (text.as_bytes(), self.0.len());
        let begins = |i: &usize| text[*i].eq_ignore_ascii_case(first);
        (0..(text.len() + 1).saturating_sub(size))
            .filter(begins)
            .any(|i| text[i..i + size].eq_ignore_ascii_case(self.0.as_bytes()))
    }
}

/// Where a name is parted into those above it: the places of its slashes. An address or a path (`./x`) is one name, and so is
/// a link within a name.
fn slashes(name: &str) -> Vec<usize> {
    let mut depth = 0_usize;
    if is_address(name.trim()) || name.trim_start().starts_with(['.', '/']) {
        return vec![];
    }
    let mut found = Vec::new();
    for (at, sign) in name.bytes().enumerate() {
        let is_twice = name.as_bytes().get(at + 1) == Some(&sign);
        match sign {
            b'[' if is_twice => depth += 1,
            b']' if is_twice => depth = depth.saturating_sub(1),
            b'/' if depth == 0 => found.push(at),
            _ => {}
        }
    }
    found
}

/// What a nested name ends with, the shortest first and without the whole: of `Work/Plans/Spring` that is `Spring` and
/// `Plans/Spring`.
pub fn endings(name: &str) -> impl Iterator<Item = &str> {
    let behind = slashes(name).into_iter().rev().map(|at| name[at + 1..].trim());
    behind.filter(|end| !end.is_empty() && !end.starts_with('/'))
}

/// The names that a nested one lives under: of `Work/Plans/Spring` that is `Work` and `Work/Plans`.
pub fn names_above(name: &str) -> impl Iterator<Item = &str> {
    slashes(name).into_iter().map(|at| name[..at].trim()).filter(|above| !above.is_empty() && !above.ends_with('/'))
}

pub fn link_to(name: &str) -> String {
    format!("[[{name}]]")
}

/// `#name`, with brackets if it would be read as another name without them.
pub fn tag_to(name: &str) -> String {
    let bare = format!("#{name}");
    let block = Block::new(BlockId(Stamp::new(0, 0)), 0, format!("{bare} x"), Stamp::new(0, 1));
    let whole = Mark { from: 0, to: bare.len(), kind: MarkKind::Tag(name.to_owned()) };
    let ends_a_sentence = name.ends_with(['.', ',', ';', ':', '!', '?']);
    let is_bare = !ends_a_sentence && !name.starts_with("[[") && paint(&block, Kind::Markdown).contains(&whole);
    if is_bare { bare } else { format!("#[[{name}]]") }
}

/// The file's name without its folders and its ending.
pub(crate) fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

pub(crate) fn is_journal(path: &str, settings: &Settings) -> bool {
    path.strip_prefix(settings.journals_folder.as_str()).is_some_and(|rest| rest.starts_with('/'))
}

/// The day whose file this is: among the journals by the pattern of their files as well.
pub(crate) fn day_of_file(path: &str, settings: &Settings) -> Option<Day> {
    let stem = stem(path);
    let in_journals = is_journal(path, settings).then(|| Day::read(stem, &settings.day_file)).flatten();
    in_journals.or_else(|| Day::named(&name_of_stem(stem, settings.triple_lowbar), &settings.day_title))
}

pub(crate) fn name_of_stem(stem: &str, triple_lowbar: bool) -> String {
    let stem: String = stem.nfc().collect();
    if triple_lowbar {
        let parts: Vec<_> = stem.split("___").filter(|p| !p.is_empty()).map(|p| unescape(p).0).collect();
        parts.join("/")
    } else {
        match unescape(&stem.replace('.', "/")) {
            (name, true) => name,
            (_, false) => stem.replace('.', "/"), // as a whole, when one sequence is broken
        }
    }
}

pub fn from_url(path: &str) -> String {
    unescape(path).0
}

/// Turns each `%XX` back; one that is no sign stays. Also: did all go well?
pub(crate) fn unescape(text: &str) -> (String, bool) {
    let byte = |i: usize| text.get(i..i + 3)?.strip_prefix('%').and_then(|hex| u8::from_str_radix(hex, 16).ok());
    let (mut name, mut whole) = (String::new(), true);
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let bytes: Vec<u8> = (0..4).map_while(|n| byte(at + 3 * n)).collect();
        let sign = (1..=bytes.len()).find_map(|n| std::str::from_utf8(&bytes[..n]).ok());
        if let Some(sign) = sign {
            name.push_str(sign);
            at += 3 * sign.len();
        } else {
            whole &= c != '%';
            name.push(c);
            at += c.len_utf8();
        }
    }
    (name, whole)
}

/// The path of the file a page of this name gets.
pub(crate) fn path_for(name: &str, settings: &Settings) -> String {
    let (folder, stem) = match Day::named(name, &settings.day_title) {
        Some(day) => (&settings.journals_folder, day.as_said(&settings.day_file)),
        None => (&settings.pages_folder, stem_for(name, settings.triple_lowbar)),
    };
    format!("{folder}/{stem}.{}", settings.preferred_kind.name())
}

pub(crate) fn stem_for(name: &str, triple_lowbar: bool) -> String {
    let name: String = name.trim().nfc().collect();
    let signs: Vec<char> = name.chars().collect();
    let last = signs.iter().rposition(|c| !matches!(c, '.' | ' ')).map_or(0, |i| i + 1);
    let joins = |i: usize| triple_lowbar && lowbars_join(&signs, i);
    let mut stem = String::new();
    for (i, &c) in signs.iter().enumerate() {
        let escaped = match c {
            '/' => {
                stem.push_str(if triple_lowbar { "___" } else { "%2F" });
                continue;
            }
            '<' | '>' | ':' | '"' | '\\' | '|' | '?' | '*' | '#' | '%' => true,
            '.' => i == 0 || i >= last || !triple_lowbar,
            ' ' => i >= last,
            '_' => joins(i),
            _ => c.is_control() || (i == 0 && is_reserved(&name)),
        };
        if escaped {
            c.encode_utf8(&mut [0; 4]).bytes().for_each(|b| write!(stem, "%{b:02X}").expect("a text takes all"));
        } else {
            stem.push(c);
        }
    }
    stem
}

/// Would this `_` be read as part of a `___`: with its neighbours, or with the one written for a `/` beside them?
fn lowbars_join(signs: &[char], at: usize) -> bool {
    let is_low = |i: &usize| signs[*i] == '_';
    let from = (0..=at).rev().take_while(is_low).last().unwrap_or(at);
    let to = (at..signs.len()).take_while(is_low).last().unwrap_or(at) + 1;
    to - from >= 3 || (from > 0 && signs[from - 1] == '/') || signs.get(to) == Some(&'/')
}

/// Whether a folder can have this name on every system that Tine is for.
pub fn is_folder_name(name: &str) -> bool {
    let is_kept = |c: char| c.is_control() || r#"/\<>:"|?*"#.contains(c);
    let fits = !name.is_empty() && name.len() <= 255; // bytes, as Linux counts
    fits && !name.starts_with('.') && !name.ends_with(['.', ' ']) && !name.contains(is_kept) && !is_reserved(name)
}

/// Windows keeps these names for devices, whatever the ending.
fn is_reserved(name: &str) -> bool {
    let first = name.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let numbered = first.strip_prefix("COM").or_else(|| first.strip_prefix("LPT"));
    ["CON", "PRN", "AUX", "NUL"].contains(&first.as_str())
        || numbered.is_some_and(|n| n.len() == 1 && n.bytes().all(|b| (b'1'..=b'9').contains(&b)))
}

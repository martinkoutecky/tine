//! Pages and changes to them, made from a seed. Every word a side writes is
//! there once, so where it ends up is known without computing the page. Also
//! used by the page host's tests.
#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use tine_base::format::Format;
use tine_text::doc::{parse_page, serialize, DocBlock, Document};
use tine_text::org::serialize_org;

pub struct Rng(pub u64);

impl Rng {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as usize % n
    }

    pub fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }
}

pub type Rows = Vec<(usize, String)>;

/// Texts whose joined form is easily broken: what stands between two words is
/// more than a space.
pub const SHAPES: &[&str] = &[
    "W W W W",
    "TODO W W W",
    "DONE W",
    "W **W W** W",
    "W [[W W]] W",
    "W [W](http://W.org/W) W",
    "W `W W` W #W",
    "# W W",
    "W W\nW W\nW W",
    "TODO [#A] W W\nSCHEDULED: <2026-07-02 Thu>",
    "W W\nkind:: W",
    "W\n```js\nW W\n\nW W\n```\nW",
    "W\n| W | W |\n|---|---|\n| W | W |",
    "W 😀 čau W $W^W$ W",
    "same",
    "same",
    "",
];
pub const ORG_SHAPES: &[&str] = &[
    "W W W W",
    "TODO W W W",
    "W *W W* W",
    "W [[W W]] W [[http://W.org][W W]]",
    "W ~W W~ W #W",
    "TODO [#A] W W\nSCHEDULED: <2026-07-02 Thu>",
    "W W\n:PROPERTIES:\n:kind: W\n:END:\nW W",
    "W\n#+BEGIN_SRC js\nW W\nW W\n#+END_SRC\nW",
    "W W\nW W\nW 😀 W",
    "same",
    "same",
    "",
];

pub struct Case {
    pub org: bool,
    pub rng: Rng,
    pub next: usize,
}

impl Case {
    pub fn word(&mut self, tag: &str) -> String {
        self.next += 1;
        format!("{tag}{}z", self.next)
    }

    pub fn text(&mut self, tag: &str) -> String {
        let shape = *self.rng.one([SHAPES, ORG_SHAPES][usize::from(self.org)]);
        let mut parts = shape.split('W');
        let mut out = parts.next().unwrap().to_owned();
        for part in parts {
            out = out + &self.word(tag) + part;
        }
        out
    }

    pub fn page(&mut self) -> Rows {
        let mut rows = Rows::new();
        for _ in 0..1 + self.rng.below(9) {
            let deepest = rows.last().map_or(1, |row: &(usize, String)| row.0 + 1);
            rows.push((1 + self.rng.below(deepest), self.text("w")));
        }
        rows
    }

    /// One to three things somebody does to a page.
    pub fn change(&mut self, rows: &Rows, tag: &str) -> Rows {
        let mut rows = rows.clone();
        for _ in 0..1 + self.rng.below(3) {
            let at = self.rng.below(rows.len() + 1);
            let end = rows[at.min(rows.len())..].iter().skip(1);
            let deeper = |row: &&(usize, String)| row.0 > rows[at.min(rows.len() - 1)].0;
            let end = (at + 1 + end.take_while(deeper).count()).min(rows.len());
            match self.rng.below(12) {
                0..=4 if at < rows.len() => self.words(&mut rows[at].1, tag),
                5 if at < rows.len() => {
                    let text = &mut rows[at].1;
                    *text = match text.strip_prefix("TODO ") {
                        Some(rest) => format!("DONE {rest}"),
                        None => format!("TODO {text}"),
                    };
                }
                6 if at < end => drop(rows.drain(at..end)),
                7 if at < end => {
                    let by = self.rng.below(2);
                    if rows[at].0 > 1 || by == 1 {
                        for row in &mut rows[at..end] {
                            row.0 = row.0 + 2 * by - 1;
                        }
                    }
                }
                8 if at < end => {
                    let block: Vec<_> = rows.drain(at..end).collect();
                    let to = self.rng.below(rows.len() + 1);
                    rows.splice(to..to, block);
                }
                _ => {
                    let text = self.text(tag);
                    let depth = rows.get(at.wrapping_sub(1)).map_or(1, |row| row.0);
                    rows.insert(at, (depth + self.rng.below(2), text));
                }
            }
            if rows.is_empty() {
                rows.push((1, self.text(tag)));
            }
            let mut deepest = 1;
            for row in &mut rows {
                row.0 = row.0.min(deepest);
                deepest = row.0 + 1;
            }
        }
        rows
    }

    /// Put a word in, put one in another's place, or take one out.
    pub fn words(&mut self, text: &mut String, tag: &str) {
        let ends: Vec<_> = (text.match_indices('z').map(|(at, _)| at + 1)).collect();
        if ends.is_empty() {
            return text.push_str(&self.word(tag));
        }
        let end = *self.rng.one(&ends);
        let start = text[..end]
            .rfind(|c: char| !c.is_ascii_alphanumeric())
            .map_or(0, |at| at + text[at..].chars().next().unwrap().len_utf8());
        match self.rng.below(4) {
            0 => text.insert_str(end, &format!(" {}", self.word(tag))),
            1 => text.insert_str(start, &format!("{} ", self.word(tag))),
            2 => text.replace_range(start..end, &self.word(tag)),
            _ => text.replace_range(start..end, ""),
        }
    }

    pub fn read(&self, rows: &Rows) -> Document {
        let mut page = Document::default();
        page.org = self.org;
        fn put(rows: &[(usize, String)], at: &mut usize, depth: usize, org: bool) -> Vec<DocBlock> {
            let mut out = Vec::new();
            while let Some((_, text)) = rows.get(*at).filter(|row| row.0 == depth) {
                let mut block = DocBlock::new(text.as_str());
                block.set_org(org);
                *at += 1;
                block.children = put(rows, at, depth + 1, org);
                out.push(block);
            }
            out
        }
        page.roots = put(rows, &mut 0, 1, self.org);
        read(&write(&page), self.org)
    }

    pub fn new(org: bool, seed: u64) -> Self {
        Self {
            org,
            rng: Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
            next: 0,
        }
    }
}

/// The page as rows again.
pub fn rows(page: &Document) -> Rows {
    fn walk(blocks: &[DocBlock], depth: usize, out: &mut Rows) {
        for block in blocks {
            out.push((depth, block.raw().to_owned()));
            walk(&block.children, depth + 1, out);
        }
    }
    let mut out = Rows::new();
    walk(&page.roots, 1, &mut out);
    out
}

pub fn read(text: &str, org: bool) -> Document {
    let format = if org { Format::Org } else { Format::Md };
    parse_page(format, text, false).0
}

pub fn write(page: &Document) -> String {
    [serialize, serialize_org][usize::from(page.org)](page)
}

/// The words of a page, each with the words of its block and of the one over
/// it, and the block's text.
pub struct Words(
    pub HashMap<String, (HashSet<String>, HashSet<String>, String)>,
    pub Vec<String>,
);

impl Words {
    pub fn of(page: &Document) -> Self {
        fn walk(blocks: &[DocBlock], over: &HashSet<String>, out: &mut Words) {
            for block in blocks {
                let words = Words::split(block.raw());
                for word in &words {
                    let old = out.0.insert(
                        word.clone(),
                        (words.clone(), over.clone(), block.raw().to_owned()),
                    );
                    out.1.extend(old.map(|_| word.clone()));
                }
                walk(&block.children, &words, out);
            }
        }
        let mut out = Self(HashMap::new(), Vec::new());
        walk(&page.roots, &HashSet::new(), &mut out);
        out
    }

    pub fn split(text: &str) -> HashSet<String> {
        text.split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| word.ends_with('z'))
            .map(str::to_owned)
            .collect()
    }

    pub fn has(&self, word: &str) -> bool {
        self.0.contains_key(word)
    }
}

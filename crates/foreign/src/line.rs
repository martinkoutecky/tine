use page::parts;
use rules::{Block, BlockId, Fate, Run, Stamp};
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Letter {
    pub(crate) stamp: Stamp,
    pub(crate) byte: u8,
    pub(crate) stands: bool,
}

impl Letter {
    pub(crate) fn is_blank(&self) -> bool {
        self.byte.is_ascii_whitespace()
    }
}

/// A block, letter by letter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub(crate) id: BlockId,
    pub(crate) depth: u16,
    pub(crate) letters: Vec<Letter>,
}

impl Line {
    /// Only what stands in it.
    pub(crate) fn seen(block: &Block) -> Self {
        let stamps = block.letters(0..block.text().len()).into_iter().flat_map(stamps_of);
        let letters = stamps.zip(block.text().bytes()).map(|(stamp, byte)| Letter { stamp, byte, stands: true });
        Line { id: block.id, depth: block.depth, letters: letters.collect() }
    }

    /// With the letters that are remembered in it.
    pub(crate) fn all(block: &Block) -> Self {
        let mut letters = Vec::new();
        let mut text = block.text().bytes();
        for stretch in block.stretches() {
            let stands = stretch.fate == Fate::Stands;
            let bytes: Vec<u8> = match &stretch.fate {
                Fate::Stands => text.by_ref().take(stretch.run.len as usize).collect(),
                Fate::Erased(text) => text.bytes().collect(),
                Fate::Hidden(_) | Fate::Taken(_) => continue, // shown before (`take_in`)
            };
            letters.extend(stamps_of(stretch.run).zip(bytes).map(|(stamp, byte)| Letter { stamp, byte, stands }));
        }
        Line { id: block.id, depth: block.depth, letters }
    }

    pub(crate) fn text(&self) -> String {
        text_of(&self.letters)
    }

    pub(crate) fn has_ink(&self) -> bool {
        self.letters.iter().any(|l| !l.is_blank())
    }

    pub(crate) fn block(&self) -> Arc<Block> {
        let runs = runs_of(self.letters.iter().map(|l| l.stamp));
        Arc::new(Block::of(self.id, self.depth, self.text(), runs))
    }
}

pub(crate) fn text_of(letters: &[Letter]) -> String {
    let bytes = letters.iter().filter(|l| l.stands).map(|l| l.byte).collect();
    String::from_utf8(bytes).expect("a character is only taken whole")
}

fn stamps_of(run: Run) -> impl Iterator<Item = Stamp> {
    (0..run.len).map(move |i| run.first.plus(i))
}

pub(crate) fn runs_of(stamps: impl IntoIterator<Item = Stamp>) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for stamp in stamps {
        match runs.last_mut() {
            Some(run) if run.first.plus(run.len) == stamp => run.len += 1,
            _ => runs.push(Run::new(stamp, 1)),
        }
    }
    runs
}

/// The words of letters that all stand.
pub(crate) fn words_of(letters: &[Letter]) -> Vec<Vec<Letter>> {
    let text = text_of(letters);
    parts(&text).into_iter().map(|part| letters[part].to_vec()).collect()
}

/// A piece of a block: its beginning, or one of its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Piece {
    pub(crate) line: usize,
    /// In its text; empty for the beginning.
    pub(crate) part: Range<usize>,
}

impl Piece {
    pub(crate) fn is_beginning(&self) -> bool {
        self.part.is_empty()
    }
}

pub(crate) fn pieces(texts: &[&str], lines: &[usize]) -> Vec<Piece> {
    let of_line = |line: usize| {
        let parts = std::iter::once(0..0).chain(parts(texts[line]));
        parts.map(move |part| Piece { line, part })
    };
    lines.iter().copied().flat_map(of_line).collect()
}

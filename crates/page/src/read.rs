use crate::look::{of_parts, text_of};
use crate::outline::{Part, outline_of_file};
use crate::write::emit;
use crate::{Kind, Look, code_ranges};
use rules::{Block, Stamps};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use ts_rs::TS;

/// Why a page is shown and not written in (T14).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ReadOnly {
    MergeMarkers,
    /// The bytes are no text.
    NoText,
    /// The file could not be written back without loss (P1).
    NotWritableBack,
    /// Its file belongs to the page of this name (P6).
    FileOf(String),
    /// Its file can't be read, and never was since the start: why. That is tried again and again.
    CannotRead(String),
    /// A file of its name would be left out (`FileFor::LeftOut`).
    LeftOut,
    /// Tine, of this version, breaks down over what the file holds.
    BreaksTine(String),
    /// It is read in a published site (chapter 15), and nobody writes there.
    Published,
    /// The graph's settings cannot be read, so nobody knows how its files are to be written.
    NoSettings,
}

/// What a file says: the head and the blocks, each with new stamps.
#[derive(Clone, Debug)]
pub struct Read {
    pub row: Vec<Arc<Block>>,
    pub look: Look,
    pub read_only: Option<ReadOnly>,
}

pub fn read(bytes: &[u8], kind: Kind, stamps: &mut Stamps) -> Read {
    let (byte_order_mark, source) = text_of(bytes);
    let parts = outline_of_file(&source, kind);
    let blocks = parts.iter().map(|p| block(p, &source, stamps)).enumerate();
    let row: Vec<_> = blocks.map(|(i, b)| Arc::new(if i == 0 { b.as_head() } else { b })).collect();
    let look = of_parts(&Look::new(kind), byte_order_mark, &source, &parts, &row);
    let read_only = if std::str::from_utf8(bytes).is_err() || bytes.contains(&0) {
        Some(ReadOnly::NoText)
    } else if has_merge_markers(&source, kind) {
        Some(ReadOnly::MergeMarkers)
    } else if emit(row.iter().map(|b| &**b), &look).as_bytes() != bytes {
        Some(ReadOnly::NotWritableBack) // P1
    } else {
        None
    };
    Read { row, look, read_only }
}

fn block(part: &Part, source: &str, stamps: &mut Stamps) -> Block {
    let text = part.text(source);
    let id = stamps.block();
    let first = stamps.take(text.len()).first;
    Block::new(id, part.depth, text, first)
}

/// `<<<<<<<`, `=======` and `>>>>>>>` at the beginning of lines, in this order, outside code. All three are of one width, which Git
/// can be told to make larger than seven (`conflict-marker-size`).
fn has_merge_markers(source: &str, kind: Kind) -> bool {
    if !source.contains("<<<<<<<") {
        return false;
    }
    let code = code_ranges(source, kind);
    let mut at = 0;
    let mut found = BTreeMap::<usize, usize>::new(); // of each width, how many of the three
    for line in source.split_inclusive('\n') {
        for (n, sign) in ['<', '=', '>'].into_iter().enumerate() {
            let rest = line.trim_start_matches(sign);
            let width = line.len() - rest.len();
            let is_mark = width >= 7 && (rest.trim_end().is_empty() || rest.starts_with(' '));
            if is_mark && found.get(&width).copied().unwrap_or(0) == n && !code.iter().any(|c| c.contains(&at)) {
                found.insert(width, n + 1);
            }
        }
        at += line.len();
    }
    found.values().any(|n| *n == 3)
}

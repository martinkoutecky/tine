use crate::Kind;
use crate::outline::{Bullet, Part, from_bullet, outline_of_file, part};
use rules::{Block, BlockId};
use std::collections::HashMap;
use std::sync::Arc;

/// How a file looks beside what it says: bullets, indentation, line ends, blank lines (P2). Whatever is not after our own
/// habits was written so by another program, so only a foreign version makes a look; what we write changes nothing in it.
/// So a block that comes back, or says again what it said, is written as it was.
#[derive(Clone, Debug)]
pub struct Look {
    kind: Kind,
    pub(crate) byte_order_mark: bool,
    /// One level of indentation.
    unit: String,
    pub(crate) line_end: String,
    /// What follows the last line of the last block, up to the end of the file. `None`: the file is new or empty.
    pub(crate) tail: Option<String>,
    /// As another program last wrote it, each block that is not written after the habits of the file; also those that we
    /// have taken away since.
    blocks: HashMap<BlockId, Arc<AsWritten>>,
}

/// A block as it stands in the file; its last line has a line end, also if it was the last of the file.
#[derive(Clone, Debug)]
pub(crate) struct AsWritten {
    pub(crate) source: String,
    bullet: Bullet,
    pub(crate) depth: u16,
    indent: usize,
    prefix: usize,
}

impl AsWritten {
    pub(crate) fn part(&self) -> Part {
        part(&self.source, 0..self.source.len(), self.bullet, self.depth, self.indent, self.prefix)
    }
    pub(crate) fn stands_so(&self, indent: &str, bullet: Bullet) -> bool {
        self.indent() == indent && self.bullet == bullet
    }
    pub(crate) fn bullet(&self) -> Bullet {
        self.bullet
    }
    pub(crate) fn indent(&self) -> &str {
        &from_bullet(&self.source)[..self.indent]
    }
}

/// The look of a file that another program has written, whose blocks are these, in their order; `before`: the look that the
/// page had.
pub fn look_of(bytes: &[u8], row: &[Arc<Block>], before: &Look) -> Look {
    let (byte_order_mark, source) = text_of(bytes);
    let parts = outline_of_file(&source, before.kind);
    of_parts(before, byte_order_mark, &source, &parts, row)
}

/// The text without a byte-order mark; what is no text is shown as well as it can be.
pub(crate) fn text_of(bytes: &[u8]) -> (bool, std::borrow::Cow<'_, str>) {
    let plain = bytes.strip_prefix(b"\xef\xbb\xbf");
    (plain.is_some(), String::from_utf8_lossy(plain.unwrap_or(bytes)))
}

pub(crate) fn of_parts(before: &Look, byte_order_mark: bool, source: &str, parts: &[Part], row: &[Arc<Block>]) -> Look {
    let mut look = Look { byte_order_mark, blocks: HashMap::new(), ..before.clone() };
    if source.is_empty() {
        return look;
    }
    if let Some(end) = parts.iter().flat_map(|p| &p.lines).find(|l| !l.end.is_empty()) {
        look.line_end = source[end.end.clone()].to_owned();
    }
    let indents: Vec<String> = parts.iter().map(|p| from_bullet(&source[p.range()])[..p.indent].to_owned()).collect();
    let child =
        (2..parts.len()).find(|&i| parts[i].depth > parts[i - 1].depth && parts[i].indent > parts[i - 1].indent);
    match child {
        Some(i) if look.kind == Kind::Markdown => look.unit = indents[i][parts[i - 1].indent..].to_owned(),
        _ => {}
    }
    let last = parts.len() - 1;
    let end = parts[last].end_of_said();
    look.tail = Some(source[end..].to_owned());
    let mut above: Vec<String> = Vec::new(); // the indentation of the blocks this one may be under
    for (i, (p, block)) in parts.iter().zip(row).enumerate() {
        let is_last = i == last;
        let own = if is_last { &source[p.range().start..end] } else { &source[p.range()] };
        let is_so = |look: &Look, bullet: Bullet, form: Option<&AsWritten>| {
            let mut out = String::new();
            look.push_block(&mut out, &indents[i], bullet, block, form, is_last);
            out == own
        };
        // the older form knows more: what the block said before
        let is_head = i == 0;
        let is_same = |old: &&Arc<AsWritten>| !is_head || old.bullet == p.bullet;
        let as_before = before.blocks.get(&block.id).filter(is_same).filter(|old| is_so(before, p.bullet, Some(old)));
        // also if the sister above it goes
        let depth = usize::from(p.depth);
        let stands_by_habit = p.bullet == Bullet::Head
            || !is_head
                && look.indent(&above, depth) == indents[i]
                && look.indent(&above[..depth.min(above.len())], depth) == indents[i];
        if p.bullet != Bullet::Head {
            above.truncate(depth);
            above.push(indents[i].clone());
        }
        let habit = if p.bullet == Bullet::Heading { Bullet::Dash } else { p.bullet };
        if let Some(form) = as_before {
            look.blocks.insert(block.id, form.clone());
        } else if !(stands_by_habit && is_so(&look, habit, None)) {
            let prefix = p.lines.first().map_or(0, |l| l.prefix.len());
            let line_end = if is_last && p.said > 0 { look.line_end.as_str() } else { "" };
            let source = format!("{own}{line_end}");
            let form = AsWritten { source, bullet: p.bullet, depth: p.depth, indent: p.indent, prefix };
            look.blocks.insert(block.id, Arc::new(form));
        }
    }
    look
}

impl Look {
    /// That of a file which is still to be made.
    pub fn new(kind: Kind) -> Self {
        let unit = if kind == Kind::Org { "*" } else { "\t" }.to_owned();
        let line_end = "\n".to_owned();
        Look { kind, byte_order_mark: false, unit, line_end, tail: None, blocks: HashMap::new() }
    }
    /// With this for one level; Org has its stars.
    pub(crate) fn indented(self, unit: &str) -> Self {
        if self.kind == Kind::Org { self } else { Look { unit: unit.to_owned(), ..self } }
    }
    pub fn kind(&self) -> Kind {
        self.kind
    }
    /// This block, or the head, stood behind a bullet when it was read.
    pub fn had_bullet(&self, block: BlockId) -> bool {
        self.form_of(block).is_some_and(|form| form.bullet != Bullet::Head)
    }
    pub(crate) fn form_of(&self, block: BlockId) -> Option<&AsWritten> {
        self.blocks.get(&block).map(|form| &**form)
    }

    /// The indentation of a new block: that of its sister above, or one level more than its parent's.
    pub(crate) fn indent(&self, above: &[String], depth: usize) -> String {
        match (above.get(depth), above.last()) {
            (Some(sister), _) => sister.clone(),
            (None, Some(parent)) => format!("{parent}{}", self.unit),
            (None, None) if self.kind == Kind::Org => "*".to_owned(),
            (None, None) => String::new(),
        }
    }
}

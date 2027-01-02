use crate::file_form::{Settled, settled};
use crate::look::{AsWritten, Look};
use crate::outline::{Bullet, Line, outline};
use crate::{Kind, exchanges};
use rules::{Block, BlockId, Edit, Page, Stamps};
use std::sync::Arc;

/// A page as it goes into its file.
#[derive(Clone, Debug, Default)]
pub struct Written {
    pub bytes: Vec<u8>,
    /// What the file then says, with the stamps of the page: the next version of the file.
    pub row: Vec<Arc<Block>>,
    /// Missing closing lines, without which a block would swallow its neighbours: they are to stand on the page, too (P3).
    pub closing: Edit,
}

/// The file of a page; always settled, so that it is read as what the page means (P3). `Err`: the block that cannot be
/// written so. `stamps`: for closing lines.
pub fn write(page: &Page, look: &Look, stamps: &mut Stamps) -> Result<Written, BlockId> {
    let Settled { row, source, closing } = settled(page, look, stamps)?;
    let mark = if look.byte_order_mark { "\u{feff}" } else { "" };
    Ok(Written { bytes: format!("{mark}{source}").into_bytes(), row, closing })
}

/// The file with its byte-order mark, as the row stands.
pub(crate) fn emit<'a>(row: impl Iterator<Item = &'a Block>, look: &Look) -> String {
    let mut out = if look.byte_order_mark { String::from("\u{feff}") } else { String::new() };
    emit_text(&mut out, row, look);
    out
}

pub(crate) fn emit_text<'a>(out: &mut String, row: impl Iterator<Item = &'a Block>, look: &Look) {
    let mut row = row.peekable();
    let mut above: Vec<String> = Vec::new(); // the indentation of the blocks this one may be under
    let mut is_head = true;
    while let Some(block) = row.next() {
        let form = look.form_of(block.id);
        let is_last = row.peek().is_none();
        if is_head {
            // behind a bullet as long as it says what it said there (chapter 13)
            let is_so = |f: &&AsWritten| f.bullet() == Bullet::Head || f.part().text(&f.source) == block.text();
            let form = form.filter(is_so);
            let bullet = form.map_or(Bullet::Head, AsWritten::bullet);
            let indent = form.map_or("", AsWritten::indent);
            look.push_block(out, indent, bullet, block, form, is_last);
            if bullet != Bullet::Head {
                above.push(indent.to_owned()); // nor comes a block under it
            }
            is_head = false;
        } else {
            let depth = usize::from(block.depth).min(above.len());
            let stood = form.filter(|f| f.depth == block.depth && fits(f.indent(), depth, &above));
            let indent = stood.map_or_else(|| look.indent(&above, depth), |form| form.indent().to_owned());
            look.push_block(out, &indent, look.bullet(block), block, form, is_last);
            above.truncate(depth);
            above.push(indent);
        }
    }
    match &look.tail {
        Some(tail) => out.push_str(tail),
        None if !out.is_empty() => out.push_str(&look.line_end),
        None => {}
    }
}

/// Would a block with this indentation be read at this depth?
fn fits(indent: &str, depth: usize, above: &[String]) -> bool {
    (depth == 0 || above[depth - 1].len() < indent.len())
        && above.get(depth).is_none_or(|sister| indent.len() <= sister.len())
}

impl Look {
    /// A heading that stood without a dash keeps standing so as long as it is one.
    pub(crate) fn bullet(&self, block: &Block) -> Bullet {
        if self.kind() == Kind::Org {
            return Bullet::Stars;
        }
        let was = self.form_of(block.id).map(AsWritten::bullet);
        let first = block.text().lines().next().unwrap_or_default();
        let still =
            || outline(first, Kind::Markdown).get(1).is_some_and(|p| p.bullet == Bullet::Heading && p.indent == 0);
        if was == Some(Bullet::Heading) && still() { Bullet::Heading } else { Bullet::Dash }
    }

    /// Lines that stood in the file already keep their form, and every line its line end (P2). What follows the text of
    /// the last block is the tail and not in it.
    pub(crate) fn push_block(
        &self,
        out: &mut String,
        indent: &str,
        bullet: Bullet,
        block: &Block,
        form: Option<&AsWritten>,
        is_last: bool,
    ) {
        let was = form.map(AsWritten::part);
        let source = form.map_or("", |form| &form.source);
        let old: &[Line] = was.as_ref().map_or(&[], |p| &p.lines[..p.said]);
        let stands_so = form.is_some_and(|form| form.stands_so(indent, bullet));
        let text = block.text();
        let new: Vec<&str> =
            if text.is_empty() && bullet == Bullet::Head { vec![] } else { text.split('\n').collect() };
        for (i, (stood, same)) in pair_lines(old, source, &new).into_iter().enumerate() {
            let is_first = stood.is_some_and(|l| l.prefix.start == 0);
            let kept = stood.filter(|_| same && stands_so && is_first == (i == 0)).map(|l| &source[l.prefix.clone()]);
            match (kept, i, bullet) {
                (Some(prefix), ..) => out.push_str(prefix),
                (_, _, Bullet::Head) => {}
                (_, 0, Bullet::Dash) => out.extend([indent, if new[0].is_empty() { "-" } else { "- " }]),
                (_, 0, Bullet::Stars) => out.extend([indent, " "]),
                (_, _, Bullet::Dash) if !new[i].is_empty() => out.extend([indent, "  "]),
                (_, _, Bullet::Heading) if !new[i].is_empty() => out.push_str(indent),
                _ => {}
            }
            out.push_str(new[i]);
            if !is_last || i + 1 < new.len() {
                let end = stood.map(|l| &source[l.end.clone()]).filter(|end| !end.is_empty());
                out.push_str(end.unwrap_or(&self.line_end));
            }
        }
        // a quote in Org goes on over the next heading, up to a blank line, and one that ends in an empty line up to two
        let is_quote = |part: &lsdoc::ast::Block| matches!(part, lsdoc::ast::Block::Quote { .. });
        let ends_in_quote = bullet == Bullet::Stars
            && text.contains('>')
            && crate::meaning::parts(&format!("{text}\n"), self.kind()).last().is_some_and(is_quote);
        let is_empty = |line: &str| line.trim_matches([' ', '\t', '>']).is_empty();
        let blank = usize::from(ends_in_quote) * (1 + usize::from(new.last().is_some_and(|line| is_empty(line))));
        match &was {
            _ if is_last => {}
            _ if blank > was.as_ref().map_or(0, |w| w.lines.len() - w.said) => {
                out.push_str(&self.line_end.repeat(blank))
            }
            Some(was) => was.lines[was.said..].iter().for_each(|l| out.push_str(&source[l.prefix.start..l.end.end])),
            None if bullet == Bullet::Head && !new.is_empty() => out.push_str(&self.line_end),
            None => {}
        }
    }
}

/// For each new line the old one in whose place it stands, and whether it is the same.
fn pair_lines<'a>(old: &'a [Line], source: &str, new: &[&str]) -> Vec<(Option<&'a Line>, bool)> {
    let texts: Vec<_> = old.iter().map(|l| &source[l.text.clone()]).collect();
    let mut pairs = Vec::new();
    let mut at = 0;
    for e in exchanges(&texts, new) {
        while pairs.len() < e.new.start {
            pairs.push((Some(&old[at]), true));
            at += 1;
        }
        pairs.extend(
            e.new
                .clone()
                .map(|i| (old.get(e.old.start + (i - e.new.start)).filter(|_| i - e.new.start < e.old.len()), false)),
        );
        at = e.old.end;
    }
    while pairs.len() < new.len() {
        pairs.push((Some(&old[at]), true));
        at += 1;
    }
    pairs
}

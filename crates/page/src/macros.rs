//! A user's own macros (`:macros` in the settings file, chapter 03): what `{{name one, two}}` becomes, and its marks.
use crate::paint::{Mark, Marks, painted};
use crate::{Kind, MarkKind, code_ranges};
use rules::{Block, BlockId, Stamp};
use std::ops::Range;

/// Names and what they become.
pub type Macros = [(String, String)];

/// A macro may name others, but not without end: one that comes to stand in itself stays as written.
const DEEPEST: usize = 5;
const LONGEST: usize = 10_000;

/// `$1`, `$2` … are the arguments; the place of one that is not given stays as it is.
fn filled(words: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(words.len());
    let mut rest = words;
    while let Some(at) = rest.find('$') {
        let number = &rest[at + 1..];
        let number = &number[..number.find(|c: char| !c.is_ascii_digit()).unwrap_or(number.len())];
        let end = at + 1 + number.len();
        let arg = number.parse::<usize>().ok().and_then(|n| args.get(n.checked_sub(1)?)).map(|a| a.trim());
        let bare = |a: &str| a.strip_prefix('"').and_then(|a| a.strip_suffix('"')).unwrap_or(a).to_owned();
        out.push_str(&rest[..at]);
        out.push_str(&arg.map_or_else(|| rest[at..end].to_owned(), bare));
        rest = &rest[end..];
    }
    out + rest
}

impl Marks<'_> {
    pub(crate) fn own_macro(&mut self, part: Range<usize>, name: &str, args: &[String]) {
        let Some((_, words)) = self.macros.iter().find(|(n, _)| n == name) else { return };
        let text = filled(words, args);
        if self.depth >= DEEPEST || text.is_empty() || text.len() > LONGEST {
            return;
        }
        let marks = pieces(&text).iter().flat_map(|piece| self.of_piece(&text, piece)).collect();
        self.add(part, MarkKind::Becomes { text, marks });
    }

    fn of_piece(&self, text: &str, piece: &Piece) -> Vec<Mark> {
        let mark = |part: &Range<usize>, kind| Mark { from: part.start, to: part.end, kind };
        let words = &text[piece.words.clone()];
        let block = Block::new(BlockId(Stamp::new(0, 0)), 0, words.to_owned(), Stamp::new(0, 0));
        let mut marks = Vec::new();
        if let Some(indent) = &piece.indent {
            let whole = indent.start..piece.words.end;
            marks.extend((0..=piece.depth).map(|_| mark(&whole, MarkKind::Item)));
            marks.extend((!indent.is_empty()).then(|| mark(indent, MarkKind::Sign)));
            marks.push(mark(&(indent.end..piece.words.start), MarkKind::Bullet("•".to_owned())));
        }
        let within = painted(&block, Kind::Markdown, self.macros, self.depth + 1);
        let start = piece.words.start;
        marks.extend(within.into_iter().map(|m| Mark { from: m.from + start, to: m.to + start, ..m }));
        marks
    }
}

/// What would be a block of its own in a file (chapter 03: "headings, lists or paragraphs"): each heading, and each point with its
/// lines. One block can't hold several, but a macro may become them.
struct Piece {
    words: Range<usize>,
    /// The blanks before the sign of a point.
    indent: Option<Range<usize>>,
    /// Of a point: in how many others it lies.
    depth: usize,
}

fn pieces(text: &str) -> Vec<Piece> {
    let mut pieces = vec![Piece { words: 0..0, indent: None, depth: 0 }];
    let code = code_ranges(text, Kind::Markdown);
    let (mut at, mut above) = (0, Vec::new());
    for line in text.split_inclusive('\n') {
        let words = line.trim_start_matches([' ', '\t']);
        let blanks = line.len() - words.len();
        let is_heading = blanks == 0 && words.trim_start_matches('#').starts_with(' ') && words.starts_with('#');
        let new = if code.iter().any(|code| code.contains(&at)) {
            None
        } else if words.starts_with("- ") {
            above.retain(|other| *other < blanks);
            above.push(blanks);
            Some(Piece { words: at + blanks + 2..0, indent: Some(at..at + blanks), depth: above.len() - 1 })
        } else {
            is_heading.then_some(Piece { words: at..0, indent: None, depth: 0 })
        };
        pieces.extend(new);
        at += line.len();
        if let Some(last) = pieces.last_mut() {
            last.words.end = at - usize::from(line.ends_with('\n'));
        }
    }
    pieces.retain(|p| !p.words.is_empty() || p.indent.is_some());
    pieces
}

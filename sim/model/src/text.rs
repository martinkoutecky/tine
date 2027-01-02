//! What stands in a file: a set of words. Five blocks, `a` to `e`, and of each three wordings: `a` as it was at the
//! beginning, `a+` written here, `a*` written by another program. Two wordings of one block may stand side by side (D6).

use std::fmt;
use std::ops::{BitAnd, BitOr, Sub};

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Text(pub u16);

/// The content of a file, or of a page. `None`: there is none.
pub type File = Option<Text>;

pub const NOTHING: Text = Text(0);
/// All words written here.
pub const MINE: Text = Text(0b010_010_010_010_010);
/// All words written by other programs.
pub const THEIRS: Text = Text(0b100_100_100_100_100);

impl Text {
    /// `Text::of("a b+ c*")`
    pub fn of(words: &str) -> Text {
        words.split_whitespace().fold(NOTHING, |text, w| {
            let w = w.as_bytes();
            let wording = [None, Some(b'+'), Some(b'*')].iter().position(|m| *m == w.get(1).copied()).unwrap();
            text | Text(1 << (3 * (w[0] - b'a') + wording as u8))
        })
    }
    pub fn is_empty(self) -> bool {
        self == NOTHING
    }
    pub fn has(self, all: Text) -> bool {
        (all - self).is_empty()
    }
    pub fn count(self) -> u32 {
        self.0.count_ones()
    }
    /// All wordings, there or not, of the blocks that stand here.
    pub fn blocks(self) -> Text {
        (0..5).map(|b| Text(0b111 << (3 * b))).filter(|b| !(*b & self).is_empty()).fold(NOTHING, |all, b| all | b)
    }
    pub fn last_block(self) -> Text {
        (0..5).rev().map(|b| Text(0b111 << (3 * b))).find(|b| !(*b & self).is_empty()).unwrap_or(NOTHING)
    }
    /// What stands in the file when only its first half has been written.
    pub fn first_half(self) -> Text {
        self - self.last_block()
    }
    /// Its first blocks.
    pub fn first(self, blocks: u8) -> Text {
        let all = (0..5).map(|b| Text(0b111 << (3 * b)) & self).filter(|b| !b.is_empty());
        all.take(blocks as usize).fold(NOTHING, |text, b| text | b)
    }
    /// The block written anew by somebody (`who` is `MINE` or `THEIRS`), in the place of what stood there.
    pub fn with(self, block: Text, who: Text) -> Text {
        (self - block.blocks()) | (block.blocks() & who)
    }
}

impl BitOr for Text {
    type Output = Text;
    fn bitor(self, other: Text) -> Text {
        Text(self.0 | other.0)
    }
}
impl BitAnd for Text {
    type Output = Text;
    fn bitand(self, other: Text) -> Text {
        Text(self.0 & other.0)
    }
}
impl Sub for Text {
    type Output = Text;
    fn sub(self, other: Text) -> Text {
        Text(self.0 & !other.0)
    }
}
impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let words = (0..15).filter(|i| self.0 & (1 << i) != 0);
        let words = words.map(|i| format!("{}{}", (b'a' + i / 3) as char, ["", "+", "*"][i as usize % 3]));
        write!(f, "\"{}\"", words.collect::<Vec<_>>().join(" "))
    }
}

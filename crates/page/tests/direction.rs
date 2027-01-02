//! Which way a block is read (chapter 18).
use page::{Direction, Kind, direction};
use rules::{Block, BlockId, Stamp};

#[test]
fn the_first_real_word_decides() {
    use Direction::{LeftToRight as Left, RightToLeft as Right};
    for (text, way) in [
        ("hello #work `x`", Some(Left)),
        ("[[Garden]]", Some(Left)),
        ("TODO ", None),
        ("12 - 3", None),
        ("", None),
        ("سلام دنیا", Some(Right)),
        ("hello سلام", Some(Left)),
        ("TODO שלום", Some(Right)),
        ("TODO [#A] שלום", Some(Right)),
        ("[[Garden]] نور", Some(Right)),
        ("#work سلام", Some(Right)),
        ("`code` مرحبا", Some(Right)),
        ("[label](https://example.org) سلام", Some(Right)),
        ("https://example.org سلام", Some(Right)),
        ("123 ... #باغ tree", Some(Left)),
        ("#باغ", Some(Right)),
        ("TODO [[قایق]]", Some(Right)),
        ("#+BEGIN_NOTE\nیادداشت\n#+END_NOTE", Some(Right)),
        ("> [!NOTE]\n> یادداشت", Some(Right)),
        ("**bold** سلام", Some(Left)),
        ("۳۲، **سلام**", Some(Right)),
        ("> שלום", Some(Right)),
        ("پدر\nchild", Some(Right)),
        ("```\nx\n```\nسلام", Some(Right)),
        ("template:: form\nسلام", Some(Right)),
        ("\u{200f}hello", Some(Right)),
        ("\u{200e}שלום", Some(Left)),
        ("TODO \u{200e}שלום", Some(Left)),
    ] {
        let block = Block::new(BlockId(Stamp::new(0, 1)), 0, text.to_owned(), Stamp::new(0, 2));
        assert_eq!(direction(&block, Kind::Markdown), way, "{text}");
    }
}

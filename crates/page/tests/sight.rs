//! Where words stand in what one sees of a text (chapter 07).
use page::{Kind, Sought, sight};
use rules::{Block, BlockId, Stamp};

fn found<'a>(text: &'a str, sought: &str, exactly: bool) -> Vec<&'a str> {
    let block = Block::new(BlockId(Stamp::new(1, 1)), 1, text.to_owned(), Stamp::new(1, 2));
    let sight = sight(&block, Kind::Markdown, &[], false);
    let places = sight.places(&Sought { text: sought.to_owned(), exactly }, false);
    places.into_iter().map(|p| &text[p.part]).collect()
}

#[test]
fn case_and_accents() {
    assert_eq!(found("Résumé, resume", "resume", false), ["Résumé", "resume"]);
    assert_eq!(found("Résumé, resume, Resume", "resume", true), ["resume"]);
    assert_eq!(found("cafe\u{301} cafe caf\u{e9}", "cafe", true), ["cafe"]);
    assert_eq!(found("cafe\u{301} cafe caf\u{e9}", "caf\u{e9}", true), ["cafe\u{301}", "caf\u{e9}"]);
    assert_eq!(found("Łódź ｌｏｄｚ", "lodz", false), ["Łódź", "ｌｏｄｚ"]);
}

#[test]
fn each_by_itself() {
    assert_eq!(found("aaaaa", "aa", false), ["aa", "aa"]);
    assert_eq!(found("aaaaa", "aa", true), ["aa", "aa"]);
    assert_eq!(found("anything", "", false), [""; 0]);
}

#[test]
fn only_what_is_seen() {
    assert_eq!(found("[pier](https://pier.org) pier", "pier", false), ["pier", "pier"]);
    assert_eq!(found("**pi**er", "pier", false), ["pi**er"]);
    assert_eq!(found("**pier**", "**", false), [""; 0]);
    assert_eq!(found("the ![pier](../assets/pier.png) pier", "pier", false), ["pier"]);
    assert_eq!(found("a `pier` and [[the pier]] #pier", "pier", false), ["pier"; 3]);
    assert_eq!(found("a\nid:: pier\nberth:: pier", "pier", false), ["pier"]);
    assert_eq!(found("one piece", "or -piece", false), [""; 0]);
}

//! What its file says of a page, the page says too, also where nobody has left the block that says it (chapter 13).
use authority::{Erase, Leave, Letters, Message, News, OfCore, PutBack, Spot, Type, UndoWhich, What};
use page::{Kind, read};
use sim_world::*;
use std::path::Path;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const A: &str = "/graph/pages/a.md";
const SECOND: Duration = Duration::from_secs(1);

fn does(tine: &mut Tine, row: &mut Row, what: What) {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    assert_eq!(row.answers(tine, wish), ["done"]);
}
/// After a while the page is the one that would be read from its file, with this text in its head.
fn is_as_its_file(tine: &mut Tine, head: &str) {
    passes(tine, 5 * SECOND);
    let file = tine.env.text(A).unwrap();
    let read = read(file.as_bytes(), Kind::Markdown, &mut rules::Stamps::of(77)).row;
    let page = page(tine, "a");
    let all = page::in_file(&page);
    let here: Vec<_> = all.iter().filter(|b| b.is_here()).map(|b| (b.depth, b.text())).collect();
    assert_eq!(here, read.iter().map(|b| (b.depth, b.text())).collect::<Vec<_>>(), "{file:?}");
    assert_eq!(here[0].1, head);
}

#[test]
fn another_program_takes_away_what_stood_above() {
    let files = [("pages/a.md", "- one\n- type:: x\n- two\n"), ("pages/b.md", "- three\n")];
    let another = |env: &Env| {
        env.sleep(20 * SECOND);
        actors::syncthing(env, Path::new(A), None, Some("- type:: x\n- two\n")).unwrap();
    };
    lives_with(&files, another, |tine| {
        passes(tine, 10 * SECOND);
        assert_eq!(page(tine, "a").blocks().count(), 3);
        passes(tine, 15 * SECOND);
        is_as_its_file(tine, "type:: x");
        closes(tine);
    });
}

/// He takes away the row above, and at the same time somebody here the words that made it a block.
#[test]
fn two_take_away_what_made_it_a_block() {
    let files = [("pages/a.md", "- one\n- type:: x\n  words\n- two\n")];
    let another = |env: &Env| {
        env.sleep(20 * SECOND);
        actors::syncthing(env, Path::new(A), None, Some("- type:: x\n  words\n- two\n")).unwrap();
    };
    lives_with(&files, another, |tine| {
        let mut row = Row::of(tine);
        tine.until(|t| t.env.text(A).is_some_and(|text| !text.contains("one")));
        let there = page(tine, "a");
        let block = there.blocks().nth(1).unwrap();
        let letters = Letters { page: there.id, block: block.id, runs: block.letters(8..14) };
        does(tine, &mut row, What::Erase(Erase { letters }));
        is_as_its_file(tine, "type:: x");
        closes(tine);
    });
}

/// The cursor is nowhere: he has left the block before, and what he wrote then goes again.
#[test]
fn undo_takes_away_what_made_it_a_block() {
    lives_with(
        &[("pages/a.md", "- \n- two\n")],
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let there = page(tine, "a");
            let block = there.blocks().next().unwrap().id;
            let types = |tine: &Tine, text: &str| {
                let there = page(tine, "a");
                let first = there.blocks().next().unwrap();
                let spot = Spot { page: there.id, block, behind: first.behind(first.text().len()) };
                What::Type(Type { spot, text: text.into(), instead_of: None })
            };
            let first = types(tine, "type:: x");
            does(tine, &mut row, first);
            passes(tine, 20 * SECOND);
            let second = types(tine, "\nwords");
            does(tine, &mut row, second);
            does(tine, &mut row, What::Leave(Leave { page: there.id, block, state: None, astray: 0 }));
            assert_eq!(text(tine, "a"), "- type:: x\n  words\n- two\n");
            does(tine, &mut row, undo());
            is_as_its_file(tine, "type:: x");
            does(tine, &mut row, What::OfCore(OfCore::Redo(UndoWhich::default())));
            assert!(text(tine, "a").contains("words"));
            does(tine, &mut row, undo());
            does(tine, &mut row, undo());
            passes(tine, 5 * SECOND);
            assert_eq!(tine.env.text(A).unwrap(), "- \n- two\n");
            closes(tine);
        },
    );
}

/// The text of a page that another program deleted begins the page again as it was, also if it says nothing else.
#[test]
fn a_kept_text_has_its_head() {
    for file in ["- type:: x\n- two\n", "- type:: x\n"] {
        lives_with(
            &[("pages/a.md", file)],
            |_| {},
            move |tine| {
                let mut row = Row::of(tine);
                tine.env.remove(Path::new(A)).unwrap();
                passes(tine, 15 * SECOND);
                tine.takes(Message::KeptTexts { sender: row.me });
                let kept = |t: &Tine| {
                    t.heard
                        .iter()
                        .rev()
                        .find_map(|(_, n)| if let News::Kept(k) = n { Some(k.first()?.id) } else { None })
                };
                tine.until(|t| kept(t).is_some());
                let text = kept(tine).unwrap();
                does(tine, &mut row, What::OfCore(OfCore::PutBack(PutBack { text })));
                is_as_its_file(tine, "type:: x");
                closes(tine);
            },
        );
    }
}

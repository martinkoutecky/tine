//! What Undo and Redo take, and what others have written there since (T8, T9, C6; S102, S104, S108 to S117).
use acts::{Answers, News, OfCore, Seen, Step, Told, UndoWhich, What};
use authority::Message;
use page::{Kind, print_of};
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const SECOND: Duration = Duration::from_secs(1);
const A: &str = "/graph/pages/a.md";

fn does(tine: &mut Tine, row: &mut Row, what: What) -> String {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    row.answers(tine, wish).pop().unwrap()
}
fn redo() -> What {
    What::OfCore(OfCore::Redo(UndoWhich::default()))
}
fn deletes_last(tine: &Tine) -> What {
    let page = page(tine, "a");
    let last = page.blocks().last().unwrap();
    What::Delete(acts::Delete {
        page: page.id,
        blocks: vec![Seen { block: last.id, print: print_of(last, Kind::Markdown) }],
        unseen: false,
    })
}
fn deletes_page(tine: &Tine) -> What {
    let page = page(tine, "a");
    What::DeletePage(acts::DeletePage { page: page.id, print: page::print_of_page(&page), called: None })
}
/// Another program writes this, and Tine has it.
fn another_writes(tine: &mut Tine, text: &str) {
    passes(tine, 6 * SECOND);
    tine.env.put(A, text);
    passes(tine, 12 * SECOND);
    assert_eq!(self::text(tine, "a"), text);
}
fn is_dropped(answer: &str) {
    assert!(answer.contains("ChangedByOthers"), "he is told: {answer}");
}

#[test]
fn redo_of_a_deletion_leaves_what_another_has_written_there() {
    // in the block, and under it
    for others in ["- one\n- two IMPORTANT\n", "- one\n- two\n\t- IMPORTANT\n"] {
        lives(move |tine| {
            let mut row = Row::of(tine);
            let deletion = deletes_last(tine);
            assert_eq!(does(tine, &mut row, deletion), "done");
            assert_eq!(does(tine, &mut row, undo()), "done");
            another_writes(tine, others);
            is_dropped(&does(tine, &mut row, redo()));
            closes(tine);
            assert_eq!(tine.env.text(A).as_deref(), Some(others));
        });
    }
}

#[test]
fn redo_of_a_deletion_that_nobody_has_touched_takes_it_away_again() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let deletion = deletes_last(tine);
        assert_eq!(does(tine, &mut row, deletion), "done");
        assert_eq!(does(tine, &mut row, undo()), "done");
        another_writes(tine, "- one IMPORTANT\n- two\n");
        assert_eq!(does(tine, &mut row, redo()), "done");
        assert_eq!(text(tine, "a"), "- one IMPORTANT\n");
        closes(tine);
    });
}

/// Letters that come late bring a deleted block back (R5); their Undo sends it away again, but not with another's words.
#[test]
fn undo_of_typing_that_brought_a_block_back_leaves_what_another_has_written_there() {
    lives(|tine| {
        let (mut row, mut other) = (Row::of(tine), Row::of(tine));
        let late = types(tine, "a", " mine");
        let deletion = deletes_last(tine);
        assert_eq!(does(tine, &mut row, deletion), "done");
        assert_eq!(does(tine, &mut other, late), "done");
        another_writes(tine, "- one\n- two mine IMPORTANT\n");
        is_dropped(&does(tine, &mut other, undo()));
        closes(tine);
        assert_eq!(tine.env.text(A).as_deref(), Some("- one\n- two mine IMPORTANT\n"));
    });
}

#[test]
fn redo_of_a_page_s_deletion_leaves_what_another_has_written_on_it() {
    for others in ["- one\n- two IMPORTANT\n", "- one\n- two\n- IMPORTANT\n"] {
        lives(move |tine| {
            let mut row = Row::of(tine);
            let deletion = deletes_page(tine);
            assert_eq!(does(tine, &mut row, deletion), "done");
            passes(tine, 6 * SECOND);
            assert_eq!(does(tine, &mut row, undo()), "done");
            another_writes(tine, others);
            is_dropped(&does(tine, &mut row, redo()));
            closes(tine);
            assert_eq!(tine.env.text(A).as_deref(), Some(others));
        });
    }
}

/// What the wish has done, and what was told of it: the step by which a notice takes it back.
fn done(tine: &mut Tine, row: &mut Row, what: What) -> (Step, Vec<Told>) {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    let mine = Answers::Wish { sender: row.me, number: wish };
    let accepted = tine.heard.iter().find_map(|(to, news)| match news {
        News::Accepted(a) if *to == row.me && a.answers == mine => Some((Step(a.revision), a.told.clone())),
        _ => None,
    });
    accepted.unwrap_or_else(|| panic!("{:?}", row.answers(tine, wish)))
}
fn takes_back(step: Step) -> What {
    What::OfCore(OfCore::Undo(UndoWhich { page: None, step: Some(step) }))
}
fn only_on(tine: &Tine, name: &str) -> UndoWhich {
    UndoWhich { page: Some(page(tine, name).id), step: None }
}

/// The notice of a deletion takes back that and no typing since, and says so once.
#[test]
fn a_notice_takes_back_its_own_step_though_more_was_done_since() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let earlier = types(tine, "b", " before");
        done(tine, &mut row, earlier);
        let What::Delete(delete) = deletes_last(tine) else { unreachable!() };
        let (step, _) = done(tine, &mut row, What::Delete(delete));
        let since = types(tine, "a", " since");
        done(tine, &mut row, since);
        done(tine, &mut row, takes_back(step));
        assert_eq!((text(tine, "a"), text(tine, "b")), ("- one since\n- two\n".into(), "- three before\n".into()));
        assert_eq!(does(tine, &mut row, takes_back(step)), "StepIsGone");
        assert_eq!(does(tine, &mut row, undo()), "done"); // the letters, and nothing older
        assert_eq!((text(tine, "a"), text(tine, "b")), ("- one\n- two\n".into(), "- three before\n".into()));
        closes(tine);
    });
}

/// What went that the window did not show, and a page: he is told, and the notice is no longer true when it is back.
#[test]
fn what_is_told_of_a_deletion_is_no_longer_so_after_its_undo() {
    lives_with(
        &[("pages/a.md", "- one\n\t- two\n\t\t- three\n")],
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let all: Vec<Seen> = {
                let page = page(tine, "a");
                page.blocks().map(|b| Seen { block: b.id, print: print_of(b, Kind::Markdown) }).collect()
            };
            let page = page(tine, "a").id;
            for cut in [false, true] {
                let blocks = all.clone();
                let what = match cut {
                    false => What::Delete(acts::Delete { page, blocks, unseen: true }),
                    true => What::Cut(acts::Cut { page, blocks, unseen: true }),
                };
                let went = vec![Told::Went { cut, under: 2, several: false }];
                let (step, told) = done(tine, &mut row, what);
                assert_eq!(told, went);
                assert_eq!(done(tine, &mut row, takes_back(step)).1, []);
                assert_eq!(done(tine, &mut row, redo()).1, went, "Redo tells it again");
                done(tine, &mut row, undo());
            }
            let deletion = deletes_page(tine);
            let (step, told) = done(tine, &mut row, deletion);
            assert_eq!(told, [Told::PageDeleted { name: "a".into() }]);
            done(tine, &mut row, takes_back(step));
            assert_eq!(text(tine, "a"), "- one\n\t- two\n\t\t- three\n");
            closes(tine);
        },
    );
}

#[test]
fn undo_held_to_a_page_passes_over_the_others() {
    lives(|tine| {
        let mut row = Row::of(tine);
        for (name, word) in [("a", " x"), ("b", " y")] {
            let what = types(tine, name, word);
            done(tine, &mut row, what);
        }
        let (on_a, on_b) = (only_on(tine, "a"), only_on(tine, "b"));
        let texts = |tine: &Tine| (text(tine, "a"), text(tine, "b"));
        assert_eq!(does(tine, &mut row, What::OfCore(OfCore::Undo(on_a.clone()))), "done");
        assert_eq!(texts(tine), ("- one\n- two\n".into(), "- three y\n".into()));
        assert_eq!(does(tine, &mut row, What::OfCore(OfCore::Undo(on_a.clone()))), "NothingToUndoHere");
        assert_eq!(does(tine, &mut row, What::OfCore(OfCore::Redo(on_b))), "NothingToRedoHere");
        assert_eq!(does(tine, &mut row, What::OfCore(OfCore::Redo(on_a))), "done");
        assert_eq!(texts(tine), ("- one\n- two x\n".into(), "- three y\n".into()));
        closes(tine);
    });
}

/// S102, S104, S115: his old text is not put over the newer one; that step is dropped with a word, and the next Undo takes the
/// one before.
#[test]
fn where_another_has_written_over_it_the_step_is_dropped() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let other = types(tine, "b", " mine");
        done(tine, &mut row, other);
        let word = types(tine, "a", " my words");
        done(tine, &mut row, word);
        another_writes(tine, "- one\n- two my own words (approved)\n");
        is_dropped(&does(tine, &mut row, undo()));
        assert_eq!(text(tine, "a"), "- one\n- two my own words (approved)\n");
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(text(tine, "b"), "- three\n");
        assert_eq!(does(tine, &mut row, undo()), "NothingToUndo");
        closes(tine);
        assert_eq!(tine.env.text(A).as_deref(), Some("- one\n- two my own words (approved)\n"));
    });
}

/// S110: the block comes back with its id, and the page that referred to it stays as the other program has written it.
#[test]
fn a_deleted_block_comes_back_beside_what_another_did_to_its_references() {
    const SOURCE: &str = "- source\n  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n";
    let refers = "- see ((6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001))\n";
    lives_with(
        &[("pages/a.md", SOURCE), ("pages/r.md", refers)],
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let deletion = deletes_last(tine);
            let (_, told) = done(tine, &mut row, deletion);
            assert!(matches!(told[..], [Told::LinksLeadNowhere { links: 1, .. }]), "{told:?}");
            passes(tine, 6 * SECOND);
            let new = "- other\n- anew ((6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001))\n";
            tine.env.put("/graph/pages/r.md", new);
            passes(tine, 12 * SECOND);
            done(tine, &mut row, undo());
            assert_eq!((text(tine, "a").as_str(), text(tine, "r").as_str()), (SOURCE, new));
            closes(tine);
        },
    );
}

/// S111: two wordings of one block stand after he and another have changed the same word; Undo takes his back, and theirs stays.
#[test]
fn undo_after_a_join_of_two_wordings_leaves_theirs() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let page = page(tine, "a");
        let last = page.blocks().last().unwrap();
        let place = rules::Letters { page: page.id, block: last.id, runs: last.letters(0..3) };
        let what = What::Replace(acts::Replace { parts: vec![place], text: "mine".into() });
        let wish = row.wishes(tine, what);
        row.until_done(tine, wish);
        assert_eq!(text(tine, "a"), "- one\n- mine\n");
        tine.env.put(A, "- one\n- theirs\n"); // he had not seen it
        passes(tine, 12 * SECOND);
        let both = text(tine, "a");
        assert!(both.contains("mine") && both.contains("theirs"), "{both}");
        let answer = does(tine, &mut row, undo());
        let left = text(tine, "a");
        assert!(left.contains("theirs"), "{answer}: {left}");
        assert_eq!(left.contains("mine"), answer != "done", "{answer}: {left}");
        closes(tine);
        assert!(tine.env.text(A).unwrap().contains("theirs"));
    });
}

/// S137: a word that was being composed goes by one Undo, with nothing before it, and Redo brings it back once.
#[test]
fn undo_takes_the_composed_word_and_nothing_before_it() {
    lives(|tine| {
        let mut row = Row::of(tine);
        let before = types(tine, "a", " abc ");
        done(tine, &mut row, before);
        for letters in ["d", "ef"] {
            let what = types(tine, "a", letters);
            let mut wish = row.wish(tine, what);
            wish.given.composition = Some(1);
            row.number += 1;
            tine.takes(Message::Submit { sender: row.me, number: row.number, wish });
            row.until_done(tine, row.number);
        }
        assert_eq!(text(tine, "a"), "- one\n- two abc def\n");
        done(tine, &mut row, undo());
        assert_eq!(text(tine, "a"), "- one\n- two abc \n");
        done(tine, &mut row, redo());
        assert_eq!(text(tine, "a"), "- one\n- two abc def\n");
        closes(tine);
    });
}

/// Row 57, Q-NEW-ROW: between the empty row of a table and what is written in it first, whatever the column, there is no step.
#[test]
fn a_row_of_a_table_and_the_first_thing_in_it_are_one_step() {
    let before = "- one\n- two\n";
    for (is_value, first, whole) in [
        (false, "- one\n- two\n\t- saw\n", "- one\n- two\n\t- saw it\n"),
        (true, "- one\n- two\n\t-\n\t  owner:: Jan\n", ""),
    ] {
        lives(move |tine| {
            let (mut row, mut other) = (Row::of(tine), Row::of(tine));
            let two = page(tine, "a").blocks().last().unwrap().id;
            let new = |at| What::NewBlock(acts::NewBlock { page: page(tine, "a").id, blocks: vec![two], at });
            let new = [acts::NewAt::AsRow, acts::NewAt::Under].map(new);
            let first_in = |tine: &Tine| match is_value {
                false => types(tine, "a", "saw"),
                true => What::SetProperty(acts::SetProperty {
                    page: page(tine, "a").id,
                    block: Some(page(tine, "a").blocks().last().unwrap().id),
                    name: page::PropertyName::of("owner"),
                    value: Some("Jan".into()),
                    sent: None,
                }),
            };
            done(tine, &mut row, new[0].clone());
            let what = first_in(tine);
            done(tine, &mut row, what);
            assert_eq!(text(tine, "a"), first);
            if !is_value {
                let more = types(tine, "a", " it");
                done(tine, &mut row, more);
                assert_eq!(text(tine, "a"), whole);
                done(tine, &mut row, undo());
                assert_eq!(text(tine, "a"), first, "the next word is a step of its own");
            }
            done(tine, &mut row, undo());
            assert_eq!(text(tine, "a"), before);
            done(tine, &mut row, redo());
            assert_eq!(text(tine, "a"), first);
            done(tine, &mut row, undo());
            // nothing was written in it; then somebody else writes there; a block of the outline
            let empty = "- one\n- two\n\t-\n";
            done(tine, &mut row, new[0].clone());
            done(tine, &mut row, undo());
            assert_eq!(text(tine, "a"), before);
            done(tine, &mut row, new[0].clone());
            let what = first_in(tine);
            done(tine, &mut other, what);
            done(tine, &mut row, undo());
            assert_eq!(text(tine, "a").replace("- \n", "-\n"), empty, "it goes by itself");
            done(tine, &mut row, undo());
            assert_eq!(text(tine, "a"), before);
            done(tine, &mut row, new[1].clone());
            let what = first_in(tine);
            done(tine, &mut row, what);
            done(tine, &mut row, undo());
            assert_eq!(text(tine, "a").replace("- \n", "-\n"), empty, "as with Enter");
            closes(tine);
        });
    }
}

/// What a second window wrote there before the first one's first letter is a step of its own, and stays.
#[test]
fn undo_in_a_new_row_leaves_what_another_window_wrote_there_first() {
    lives(|tine| {
        let (mut row, mut other) = (Row::of(tine), Row::of(tine));
        let a = page(tine, "a");
        let blocks = vec![a.blocks().last().unwrap().id];
        done(tine, &mut row, What::NewBlock(acts::NewBlock { page: a.id, blocks, at: acts::NewAt::AsRow }));
        let theirs = types(tine, "a", "theirs");
        done(tine, &mut other, theirs);
        let mine = types(tine, "a", " mine");
        done(tine, &mut row, mine);
        assert_eq!(text(tine, "a"), "- one\n- two\n\t- theirs mine\n");
        done(tine, &mut row, undo());
        assert_eq!(text(tine, "a"), "- one\n- two\n\t- theirs\n");
        closes(tine);
    });
}

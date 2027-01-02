//! What is meant by a place, a selection or a word is what stood there when the hand was at it, whatever comes meanwhile.
mod small;
use acts::{Nest, What};
use near::Caret;
use small::*;

/// A block that shows nothing has hidden lines all the same: the composed word stands before them, in a line of its own.
#[test]
fn composed_before_hidden_lines() {
    for hidden in ["id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001", "collapsed:: true"] {
        for answer_first in [false, true] {
            let mut core = Core::of(&[&format!("- x\n- {hidden}\n- y\n")]);
            let mut me = Screen::of(&core, ME, &[PAGE]);
            let at = me.at("|");
            me.goes(Some(at));
            me.near.hold(1, at.block);
            me.types(at, 0, "n");
            if answer_first {
                me.sends(&mut core).into_iter().for_each(|news| me.hear(news));
            }
            let done = me.near.reads(at, &me.rows[&1][1].text.clone(), None, 0, now());
            assert_eq!(done.submit, [], "nothing has changed on the screen");
            me.done(done);
            let released = me.near.release();
            me.draw(released);
            me.goes(None);
            me.sends(&mut core).into_iter().for_each(|news| me.hear(news));
            assert_eq!(core.text(PAGE), format!("x\nn/{hidden}\ny\n"));
        }
    }
}

/// `<abc>` in the first section: the row in which these letters are selected, with the cursor at the `|`: `<abc|>` or `<|abc>`.
fn selects(screen: &mut Screen, text: &str) {
    let plain = text.replace(['<', '>', '|'], "");
    let at = |sign| text[..text.find(sign).unwrap()].replace(['<', '>', '|'], "").encode_utf16().count();
    let row = screen.at(&format!("|{plain}"));
    let head = at('|');
    let anchor = if head == at('<') { at('>') } else { at('<') };
    let done = screen.near.select(Caret { at: head, ..row }, anchor, now());
    screen.done(done);
    assert_eq!((screen.caret.unwrap().at, screen.last.anchor), (head, Some(anchor)));
}
/// What is selected on the screen.
fn selected(screen: &Screen) -> Option<String> {
    let (at, anchor) = (screen.caret?, screen.last.anchor?);
    let row = screen.rows[&at.section].iter().find(|r| r.block == at.block)?;
    let units: Vec<u16> = row.text.encode_utf16().collect();
    Some(String::from_utf16(&units[at.at.min(anchor)..at.at.max(anchor)]).unwrap())
}
fn both_hear(core: &mut Core, from: usize, screens: &mut [Screen; 2]) {
    for news in screens[from].sends(core) {
        screens.iter_mut().for_each(|s| s.hear(news.clone()));
    }
}
fn two(source: &str) -> (Core, [Screen; 2]) {
    let core = Core::of(&[source]);
    let screens = [Screen::of(&core, ME, &[PAGE]), Screen::of(&core, YOU, &[PAGE])];
    (core, screens)
}
/// Letters come in place of what is selected.
fn over(screen: &mut Screen, text: &str) {
    let (at, anchor) = (screen.caret.unwrap(), screen.last.anchor.unwrap());
    screen.types(Caret { at: at.at.min(anchor), ..at }, at.at.max(anchor), text);
}

/// Somebody else's letters between those that are selected stay when these are typed over (R4), whichever way they were selected.
#[test]
fn what_comes_into_a_selection_stays() {
    for sign in ["<abcdef|>", "<|abcdef>"] {
        for composes in [false, true] {
            let (mut core, mut both) = two("- abcdef\n");
            selects(&mut both[0], sign);
            let at = both[1].at("ab|cdef");
            both[1].goes(Some(at));
            both[1].writes("NEW");
            both_hear(&mut core, 1, &mut both);
            assert_eq!(selected(&both[0]).unwrap(), "abNEWcdef");
            if composes {
                both[0].near.hold(1, at.block);
            }
            over(&mut both[0], "z");
            let released = both[0].near.release();
            both[0].draw(released);
            assert_eq!(both[0].shows(), "- z|NEW\n");
            both_hear(&mut core, 0, &mut both);
            assert_eq!(core.text(PAGE), "zNEW\n");
        }
    }
}

/// What his own act puts among them is selected too, as the blanks with which lines of code go further in, before the answer and after
/// it: the next letter stands in place of all. Another's letters stay all the same.
#[test]
fn what_he_puts_into_a_selection_himself_is_selected() {
    let code = |lines: &str| format!("```\n{lines}\n```");
    let goes_in = |me: &mut Screen| {
        let (at, anchor) = (me.caret.unwrap(), me.last.anchor.unwrap());
        let part = me.near.part(Caret { at: at.at.min(anchor), ..at }, at.at.max(anchor)).unwrap();
        let (spot, over) = (part.at, Some(part.letters));
        me.wishes(What::Nest(Nest { spot, over, page: spot.page, block: spot.block, out: false }));
    };
    for (sign, before) in [("<a\nb|>", ""), ("<|a\nb>", ""), ("x<a\nb|>", "    x")] {
        for answer_first in [false, true] {
            for other in ["", "NEW"] {
                let plain = sign.replace(['<', '>', '|'], "");
                let source = format!("- {}\n", code(&plain).replace('\n', "\n  "));
                let (mut core, mut both) = two(&source);
                selects(&mut both[0], &code(sign));
                goes_in(&mut both[0]);
                if answer_first {
                    both_hear(&mut core, 0, &mut both);
                }
                let all = if before.is_empty() { "    a\n    b" } else { "a\n    b" };
                assert_eq!(selected(&both[0]).as_deref(), Some(all), "{sign}");
                if !other.is_empty() {
                    both_hear(&mut core, 0, &mut both);
                    let at = both[1].at(&code(&format!("{before}{all}")).replace("\n    b", "\n  |  b"));
                    both[1].goes(Some(at));
                    both[1].writes(other);
                    both_hear(&mut core, 1, &mut both);
                }
                over(&mut both[0], "z");
                both_hear(&mut core, 0, &mut both);
                let wanted = format!("{}\n", code(&format!("{before}z{other}")).replace('\n', "/"));
                assert_eq!(core.text(PAGE), wanted, "{sign} {answer_first}");
            }
        }
    }
}

/// The letters stay selected, not the words that look like them, nor what comes at their edges.
#[test]
fn the_same_word_put_before_is_not_selected() {
    let (mut core, mut both) = two("- catdog\n");
    selects(&mut both[0], "<cat|>dog");
    let at = both[1].at("|catdog");
    both[1].goes(Some(at));
    both[1].writes("catX");
    both_hear(&mut core, 1, &mut both);
    assert_eq!((both[0].caret.unwrap().at, both[0].last.anchor), (7, Some(4)));
    over(&mut both[0], "");
    both_hear(&mut core, 0, &mut both);
    assert_eq!(core.text(PAGE), "catXdog\n");
}

/// If they come apart, those in the row with the cursor are selected; if they go, only the cursor is left.
#[test]
fn a_selection_that_is_split_or_goes() {
    let (mut core, mut both) = two("- abcdef\n");
    selects(&mut both[0], "<abcdef|>");
    let at = both[1].at("ab|cdef");
    both[1].goes(Some(at));
    both[1].enters();
    both_hear(&mut core, 1, &mut both);
    assert_eq!(selected(&both[0]).unwrap(), "cdef");
    let at = both[1].at("|cdef");
    both[1].types(at, 4, "");
    both_hear(&mut core, 1, &mut both);
    assert_eq!((both[0].shows().as_str(), both[0].last.anchor), ("- ab\n- |\n", None));
}

/// What waits goes to its letter: where that went, where it stood if it is gone, and into its block if that was deleted (R2, R5).
#[test]
fn a_place_is_found_again() {
    type Does = fn(&mut Screen);
    let cases: [(Does, &str); 4] = [
        (|s| s.types(s.at("abcde|f"), 6, ""), "abcde!\nhere\n"),
        (
            |s| {
                s.goes(Some(s.at("abc|def")));
                s.enters()
            },
            "abc\ndef!\nhere\n",
        ),
        (|s| s.types(s.at("|abcdef"), 6, ""), "!\nhere\n"),
        (
            |s| {
                let (page, blocks) = (PAGE, s.near.seen(1, &[s.block("abcdef")]));
                s.wishes(acts::What::Delete(acts::Delete { page, blocks, unseen: false }))
            },
            "abcdef!\nhere\n",
        ),
    ];
    for (does, becomes) in cases {
        let (mut core, mut both) = two("- abcdef\n- here\n");
        let at = both[0].at("here|");
        both[0].goes(Some(at));
        let place = both[0].near.stamped(both[0].at("abcdef|"), None).unwrap();
        does(&mut both[1]);
        both_hear(&mut core, 1, &mut both);
        let done = both[0].near.go_to(None, &place, false, now()).unwrap();
        both[0].done(done);
        both[0].writes("!");
        both_hear(&mut core, 0, &mut both);
        assert_eq!(core.text(PAGE), becomes);
    }
}

/// What waited when a place was named comes before that, also where both are behind the same letter; what another writes there comes
/// behind it, and the start of a row stays the start.
#[test]
fn a_place_is_behind_what_waited_before_it() {
    for (place, others, in_turn, becomes) in [
        ("abcdef|", false, true, "abcdefxy!\nhere\n"),
        ("abc|def", false, true, "abcxy!def\nhere\n"),
        ("|abcdef", false, true, "!xyabcdef\nhere\n"),
        ("abcdef|", true, true, "abcdef!xy\nhere\n"),
        ("abcdef|", false, false, "abcdef!xy\nhere\n"),
    ] {
        let (mut core, mut both) = two("- abcdef\n- here\n");
        let at = both[0].at(place);
        let kept = both[0].near.stamped(at, None).unwrap();
        let who = usize::from(others);
        both[who].goes(Some(at));
        both[who].writes("x");
        both[who].writes("y");
        both_hear(&mut core, who, &mut both);
        let done = both[0].near.go_to(None, &kept, in_turn, now()).unwrap();
        both[0].done(done);
        both[0].writes("!");
        both_hear(&mut core, 0, &mut both);
        assert_eq!(core.text(PAGE), becomes, "{place} {others} {in_turn}");
    }
}

/// Only a line end was cut: pasted over a word it stands in the place of that, and what is typed next behind it.
#[test]
fn a_line_end_is_pasted() {
    let mut core = Core::of(&["- left\n  right\n- keep\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let at = me.at("|keep");
    me.goes(Some(at));
    me.pastes(at, 4, "\n", None);
    me.writes("TAIL");
    me.sends(&mut core);
    assert_eq!(core.text(PAGE), "left/right\n/TAIL\n");
}

/// Whoever waits for an Undo no longer keeps his cursor when it comes (W6).
#[test]
fn an_undo_that_nobody_waits_for() {
    use acts::{Accepted, Answers, Cursor, News, OfCore, UndoWhich, What, Who};
    let mut core = Core::of(&["- oneX\n- two\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    let at = me.at("one|X");
    let (spot, letters) = (me.near.spot(at).unwrap(), me.near.part(at, 4).unwrap().letters);
    me.goes(Some(me.at("two|")));
    me.wishes(What::OfCore(OfCore::Undo(UndoWhich::default())));
    assert!(me.last.waits);
    let shown = me.near.waits_no_longer();
    me.draw(shown);
    assert!(!me.last.waits);
    me.goes(Some(me.at("|two")));
    let number = me.out.remove(0).number;
    let edit = rules::Edit(vec![rules::Change::Erase { letters }]);
    core.pages = rules::apply(&core.pages, &edit);
    let answers = Answers::Wish { sender: ME, number };
    let cursor = Cursor::At(spot);
    me.hear(News::Accepted(Accepted {
        revision: 1,
        answers,
        from: Who::Me,
        because_of: None,
        edit,
        whole: vec![],
        cursor,
        told: vec![],
    }));
    assert_eq!(me.shows(), "- one\n- |two\n");
}
